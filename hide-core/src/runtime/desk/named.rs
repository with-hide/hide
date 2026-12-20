//! The sessions Desk's conversation names, kept past their panes (feedback
//! 2, frame K). A chip names a session by its pane, and a pane's id says
//! nothing once the pane is gone, so Desk's store keeps, for each pane the
//! newest lines' chips name, the session it ran and where its thread is
//! read (`crate::desk::NamedSession`, at most
//! [`crate::desk::MAX_NAMED_SESSIONS`]). A chip whose pane is gone draws
//! that session's record, read from the link record on a worker outside the
//! lock, the read every session record takes (`LedgerCall::Record`), and
//! opens its thread read-only through the same thread reader a live pane's
//! takes (`session_thread.rs`).

use std::collections::{BTreeMap, HashMap, HashSet};

use super::super::Runtime;
use super::jobs::FOLLOWED_CHIPS;
use super::jobs::item_panes;
use crate::desk::NamedSession;
use crate::links::ledger::{LedgerAnswer, LedgerCall, SessionIdentity, SessionRecord};
#[cfg(test)]
use crate::model::DeskItem;
use crate::model::{DeskPullRequest, DeskRecordSnapshot};

/// The pull requests a record's chip and card count at most.
const RECORD_PULLS: usize = 8;
/// How long a session whose read failed (a timeout, a busy record) waits
/// before it is asked again, on a later compose; each failure in a row
/// doubles it, up to [`RECORD_RETRY_MAX_MS`].
const RECORD_RETRY_MS: u64 = 30_000;
const RECORD_RETRY_MAX_MS: u64 = 15 * 60_000;

/// A session whose last read failed: when it may be asked again, how many
/// failed in a row, and the code last logged, so one cause is logged once.
struct Failed {
    retry_at_ms: u64,
    failures: u32,
    code: String,
}

/// What the link record answered for each named session, and whether a read
/// is out; the runtime's, never stored, and only for sessions still named.
#[derive(Default)]
pub(super) struct Records {
    /// `None` for a session the record does not hold: its chip stays
    /// dimmed, and it is not asked again while Hide runs.
    read: BTreeMap<SessionIdentity, Option<DeskRecordSnapshot>>,
    /// Sessions whose read failed, each waiting on its own; the others are
    /// read meanwhile.
    failed: BTreeMap<SessionIdentity, Failed>,
    reading: bool,
}

/// One answer of the reader.
type Answer = (SessionIdentity, Result<LedgerAnswer, String>);

/// The chipped panes that are gone, each with the pane its session runs in
/// now (`desk_moved`); at most the newest lines' chips.
pub(super) type Moved = Vec<(String, String)>;

impl Runtime {
    /// The panes the newest lines' chips name (a reply's, a letter's, the
    /// operator's message), newest first, each once.
    fn desk_chip_panes(&self) -> Vec<&str> {
        let mut seen = HashSet::new();
        let mut panes = Vec::new();
        for item in self.desk_newest_items().take(FOLLOWED_CHIPS) {
            let named = item_panes(item);
            panes.extend(named.into_iter().filter(|pane| seen.insert(*pane)));
        }
        panes
    }

    /// The session `row` runs, as a chip or a thread's tab keeps it: its
    /// pane, its identity, its agent and where its thread is read.
    pub(super) fn desk_named_session(
        &self,
        row: &crate::model::SidebarAgentSnapshot,
    ) -> Option<NamedSession> {
        Some(NamedSession {
            pane_id: row.pane_id.clone(),
            session: self.row_session(row)?,
            agent_kind: row.agent_kind.clone(),
            thread: self.pane_thread_reference(&row.pane_id),
        })
    }

    /// Keeps the session each chipped pane runs now, as its row and its
    /// delivery observation say it; whether the store changed, for a save.
    pub(super) fn desk_keep_named(&mut self) -> bool {
        let rows: HashMap<&str, &crate::model::SidebarAgentSnapshot> = self
            .agent_rows()
            .map(|row| (row.pane_id.as_str(), row))
            .collect();
        let found: Vec<NamedSession> = self
            .desk_chip_panes()
            .into_iter()
            .filter_map(|pane| self.desk_named_session(rows.get(pane)?))
            .collect();
        self.desk.stored.keep_named(found)
    }

