//! What deleting a Hide Bot thread can end with it (with-hide/hide#3784).
//!
//! `스레드 지우기…` offers `스레드만 지우기` and `세션도 끝내기`. The second
//! ends the sessions the thread started itself, each as `hide agent end`
//! ends one: its registration ends, its pane closes and its conversation
//! waits under Archived. One function decides those sessions
//! ([`Runtime::desk_thread_own_sessions`]): the row's `ending` lists them
//! and the delete ends them, so the question names exactly what goes.
//!
//! A mission the thread handed off is never ended with it: its Conductor and
//! workers run on, and the question says so. What a listed session
//! delegated follows `hide agent end`'s rule and runs on as well.

use serde_json::json;

use super::super::Runtime;
use std::collections::HashMap;

use crate::coordination::Command as AgentCommand;
use crate::coordination::started::BotWork;
use crate::delivery::worker::Prepared;
use crate::delivery::{Actor, Command, HIDE_THREAD_ROLE};
use crate::model::{
    DeskThreadEnding, DeskThreadEndingSession, DeskThreadKeptMission, DeskThreadKeptSession,
    SidebarAgentSnapshot,
};

/// How long one session's end may take before its delete answers that it
/// did not end: its registration ends, then its pane closes on its machine.
const END_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// The ends a `세션도 끝내기` prepared under the lock, which the delete's
/// answer runs off it (`DeskThreadAnswer::settle`), one after another.
pub(crate) struct SessionsEnd {
    thread: u64,
    runs: Vec<(String, Option<Prepared>)>,
    pending: Pending,
    handle: Option<super::jobs::DeskHandle>,
}

type Pending = std::sync::Arc<std::sync::Mutex<HashMap<String, u64>>>;

impl SessionsEnd {
    /// Ends each session, then lets the thread's own registration end once
    /// none waits to be ended again; `desk_thread_sessions_not_ended` when
    /// one did not end, its registration or its pane's close, which stays
    /// pending for the same press to end again. A timeout cancels nothing:
    /// an end that lands late, or alongside a retry, is `hide agent end`'s
    /// own, which closes a pane only while it is still the registration's,
    /// so a second run of an ended one answers its pane gone; and once
    /// `스레드만 지우기` let go of it, the left thread may end it no more
    /// (`desk_left_thread_ends_its_session`). A run removes only what it
    /// ended, so a retry ends only what is still pending.
    pub(crate) fn run(self) -> Result<(), String> {
        let thread = self.thread;
        let mut failed = 0_usize;
        for (id, prepared) in self.runs {
            let ended = match prepared {
                Some(prepared) => prepared.run(END_WAIT).map(drop),
                None => Err("delivery_unavailable".to_owned()),
            };
            match ended {
                Ok(()) => {
                    lock(&self.pending).remove(&id);
                }
                Err(code) => {
                    failed += 1;
                    crate::diagnostic!(json!({
                        "component": "desk", "kind": "desk.thread_session_end_failed",
                        "thread": thread, "agent_id": id, "code": code,
                    }));
                }
            }
        }
        if let Some(handle) = self.handle {
            handle.apply(move |runtime| runtime.desk_release_left_thread_end(thread));
        }
        if failed > 0 {
            return Err("desk_thread_sessions_not_ended".into());
        }
        Ok(())
    }
}

impl Runtime {
    /// The sessions thread `thread` started itself that run now and that it
    /// still keeps, each with the sidebar row that shows it, in the order the
    /// ledger keeps them: what `세션도 끝내기` ends. One that conducts a
    /// mission is the operator's from then (`bot_work_kept`), as is a
    /// session it handed off; neither is among them, nor what its sessions
    /// delegated, nor a start that has not registered yet, which has no row.
    fn desk_thread_own_sessions(&self, thread: u64) -> Vec<(&BotWork, &SidebarAgentSnapshot)> {
        self.bot_work_kept()
            .into_iter()
            .filter(|work| work.thread == thread && work.intent.is_some())
            .filter(|work| work.agent_id.is_some() && work.session.is_some())
            .filter_map(|work| {
                // The row of the session the registration holds, as
                // `lay_bot_work` reads it, so an agent that took the pane
                // later is not the thread's.
                self.agent_rows()
                    .find(|row| row.pane_id == work.pane_id && row.lineage_session == work.session)
                    .map(|row| (work, row))
            })
            .collect()
    }