    /// The row each running session is in, by its identity: the same
    /// session in two rows (a resume that raced a wake) is the first row in
    /// the sidebar's order, so the answer never flips.
    pub(super) fn desk_sessions_running(
        &self,
    ) -> HashMap<SessionIdentity, &crate::model::SidebarAgentSnapshot> {
        let mut running = HashMap::new();
        for row in self.agent_rows() {
            if let Some(session) = self.row_session(row) {
                running.entry(session).or_insert(row);
            }
        }
        running
    }

    /// The chipped panes that are gone whose session runs now in another
    /// pane (one `이어서 하기` resumed, or a wake opened anew), each with the
    /// row it runs in: the same session, on the same machine, by its id, the
    /// first such row in the sidebar's order. Only the newest lines' chips
    /// are followed, so the pairs are at most the chips they name. Such a
    /// chip is that row's, and its record is not drawn; a record is drawn
    /// only for a session no row runs. A refresh reads it once and hands
    /// it to each reader ([`Moved`]).
    pub(super) fn desk_moved(&self) -> Moved {
        let rows: HashSet<&str> = self.agent_rows().map(|row| row.pane_id.as_str()).collect();
        let gone: Vec<(&str, &SessionIdentity)> = self
            .desk_chip_panes()
            .into_iter()
            .filter(|pane| !rows.contains(pane))
            .filter_map(|pane| {
                let named = self
                    .desk
                    .stored
                    .named
                    .iter()
                    .find(|named| named.pane_id == pane)?;
                Some((pane, &named.session))
            })
            .collect();
        if gone.is_empty() {
            return Vec::new();
        }
        let running = self.desk_sessions_running();
        gone.into_iter()
            .filter_map(|(pane, session)| {
                Some((pane.to_owned(), running.get(session)?.pane_id.clone()))
            })
            .collect()
    }

    /// The rows the newest lines' chips draw, by the pane each chip names: a
    /// listed pane's own row, and a gone pane's whose session runs in another
    /// pane ([`Self::desk_moved`]) that other pane's row.
    pub(super) fn desk_chip_rows<'a>(
        &'a self,
        moved: &'a [(String, String)],
    ) -> HashMap<&'a str, &'a crate::model::SidebarAgentSnapshot> {
        let mut rows: HashMap<&str, &crate::model::SidebarAgentSnapshot> = self
            .agent_rows()
            .map(|row| (row.pane_id.as_str(), row))
            .collect();
        let gone: Vec<(&str, &crate::model::SidebarAgentSnapshot)> = moved
            .iter()
            .filter_map(|(pane, live)| Some((pane.as_str(), *rows.get(live.as_str())?)))
            .collect();
        rows.extend(gone);
        rows
    }

    /// The records of the sessions the newest lines' chips name whose pane
    /// no row holds now and that no other pane runs, in the chips' order; a
    /// session not read yet is handed to the reader and joins once it
    /// answers.
    pub(super) fn desk_records(&mut self, moved: &[(String, String)]) -> Vec<DeskRecordSnapshot> {
        let rows: HashSet<&str> = self.desk_chip_rows(moved).into_keys().collect();
        let mut records = Vec::new();
        let mut unread = Vec::new();
        for pane in self.desk_chip_panes() {
            if rows.contains(pane) {
                continue;
            }
            let Some(named) = self
                .desk
                .stored
                .named
                .iter()
                .find(|named| named.pane_id == pane)
            else {
                continue;
            };
            match self.desk.records.read.get(&named.session) {
                Some(Some(record)) => records.push(DeskRecordSnapshot {
                    pane_id: named.pane_id.clone(),
                    thread: named.thread.is_some(),
                    ..record.clone()
                }),
                Some(None) => {}
                None if self.desk_record_due(&named.session) => unread.push(named.session.clone()),
                None => {}
            }
        }
        self.desk_read_records(unread);
        records
    }

    /// Reads `sessions`' records on a worker, one read out at a time; the
    /// lock is not held while the link record answers.
    fn desk_read_records(&mut self, sessions: Vec<SessionIdentity>) {
        if self.desk.records.reading || sessions.is_empty() {
            return;
        }
        let Some(client) = self.links_work.client.clone() else {
            return;
        };
        self.desk.records.reading = true;
        let asked = sessions.clone();
        let spawned = self.spawn_issue_worker(
            "desk-records",
            move || {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    sessions
                        .iter()
                        .map(|session| {
                            (
                                session.clone(),
                                client.call(LedgerCall::Record(session.clone())),
                            )
                        })
                        .collect::<Vec<Answer>>()
                }))
                .unwrap_or_else(|_| {
                    asked
                        .into_iter()
                        .map(|session| (session, Err("desk_records_reader_stopped".to_owned())))
                        .collect()
                })
            },
            Runtime::desk_records_read,
        );
        if let Err(error) = spawned {
            self.desk.records.reading = false;
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk.records_worker_unavailable", "error": error,
            }));
        }
    }

    /// The reader's answers, under a short lock: each record becomes what a
    /// chip draws, and the cards are composed again.
    fn desk_records_read(&mut self, answers: Vec<Answer>) -> bool {
        self.desk.records.reading = false;
        for (session, answer) in answers {
            let kind = self
                .desk
                .stored
                .named
                .iter()
                .find(|named| named.session == session)
                .map(|named| named.agent_kind.clone());
            let record = match (answer, kind) {
                (Ok(LedgerAnswer::Record(record)), Some(kind)) => Some(record_facts(&record, kind)),
                (Ok(LedgerAnswer::Record(_)), None) => None,
                (Ok(_), _) => {
                    crate::diagnostic!(serde_json::json!({
                        "component": "desk", "kind": "desk.record_answer_unexpected",
                        "session_id": session.session_id,
                    }));
                    None
                }
                // A session the record never held is the dimmed chip, not a failure.
                (Err(code), _) if code == "ledger_session_missing" => None,
                (Err(code), _) => {
                    self.desk_record_failed(session, code);
                    continue;
                }
            };
            self.desk.records.failed.remove(&session);
            self.desk.records.read.insert(session, record);
        }
        let named: HashSet<&SessionIdentity> = self
            .desk
            .stored
            .named
            .iter()
            .map(|named| &named.session)
            .collect();
        self.desk
            .records
            .read
            .retain(|session, _| named.contains(session));
        self.desk
            .records
            .failed
            .retain(|session, _| named.contains(session));
        self.compose_desk_jobs();
        true
    }

    /// Whether a session not read yet may be asked now: one whose last read
    /// failed waits out its own wait, and no other session waits with it.
    fn desk_record_due(&self, session: &SessionIdentity) -> bool {
        self.desk
            .records
            .failed
            .get(session)
            .is_none_or(|failed| crate::links::now_ms() >= failed.retry_at_ms)
    }

    /// A session whose read failed waits longer after each failure in a row,
    /// and its cause is logged once until it changes.
    fn desk_record_failed(&mut self, session: SessionIdentity, code: String) {
        let failed = self
            .desk
            .records
            .failed
            .entry(session.clone())
            .or_insert(Failed {
                retry_at_ms: 0,
                failures: 0,
                code: String::new(),
            });
        if failed.code != code {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk.record_read_failed",
                "session_id": session.session_id, "code": code,
            }));
            failed.code = code;
        }
        failed.failures = failed.failures.saturating_add(1);
        let wait = RECORD_RETRY_MS
            .saturating_mul(1u64 << (failed.failures - 1).min(10))
            .min(RECORD_RETRY_MAX_MS);
        failed.retry_at_ms = crate::links::now_ms() + wait;
    }

    /// Where the thread of a session a chip names is read once its pane is
    /// gone: its machine and its kept reference.
    pub(in crate::runtime) fn desk_named_thread(
        &self,
        pane: &str,
    ) -> Option<(String, crate::runtime::ThreadReference)> {
        let named = self
            .desk
            .stored
            .named
            .iter()
            .find(|named| named.pane_id == pane)?;
        Some((named.session.device_id.clone(), named.thread.clone()?))
    }
}