    /// What deleting thread `thread` can end and what it leaves, for its row
    /// and its 내 차례 line; none while nothing it started runs.
    fn desk_thread_ending(&self, thread: u64) -> Option<DeskThreadEnding> {
        let sessions: Vec<DeskThreadEndingSession> = self
            .desk_thread_own_sessions(thread)
            .into_iter()
            .map(|(_, row)| DeskThreadEndingSession {
                pane_id: row.pane_id.clone(),
                title: row.identity_label.clone(),
                mark: row.mark,
                project: row.workspace_label.clone(),
                working: crate::agent_state::turn::has_work_in_progress(row)
                    || crate::agent_state::axes::progressing(row),
            })
            .collect();
        // What it leaves running: the sessions at or below one that conducts
        // a mission, and the ones it handed off with what they delegated.
        let kept: Vec<&BotWork> = self.bot_work_kept();
        let started = &self.hide_started;
        let missions_work: Vec<&BotWork> = started
            .bot_work
            .iter()
            .filter(|work| {
                work.thread == thread && !kept.iter().any(|own| std::ptr::eq(*own, *work))
            })
            .chain(
                started
                    .bot_handoffs
                    .iter()
                    .filter(|work| work.thread == thread),
            )
            .collect();
        if sessions.is_empty() && missions_work.is_empty() {
            return None;
        }
        let mut missions: Vec<DeskThreadKeptMission> = Vec::new();
        for mission in self.missions.book.missions.iter().filter(|mission| {
            mission.status.open()
                && missions_work
                    .iter()
                    .any(|work| super::parent::work_conducts(work, &mission.conductor))
        }) {
            if !missions.iter().any(|kept| kept.id == mission.id) {
                missions.push(DeskThreadKeptMission {
                    id: mission.id.clone(),
                    title: mission.title().to_owned(),
                });
            }
        }
        // The row each one of them shows, found as `desk_thread_own_sessions`
        // finds a row, so an agent that took the pane later is not named.
        let kept = missions_work
            .iter()
            .filter_map(|work| {
                self.agent_rows()
                    .find(|row| row.pane_id == work.pane_id && row.lineage_session == work.session)
            })
            .map(|row| DeskThreadKeptSession {
                pane_id: row.pane_id.clone(),
                title: row.identity_label.clone(),
            })
            .collect();
        Some(DeskThreadEnding {
            sessions,
            missions,
            mission_sessions: u32::try_from(missions_work.len()).unwrap_or(u32::MAX),
            kept,
        })
    }

    /// [`Self::desk_thread_ending`], read only while the thread's facts say
    /// something it started runs, so a row with nothing running costs no
    /// look through the rows.
    pub(super) fn desk_thread_ending_of(
        &self,
        thread: u64,
        facts: &super::threads::Facts,
    ) -> Option<DeskThreadEnding> {
        (facts.running > 0)
            .then(|| self.desk_thread_ending(thread))
            .flatten()
    }

    /// The registrations `세션도 끝내기` ends for thread `thread`: while it is
    /// there, the sessions its row lists; once it left, the ones an earlier
    /// press could not end, which the same press ends again.
    pub(super) fn desk_thread_session_ids(&self, thread: u64, listed: bool) -> Vec<String> {
        if !listed {
            return self.desk_thread_unended(thread).collect();
        }
        self.desk_thread_own_sessions(thread)
            .into_iter()
            .filter_map(|(work, _)| work.agent_id.clone())
            .collect()
    }