/// What a chip draws of a record; its pane and whether a thread is kept are
/// the named session's.
fn record_facts(record: &SessionRecord, agent_kind: String) -> DeskRecordSnapshot {
    let title = record
        .manual_title
        .clone()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| record.title.clone());
    DeskRecordSnapshot {
        pane_id: String::new(),
        session: record.session.clone(),
        agent_kind,
        title,
        started_at_unix_ms: record.started_at_unix_ms,
        ended_at_unix_ms: record.ended_at_unix_ms,
        line: record
            .status
            .as_ref()
            .map(|status| status.line.clone())
            .filter(|line| !line.trim().is_empty()),
        pull_requests: record
            .outputs
            .iter()
            .filter(|output| output.kind == "pr")
            .take(RECORD_PULLS)
            .map(|output| DeskPullRequest {
                number: u32::try_from(output.number).unwrap_or(u32::MAX),
                state: crate::agent_state::work::family::recorded_state(&output.state),
            })
            .collect(),
        cwd: record.cwd.clone(),
        path: record.path.clone(),
        project: record.project.clone(),
        thread: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DeskReplyState, DeskSessionChip, PrState, ThreadFailure, ThreadPane};
    use serde_json::json;

    const SESSION: &str = "0b9e2a4c-4c0e-4d7a-9a51-2f7f6a1e3c11";

    /// A sidebar row for `pane` whose agent reported `session`.
    fn row(pane: &str, session: &str) -> crate::model::SidebarAgentSnapshot {
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [
                {"pane_id": pane, "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t1",
                 "revision": 1, "focused": false, "agent_status": "done", "agent": "codex",
                 "name": "builder", "cwd": "/checkouts/fixture", "state_change_seq": 1,
                 "agent_session": {"kind": "id", "value": session}},
            ]}))
            .unwrap();
        crate::sidebar::project_agents(payload).agents.remove(0)
    }

    fn reply_naming(runtime: &mut Runtime, panes: &[&str]) {
        let conversation = runtime.test_conversation();
        let id = conversation.next_id();
        conversation.push(DeskItem::Reply {
            end: None,
            id,
            agent: hide_desk::AdapterId::CLAUDE,
            text: String::new(),
            at_ms: 0,
            state: DeskReplyState::Done,
            thought_ms: None,
            lines: Vec::new(),
            lines_cut: 0,
            compactions: Vec::new(),
            mission_wake: false,
            steps: crate::model::OldSteps,
            mentions: panes
                .iter()
                .map(|pane| DeskSessionChip {
                    pane_id: (*pane).into(),
                    name: (*pane).into(),
                    agent_kind: None,
                    mark: None,
                })
                .collect(),
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            automation_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
    }

    fn records(runtime: &Runtime) -> Vec<DeskRecordSnapshot> {
        runtime.snapshot.desk_jobs.as_ref().unwrap().records.clone()
    }

    #[test]
    fn a_chip_whose_pane_is_gone_draws_its_sessions_record_and_one_the_record_lacks_draws_none() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _orders) = super::super::tests::runtime(root.path());
        runtime.snapshot.navigator.agents = vec![row("p1", SESSION), row("p2", "other")];
        reply_naming(&mut runtime, &["p1", "p2", "p3"]);
        runtime.refresh_desk_jobs();
        let kept: Vec<_> = runtime
            .desk
            .stored
            .named
            .iter()
            .map(|named| {
                (
                    named.pane_id.as_str(),
                    named.session.session_id.as_str(),
                    named.agent_kind.as_str(),
                )
            })
            .collect();
        // p3 never had a row: Hide never knew its session.
        assert_eq!(kept, [("p2", "other", "codex"), ("p1", SESSION, "codex")]);
        assert!(
            records(&runtime).is_empty(),
            "a live pane's chip draws its row"
        );

        runtime.snapshot.navigator.agents.clear();
        runtime.refresh_desk_jobs();
        let session = |id: &str| {
            runtime
                .desk
                .stored
                .named
                .iter()
                .find(|named| named.session.session_id == id)
                .unwrap()
                .session
                .clone()
        };
        let (built, missing) = (session(SESSION), session("other"));
        let record = SessionRecord {
            session: built.clone(),
            title: "1.3.0 후보 빌드 만들기".into(),
            started_at_unix_ms: Some(10),
            ended_at_unix_ms: Some(20),
            cwd: Some("/checkouts/fixture".into()),
            ..SessionRecord::default()
        };
        runtime.desk_records_read(vec![
            (built.clone(), Ok(LedgerAnswer::Record(Box::new(record)))),
            (missing, Err("ledger_session_missing".into())),
        ]);
        let drawn = records(&runtime);
        assert_eq!(
            drawn.len(),
            1,
            "a session the record lacks stays the dimmed chip"
        );
        assert_eq!(
            (
                drawn[0].pane_id.as_str(),
                drawn[0].title.as_str(),
                drawn[0].agent_kind.as_str(),
                drawn[0].ended_at_unix_ms
            ),
            ("p1", "1.3.0 후보 빌드 만들기", "codex", Some(20))
        );
        assert_eq!(drawn[0].session, built);

        // Its pane back (a session woken in it), the chip draws the row again.
        runtime.snapshot.navigator.agents = vec![row("p1", SESSION)];
        runtime.refresh_desk_jobs();
        assert!(records(&runtime).is_empty());
    }

    /// A gone session that 이어서 하기 brought back runs in a new pane: the
    /// chip naming its old pane is the live session's (its row's mark and
    /// agent, its row's card, the pane a press opens), not its record; one
    /// whose session runs nowhere keeps its record.
    #[test]
    fn a_gone_pane_s_chip_whose_session_runs_in_a_new_pane_is_that_live_session_not_its_record() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _orders) = super::super::tests::runtime(root.path());
        runtime.snapshot.navigator.agents = vec![row("p1", SESSION)];
        reply_naming(&mut runtime, &["p1"]);
        runtime.refresh_desk_jobs();
        runtime.snapshot.navigator.agents.clear();
        runtime.refresh_desk_jobs();
        let built = runtime.desk.stored.named[0].session.clone();
        let record = SessionRecord {
            session: built.clone(),
            title: "후보 빌드".into(),
            ..SessionRecord::default()
        };
        runtime.desk_records_read(vec![(built, Ok(LedgerAnswer::Record(Box::new(record))))]);
        assert_eq!(
            records(&runtime).len(),
            1,
            "gone everywhere, it reads as its record"
        );

        // Another session in a new pane changes nothing.
        runtime.snapshot.navigator.agents = vec![row("p5", "other")];
        runtime.refresh_desk_jobs();
        assert_eq!(records(&runtime).len(), 1);
        assert!(
            runtime
                .snapshot
                .desk_jobs
                .as_ref()
                .unwrap()
                .moved
                .is_empty()
        );

        // The same session resumed in p5.
        runtime.snapshot.navigator.agents = vec![row("p5", SESSION)];
        runtime.refresh_desk_jobs();
        let jobs = runtime.snapshot.desk_jobs.as_ref().unwrap();
        assert!(
            jobs.records.is_empty(),
            "a session running somewhere has no record drawn"
        );
        assert_eq!(
            jobs.moved,
            [crate::model::DeskMovedSnapshot {
                pane_id: "p1".into(),
                live_pane_id: "p5".into(),
            }],
            "a press on the chip opens p5"
        );
        assert!(
            jobs.named
                .iter()
                .any(|card| card.pane_id.as_deref() == Some("p5")),
            "its hover card is the live row's"
        );
        let items = super::super::tests::items(&runtime);
        let Some(DeskItem::Reply { mentions, .. }) = items.last() else {
            panic!("no reply");
        };
        let live = row("p5", SESSION);
        assert_eq!(
            (mentions[0].mark, mentions[0].agent_kind.as_deref()),
            (Some(live.mark), Some("codex")),
            "the chip wears the live row's mark"
        );

        // An update that moves no pair sends nothing again.
        let before = std::sync::Arc::clone(runtime.snapshot.desk_jobs.as_ref().unwrap());
        runtime.refresh_desk_jobs();
        assert!(std::sync::Arc::ptr_eq(
            &before,
            runtime.snapshot.desk_jobs.as_ref().unwrap()
        ));

        // The same session in two rows is the first row in the sidebar's
        // order; the rows no chip names make no pair of their own.
        runtime.snapshot.navigator.agents = vec![row("p7", SESSION), row("p5", SESSION)];
        runtime.refresh_desk_jobs();
        let moved: Vec<_> = runtime
            .snapshot
            .desk_jobs
            .as_ref()
            .unwrap()
            .moved
            .iter()
            .map(|pair| (pair.pane_id.as_str(), pair.live_pane_id.as_str()))
            .collect();
        assert_eq!(moved, [("p1", "p7")]);

        // Its live row gone again, the chip goes back to its record.
        runtime.snapshot.navigator.agents.clear();
        runtime.refresh_desk_jobs();
        let jobs = runtime.snapshot.desk_jobs.as_ref().unwrap();
        assert!(jobs.moved.is_empty());
        assert_eq!(jobs.records.len(), 1);
        assert_eq!(jobs.records[0].pane_id, "p1");
    }

    /// A gone session's chip marks its pull requests as the live card does,
    /// by the one rule the record's states are read with: CI failed reads
    /// failed, never pending.
    #[test]
    fn a_gone_session_s_pull_request_whose_ci_failed_reads_failed() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _orders) = super::super::tests::runtime(root.path());
        runtime.snapshot.navigator.agents = vec![row("p1", SESSION)];
        reply_naming(&mut runtime, &["p1"]);
        runtime.refresh_desk_jobs();
        runtime.snapshot.navigator.agents.clear();
        runtime.refresh_desk_jobs();
        let built = runtime.desk.stored.named[0].session.clone();
        let pull = |number: u64, state: &str| crate::links::ledger::WorkOutput {
            kind: "pr".into(),
            repository: "acme/app".into(),
            number,
            title: String::new(),
            url: format!("https://example.test/pull/{number}"),
            state: state.into(),
            stale: false,
            last_read_at_unix_ms: None,
            created_at_unix_ms: 0,
            source: built.clone(),
            source_name: String::new(),
            sighted_at_unix_ms: 0,
            settled_at_unix_ms: None,
        };
        let record = SessionRecord {
            session: built.clone(),
            title: "후보 빌드".into(),
            outputs: vec![pull(1, "ci_failed"), pull(2, "merged"), pull(3, "review")],
            ..SessionRecord::default()
        };
        runtime.desk_records_read(vec![(built, Ok(LedgerAnswer::Record(Box::new(record))))]);
        let states: Vec<_> = records(&runtime)[0]
            .pull_requests
            .iter()
            .map(|pull| (pull.number, pull.state))
            .collect();
        assert_eq!(
            states,
            [
                (1, PrState::Failed),
                (2, PrState::Merged),
                (3, PrState::Pending)
            ]
        );
    }

    /// A read that failed (a timeout, a busy record) is not taken for "no
    /// record": that session alone waits, longer after each failure in a row
    /// up to a cap, while another chip's session is read, and it draws once
    /// it answers.
    #[test]
    fn a_record_read_that_failed_waits_alone_longer_each_time_and_draws_once_it_answers() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _orders) = super::super::tests::runtime(root.path());
        runtime.snapshot.navigator.agents = vec![row("p1", SESSION), row("p2", "other")];
        reply_naming(&mut runtime, &["p1", "p2"]);
        runtime.refresh_desk_jobs();
        runtime.snapshot.navigator.agents.clear();
        runtime.refresh_desk_jobs();
        let session = |runtime: &Runtime, id: &str| {
            runtime
                .desk
                .stored
                .named
                .iter()
                .find(|named| named.session.session_id == id)
                .unwrap()
                .session
                .clone()
        };
        let (built, other) = (session(&runtime, SESSION), session(&runtime, "other"));
        let wait = |runtime: &Runtime| {
            runtime.desk.records.failed[&built]
                .retry_at_ms
                .saturating_sub(crate::links::now_ms())
        };
        runtime.desk_records_read(vec![(built.clone(), Err("ledger_rpc_capacity".into()))]);
        assert!(records(&runtime).is_empty());
        assert!(
            !runtime.desk.records.read.contains_key(&built),
            "a failure is not remembered as no record"
        );
        assert!(
            !runtime.desk_record_due(&built) && runtime.desk_record_due(&other),
            "one session's failure holds no other"
        );
        let first = wait(&runtime);
        assert!((RECORD_RETRY_MS - 1_000..=RECORD_RETRY_MS).contains(&first));
        runtime.desk_records_read(vec![(built.clone(), Err("ledger_rpc_capacity".into()))]);
        assert!((2 * RECORD_RETRY_MS - 1_000..=2 * RECORD_RETRY_MS).contains(&wait(&runtime)));
        for _ in 0..20 {
            runtime.desk_records_read(vec![(built.clone(), Err("ledger_rpc_capacity".into()))]);
        }
        assert!(
            wait(&runtime) <= RECORD_RETRY_MAX_MS,
            "the wait stops growing at its cap"
        );
        let record = SessionRecord {
            session: built.clone(),
            title: "후보 빌드".into(),
            ..SessionRecord::default()
        };
        runtime.desk_records_read(vec![(
            built.clone(),
            Ok(LedgerAnswer::Record(Box::new(record))),
        )]);
        assert_eq!(records(&runtime).len(), 1);
        assert!(!runtime.desk.records.failed.contains_key(&built));
    }

    /// desk.json is outside the node migration (PR Decide): a session kept
    /// under a machine id that changed since names no record, so its chip
    /// stays the dimmed one it was before frame K.
    #[test]
    fn a_session_kept_under_a_machine_id_that_changed_reads_no_record_and_its_chip_stays_dimmed() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _orders) = super::super::tests::runtime(root.path());
        let old = SessionIdentity {
            device_id: "machine-before-the-move".into(),
            agent: "codex".into(),
            session_id: SESSION.into(),
        };
        runtime.desk.stored.keep_named(vec![NamedSession {
            pane_id: "p1".into(),
            session: old.clone(),
            agent_kind: "codex".into(),
            thread: None,
        }]);
        reply_naming(&mut runtime, &["p1"]);
        runtime.refresh_desk_jobs();
        // The link record moved its rows to the machine's new id with the node migration.
        runtime.desk_records_read(vec![(old, Err("ledger_session_missing".into()))]);
        assert!(records(&runtime).is_empty());
    }

    #[test]
    fn a_gone_pane_a_chip_names_opens_its_kept_thread_read_only_and_any_other_has_no_record() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _orders) = super::super::tests::runtime(root.path());
        runtime.desk.stored.keep_named(vec![NamedSession {
            pane_id: "p1".into(),
            session: SessionIdentity {
                device_id: "test-node".into(),
                agent: "codex".into(),
                session_id: SESSION.into(),
            },
            agent_kind: "codex".into(),
            thread: Some(
                serde_json::from_value(json!({
                    "agent": "codex", "account": "default", "reference_kind": "id",
                    "reference_value": SESSION, "cwd": "/checkouts/fixture",
                }))
                .unwrap(),
            ),
        }]);
        let open = |runtime: &mut Runtime, pane: &str| {
            runtime.open_session_thread(serde_json::from_value(json!({"pane_id": pane})).unwrap());
            runtime.snapshot.session_thread.as_deref().unwrap().clone()
        };
        let kept = open(&mut runtime, "p1");
        assert_eq!(
            kept.pane,
            ThreadPane::Gone,
            "no input reaches a session whose pane is gone"
        );
        // Read where the session ran; this test's node holds no such file, so what it answers is the reader's.
        assert_eq!(kept.machine.as_deref(), Some("test-node"));

        let unknown = open(&mut runtime, "p9");
        assert_eq!(
            (unknown.pane, unknown.failure, unknown.machine),
            (ThreadPane::Gone, Some(ThreadFailure::NoRecord), None)
        );
    }

    /// A session a chip names that sleeps before its pane closes: its row
    /// stands while the engine no longer lists its agent, so where its thread
    /// is read comes from its sleep record, and once the pane is gone its
    /// conversation still opens where it ran rather than as no record.
    #[test]
    fn a_chipped_session_that_sleeps_before_its_pane_closes_still_opens_its_thread() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _orders) = super::super::tests::runtime(root.path());
        runtime.snapshot.navigator.agents = vec![row("p1", SESSION)];
        runtime.snapshot.ui_state.agent_sleep.records.insert(
            "p1".into(),
            serde_json::from_value(json!({
                "phase": "sleeping", "kind": "codex", "session_id": SESSION,
                "identity_label": "builder", "last_activity": "0", "workspace_label": "Fixture",
                "since_unix_ms": 1_000, "cwd": "/checkouts/fixture",
            }))
            .unwrap(),
        );
        reply_naming(&mut runtime, &["p1"]);
        runtime.refresh_desk_jobs();

        runtime.snapshot.navigator.agents.clear();
        runtime.snapshot.ui_state.agent_sleep.records.clear();
        runtime.refresh_desk_jobs();
        runtime.open_session_thread(serde_json::from_value(json!({"pane_id": "p1"})).unwrap());
        let thread = runtime.snapshot.session_thread.as_deref().unwrap();
        assert_eq!(
            (thread.pane, thread.machine.as_deref()),
            (ThreadPane::Gone, Some("test-node"))
        );
    }
}