    /// The sessions of thread `thread` an earlier `세션도 끝내기` did not end.
    pub(super) fn desk_thread_unended(&self, thread: u64) -> impl Iterator<Item = String> {
        let mut unended: Vec<String> = lock(&self.desk.sessions_ending)
            .iter()
            .filter(|(_, of)| **of == thread)
            .map(|(id, _)| id.clone())
            .collect();
        unended.sort();
        unended.into_iter()
    }

    /// `스레드만 지우기` after a `세션도 끝내기` that did not end them all:
    /// those sessions run on as the operator's own, and the thread's own
    /// registration may end.
    pub(super) fn desk_thread_keep_unended(&mut self, thread: u64) {
        let had = {
            let mut pending = lock(&self.desk.sessions_ending);
            let before = pending.len();
            pending.retain(|_, of| *of != thread);
            pending.len() != before
        };
        // Only a hold of its own is let go: a left thread's end on its way
        // holds the same mark.
        if had {
            self.desk_release_left_thread_end(thread);
        }
    }

    /// Prepares the end of `agents`, the sessions deleted thread `thread`
    /// started, as its parent: each `hide agent end`'s own command, which
    /// the delete's answer runs off the lock ([`SessionsEnd`]). The thread
    /// has left by then, so its identity may end these registrations and no
    /// other ([`Self::desk_left_thread_ends_its_session`]), and its own
    /// registration's end waits until they answered, since a parent ended
    /// first could end none of them.
    pub(super) fn desk_thread_end_sessions(&mut self, thread: u64, agents: Vec<String>) {
        self.desk.sessions_end = None;
        if agents.is_empty() {
            return;
        }
        crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.thread_sessions_ending",
            "thread": thread, "agents": agents,
        }));
        let role = format!("{HIDE_THREAD_ROLE}:{thread}");
        let runs = agents
            .into_iter()
            .map(|id| {
                let prepared = self
                    .hide_delivery(&role)
                    .ok()
                    .map(|(client, authority, actor)| {
                        Prepared::new(
                            client,
                            authority,
                            actor,
                            None,
                            Command::Agents {
                                command: AgentCommand::End {
                                    id: id.clone(),
                                    actor: None,
                                    keep_pane: false,
                                },
                            },
                        )
                    });
                (id, prepared)
            })
            .collect::<Vec<_>>();
        lock(&self.desk.sessions_ending).extend(runs.iter().map(|(id, _)| (id.clone(), thread)));
        self.desk_hold_left_thread_end(thread);
        self.desk.sessions_end = Some(SessionsEnd {
            thread,
            runs,
            pending: std::sync::Arc::clone(&self.desk.sessions_ending),
            handle: self.desk.handle.clone(),
        });
    }

    /// The end the last call prepared, for its answer to run off the lock.
    pub(crate) fn desk_take_sessions_end(&mut self) -> Option<SessionsEnd> {
        self.desk.sessions_end.take()
    }

    /// Whether `mutation` is a Hide Bot thread that left ending a session it
    /// started, one its `세션도 끝내기` handed to be ended and is ending now
    /// (with-hide/hide#3784): beside its own registration's end
    /// ([`Self::desk_left_thread_ends_itself`]), the only change its identity
    /// still makes once no line holds it, and only from the core's own
    /// caller.
    pub(crate) fn desk_left_thread_ends_its_session(
        &self,
        caller: &str,
        actor: &Actor,
        mutation: &crate::coordination::Mutation,
        ledger: &crate::delivery::ledger::Ledger,
    ) -> bool {
        let Some(thread) = actor.desk_thread_number() else {
            return false;
        };
        let crate::coordination::Mutation::End { id, actor: None } = mutation else {
            return false;
        };
        caller == actor.pane_id
            && *actor == Actor::desk_thread(thread, self.node.as_str())
            && self.desk_installed()
            && self.desk.threads.known()
            && !self.desk_thread_exists(thread)
            && lock(&self.desk.sessions_ending).get(id) == Some(&thread)
            && ledger
                .agents
                .iter()
                .find(|record| &record.id == id)
                .and_then(|record| record.parent.as_deref())
                .and_then(|parent| crate::coordination::resolve_actor(ledger, parent))
                .is_some_and(|parent| parent.same_identity(actor))
    }
}

fn lock<T>(held: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::super::parent::tests::{Bot, CHILD_PANE};
    use super::super::thread_call::tests::{call, rows};
    use crate::coordination::started::tests::{Child, pane_on, register, spawn};
    use crate::delivery::Actor;
    use crate::delivery::ledger::Ledger;
    use crate::model::TurnEnd;
    use crate::runtime::Runtime;

    const NODE: &str = "test-node";

    /// Thread 1 with two sessions of its own, the first at work and the
    /// second at rest, and a session it handed off; `conductor` names the
    /// one a mission's Conductor is, by its pane. Its row and the mission's
    /// title.
    fn thread_with_a_mission(fixture: &mut Bot, conductor: &str) -> (serde_json::Value, String) {
        let child = fixture.child.clone();
        let second = fixture.second("w1:p3");
        let origin = fixture
            .ledger
            .agents
            .iter()
            .find(|agent| agent.actor.same_identity(&fixture.thread))
            .expect("thread 1 registered")
            .id
            .clone();
        let at = Child {
            machine: NODE,
            pane: "w1:p4",
            session: "w1:p4",
        };
        spawn(
            &mut fixture.ledger,
            &fixture.thread,
            &origin,
            false,
            None,
            "plan",
            at,
        )
        .unwrap();
        fixture.install();
        let id = fixture
            .ledger
            .agents
            .iter()
            .find(|agent| agent.actor.pane_id == conductor)
            .unwrap()
            .id
            .clone();
        let mut mission = crate::missions::tests::mission();
        mission.conductor.agent_id = Some(id);
        let title = mission.title().to_owned();
        fixture.runtime.missions.book.missions.push(mission);
        let handed = pane_on(NODE, "w1:p4", "w1:p4");
        fixture.lay(&[
            (CHILD_PANE, &child, None, 1),
            ("w1:p3", &second, Some(TurnEnd::Done), 1),
            ("w1:p4", &handed, None, 1),
        ]);
        fixture.runtime.compose_desk_sections();
        let row = rows(&fixture.runtime)
            .into_iter()
            .find(|row| row["number"] == 1)
            .expect("thread 1's row");
        assert_eq!(row["running"], 3, "its two sessions and the handed one run");
        (row, title)
    }

    /// The panes of the sessions the question names as running on, sorted.
    fn kept_panes(ending: &serde_json::Value) -> Vec<&str> {
        let mut panes: Vec<&str> = ending["kept"]
            .as_array()
            .unwrap()
            .iter()
            .map(|session| {
                assert!(
                    !session["title"].as_str().unwrap().is_empty(),
                    "a kept session is named by its row's label"
                );
                session["pane_id"].as_str().unwrap()
            })
            .collect();
        panes.sort_unstable();
        panes
    }

    fn panes(ending: &serde_json::Value) -> Vec<&str> {
        ending["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|session| session["pane_id"].as_str().unwrap())
            .collect()
    }

    /// The question names what `세션도 끝내기` ends: the thread's own
    /// sessions with the marks their rows wear and whether each works, never
    /// the Conductor of the mission it handed off, which it names as staying.
    #[test]
    fn a_thread_s_row_lists_its_own_sessions_and_the_mission_it_leaves() {
        let root = tempfile::tempdir().unwrap();
        let mut fixture = Bot::new(root.path());
        let (row, title) = thread_with_a_mission(&mut fixture, "w1:p4");
        let marks: Vec<_> = fixture
            .runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .map(|agent| serde_json::to_value(agent.mark).unwrap())
            .collect();
        let ending = &row["ending"];
        assert_eq!(
            panes(ending),
            [CHILD_PANE, "w1:p3"],
            "the Conductor is not listed"
        );
        assert_eq!(ending["sessions"][0]["mark"], marks[0]);
        assert_eq!(ending["sessions"][1]["mark"], marks[1]);
        assert_eq!(ending["sessions"][0]["working"], true, "the first works");
        assert_eq!(ending["sessions"][1]["working"], false, "the second rests");
        assert_eq!(
            ending["missions"],
            json!([{"id": "mission-1", "title": title}])
        );
        assert_eq!(ending["mission_sessions"], 1);
        assert_eq!(
            kept_panes(ending),
            ["w1:p4"],
            "the handed one is named, from its row"
        );
    }

    /// A session the thread started under itself that came to conduct a
    /// mission is the operator's from then (review round 1, R1): it is
    /// neither listed to end nor ended, and the question names its mission.
    #[test]
    fn a_session_of_the_thread_that_conducts_a_mission_is_left_with_its_mission() {
        let root = tempfile::tempdir().unwrap();
        let mut fixture = Bot::new(root.path());
        let (row, title) = thread_with_a_mission(&mut fixture, "w1:p3");
        let ending = &row["ending"];
        assert_eq!(panes(ending), [CHILD_PANE], "the Conductor is not listed");
        assert_eq!(
            ending["missions"],
            json!([{"id": "mission-1", "title": title}])
        );
        assert_eq!(
            ending["mission_sessions"], 2,
            "the Conductor and the handed one"
        );
        assert_eq!(kept_panes(ending), ["w1:p3", "w1:p4"]);
        assert_eq!(
            fixture.runtime.desk_thread_session_ids(1, true),
            [fixture
                .ledger
                .agents
                .iter()
                .find(|agent| agent.actor.pane_id == CHILD_PANE)
                .unwrap()
                .id
                .clone()],
            "the delete ends only the session it listed"
        );
    }

    /// A runtime with a delivery worker over a ledger where thread 1 started
    /// sessions in `panes` under itself and one it handed off (`w1:p9`), each
    /// with its row; the shared runtime, the worker kept alive, and the ids.
    #[allow(clippy::type_complexity)]
    fn worked(
        root: &std::path::Path,
        panes: &[&str],
    ) -> (
        Arc<Mutex<Runtime>>,
        (
            crate::delivery::worker::Worker,
            std::sync::mpsc::Receiver<super::super::worker::Order>,
        ),
        Vec<String>,
    ) {
        let (mut runtime, received) = super::super::thread_call::tests::started(root);
        assert!(super::super::tests::say(
            &mut runtime,
            json!({"text": "fix it"})
        ));
        let node = runtime.node.as_str().to_owned();
        let thread = Actor::desk_thread(1, &node);
        let mut ledger = Ledger::default();
        let origin = register(&mut ledger, &thread);
        let mut rows = Vec::new();
        for (index, pane) in panes.iter().chain(&["w1:p9"]).enumerate() {
            let delegated = index < panes.len();
            // The spawn names its child `child-<branch>`, the session its
            // record keeps, whose digest the child's identity carries.
            let branch = format!("s{index}");
            let session = format!("child-{branch}");
            let at = Child {
                machine: &node,
                pane,
                session: &session,
            };
            spawn(&mut ledger, &thread, &origin, delegated, None, &branch, at).unwrap();
            let mut row = crate::sidebar::project_agents(
                serde_json::from_value(json!({"agents": [{
                    "pane_id": pane, "agent": "claude", "agent_status": "idle",
                    "state_change_seq": 1,
                }]}))
                .unwrap(),
            )
            .agents
            .remove(0);
            row.lineage_session = pane_on(&node, pane, &session).session;
            rows.push(row);
        }
        let ids = ledger
            .agents
            .iter()
            .skip(1)
            .map(|agent| agent.id.clone())
            .collect();
        let path = root.join("delivery.json");
        crate::delivery::store::save(&path, &ledger).unwrap();
        runtime.hide_started = crate::coordination::started::hide_started(&ledger);
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        runtime.snapshot.navigator.agents = rows;
        runtime.compose_desk_sections();
        let shared = Arc::new(Mutex::new(runtime));
        let (worker, client) = crate::delivery::worker::Worker::store(
            Arc::downgrade(&shared),
            crate::handle::ChangeNotifier::noop(),
            path,
        )
        .unwrap();
        shared.lock().unwrap().install_delivery_client(client);
        (shared, (worker, received), ids)
    }

    /// A delete as hided runs it: the call under the lock, its answer off it.
    fn delete(shared: &Mutex<Runtime>, end_sessions: bool) -> Result<serde_json::Value, String> {
        let call = json!({"delete": {"thread": 1, "end_sessions": end_sessions}});
        let call: crate::model::DeskThreadCall = serde_json::from_value(call).unwrap();
        let (answered, ending) = {
            let mut runtime = shared.lock().unwrap();
            let answered =
                runtime.desk_thread_call(call, crate::product_analytics::ActiveSurface::Desktop);
            (answered, runtime.desk_take_sessions_end())
        };
        answered.and_then(|(value, _, saving)| {
            crate::DeskThreadAnswer::new(value, saving, ending).settle()
        })
    }

    fn live(shared: &Mutex<Runtime>, id: &str) -> bool {
        shared
            .lock()
            .unwrap()
            .delivery_state()
            .unwrap()
            .agents
            .iter()
            .any(|agent| agent.id == id && !agent.ended)
    }

    /// `세션도 끝내기` is the delete itself, through the core's own authority
    /// (review round 1, R3): the thread's sessions' registrations end, the
    /// one it handed off runs on. This core has no engine to close their
    /// panes, so the answer says they did not all end (R2), and the same
    /// press ends them again; `스레드만 지우기` then leaves them be.
    #[test]
    fn deleting_a_thread_with_its_sessions_ends_them_and_says_when_one_did_not_end() {
        let root = tempfile::tempdir().unwrap();
        let (shared, _worker, ids) = worked(root.path(), &["w1:p2", "w1:p3"]);
        let (first, second, handed) = (&ids[0], &ids[1], &ids[2]);
        assert_eq!(
            delete(&shared, true),
            Err("desk_thread_sessions_not_ended".into()),
            "no pane closed with no engine"
        );
        assert!(
            !live(&shared, first) && !live(&shared, second),
            "their registrations ended"
        );
        assert!(live(&shared, handed), "the handed-off session runs on");
        let unended: Vec<String> = shared.lock().unwrap().desk_thread_unended(1).collect();
        assert_eq!(unended.len(), 2, "both wait to be ended again");

        assert_eq!(
            delete(&shared, true),
            Err("desk_thread_sessions_not_ended".into()),
            "pressed again once the thread left, it ends them again"
        );
        assert_eq!(delete(&shared, false), Ok(json!({"thread": 1})));
        assert_eq!(shared.lock().unwrap().desk_thread_unended(1).count(), 0);
    }

    /// A session that did not end before its registration did (the delivery
    /// worker gone) stays pending and live; the same press, once delivery is
    /// back, ends exactly the ones still pending (review round 1, R2).
    #[test]
    fn a_session_whose_end_failed_before_its_registration_ended_is_ended_by_the_same_press() {
        let root = tempfile::tempdir().unwrap();
        let (shared, (worker, _received), ids) = worked(root.path(), &["w1:p2", "w1:p3"]);
        drop(worker);
        assert_eq!(
            delete(&shared, true),
            Err("desk_thread_sessions_not_ended".into())
        );
        assert!(
            live(&shared, &ids[0]) && live(&shared, &ids[1]),
            "nothing ended"
        );
        let (_worker, client) = crate::delivery::worker::Worker::store(
            Arc::downgrade(&shared),
            crate::handle::ChangeNotifier::noop(),
            root.path().join("delivery.json"),
        )
        .unwrap();
        shared.lock().unwrap().install_delivery_client(client);
        // Ended now, though their panes cannot close here with no engine.
        assert_eq!(
            delete(&shared, true),
            Err("desk_thread_sessions_not_ended".into())
        );
        assert!(
            !live(&shared, &ids[0]) && !live(&shared, &ids[1]),
            "both ended"
        );
        assert!(live(&shared, &ids[2]), "the handed-off session runs on");
    }

    /// `스레드만 지우기` ends nothing: every session the thread started runs on.
    #[test]
    fn deleting_a_thread_only_leaves_its_sessions_running() {
        let root = tempfile::tempdir().unwrap();
        let (shared, _worker, ids) = worked(root.path(), &["w1:p2", "w1:p3"]);
        assert_eq!(delete(&shared, false), Ok(json!({"thread": 1})));
        for id in &ids {
            assert!(live(&shared, id), "{id} runs on");
        }
    }

    /// Once a deleted thread left, its identity may end the sessions its
    /// `세션도 끝내기` is ending, and nothing else: not another session of
    /// its own, not the Conductor it handed off, and not before it left.
    #[test]
    fn a_deleted_thread_may_end_only_the_sessions_its_delete_handed_it() {
        let root = tempfile::tempdir().unwrap();
        let mut fixture = Bot::stored(root.path());
        thread_with_a_mission(&mut fixture, "w1:p4");
        let id = |pane: &str| {
            fixture
                .ledger
                .agents
                .iter()
                .find(|agent| agent.actor.pane_id == pane)
                .unwrap()
                .id
                .clone()
        };
        let (first, second, conductor) = (id(CHILD_PANE), id("w1:p3"), id("w1:p4"));
        let thread = fixture.thread.clone();
        let ledger = fixture.ledger.clone();
        let runtime = &mut fixture.runtime;
        // As the delete's run holds them while it ends them.
        super::lock(&runtime.desk.sessions_ending)
            .extend([(first.clone(), 1), (conductor.clone(), 1)]);
        let may = |runtime: &Runtime, id: &str| {
            let end = crate::coordination::Mutation::End {
                id: id.to_owned(),
                actor: None,
            };
            runtime.desk_left_thread_ends_its_session(&thread.pane_id, &thread, &end, &ledger)
        };
        assert!(!may(runtime, &first), "not while the thread is there");
        call(runtime, json!({"delete": {"thread": 1}})).unwrap();
        super::lock(&runtime.desk.sessions_ending)
            .extend([(first.clone(), 1), (conductor.clone(), 1)]);
        assert!(may(runtime, &first), "a session its delete handed it");
        // Its registration ended but its pane did not close: the same press
        // may end it again (review round 1, R2).
        let mut ended = ledger.clone();
        ended
            .agents
            .iter_mut()
            .find(|agent| agent.id == first)
            .unwrap()
            .ended = true;
        let again = crate::coordination::Mutation::End {
            id: first.clone(),
            actor: None,
        };
        assert!(
            runtime.desk_left_thread_ends_its_session(&thread.pane_id, &thread, &again, &ended),
            "an ended one whose pane is still open"
        );
        assert!(!may(runtime, &second), "not one its delete did not hand it");
        assert!(
            !may(runtime, &conductor),
            "never the Conductor it handed off"
        );
        let other = Actor::desk_thread(2, NODE);
        let end = crate::coordination::Mutation::End {
            id: first.clone(),
            actor: None,
        };
        assert!(
            !runtime.desk_left_thread_ends_its_session(&other.pane_id, &other, &end, &ledger),
            "not another thread's identity"
        );
    }
}
