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
use crate::coordination::Command as AgentCommand;
use crate::coordination::started::BotWork;
use crate::delivery::Actor;
use crate::delivery::HIDE_THREAD_ROLE;
use crate::model::{
    DeskThreadEnding, DeskThreadEndingSession, DeskThreadKeptMission, SidebarAgentSnapshot,
};

impl Runtime {
    /// The sessions thread `thread` started itself that run now, each with
    /// the sidebar row that shows it, in the order the ledger keeps them:
    /// what `세션도 끝내기` ends. A session it handed off (a mission's
    /// Conductor) is not among them, nor what its sessions delegated, nor a
    /// start that has not registered yet, which has no row to show.
    fn desk_thread_own_sessions(&self, thread: u64) -> Vec<(&BotWork, &SidebarAgentSnapshot)> {
        self.hide_started
            .bot_work
            .iter()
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
        let handoffs: Vec<&BotWork> = self
            .hide_started
            .bot_handoffs
            .iter()
            .filter(|work| work.thread == thread)
            .collect();
        if sessions.is_empty() && handoffs.is_empty() {
            return None;
        }
        // The missions the thread's handoffs conduct, by the Conductor's
        // registration, each once and only while it runs.
        let mut missions: Vec<DeskThreadKeptMission> = Vec::new();
        for agent in handoffs
            .iter()
            .filter(|work| work.intent.is_some())
            .filter_map(|work| work.agent_id.as_deref())
        {
            for mission in self.missions.book.missions.iter().filter(|mission| {
                mission.status.open() && mission.conductor.agent_id.as_deref() == Some(agent)
            }) {
                if !missions.iter().any(|kept| kept.id == mission.id) {
                    missions.push(DeskThreadKeptMission {
                        id: mission.id.clone(),
                        title: mission.title().to_owned(),
                    });
                }
            }
        }
        Some(DeskThreadEnding {
            sessions,
            missions,
            mission_sessions: u32::try_from(handoffs.len()).unwrap_or(u32::MAX),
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

    /// The registrations `세션도 끝내기` ends for thread `thread`, read
    /// before the thread leaves.
    pub(super) fn desk_thread_session_ids(&self, thread: u64) -> Vec<String> {
        self.desk_thread_own_sessions(thread)
            .into_iter()
            .filter_map(|(work, _)| work.agent_id.clone())
            .collect()
    }

    /// Ends `agents`, the sessions deleted thread `thread` started, as its
    /// parent: each runs `hide agent end`'s own command, one after another
    /// on a thread of its own, off the lock the delete holds. The thread has
    /// left by then, so its identity may end these registrations and no
    /// other ([`Self::desk_left_thread_ends_its_session`]), and its own
    /// registration's end waits until they answered, since a parent ended
    /// first could end none of them. A refusal is logged with the
    /// registration it left running, whose row then still shows it.
    pub(super) fn desk_thread_end_sessions(&mut self, thread: u64, agents: Vec<String>) {
        if agents.is_empty() {
            return;
        }
        crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.thread_sessions_ending",
            "thread": thread, "agents": agents,
        }));
        #[cfg(test)]
        self.desk.sessions_ended.extend(agents.iter().cloned());
        let failed = move |id: &str, code: &str| {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.thread_session_end_failed",
                "thread": thread, "agent_id": id, "code": code,
            }));
        };
        let Some(handle) = self.desk.handle.clone() else {
            return agents.iter().for_each(|id| failed(id, "desk_unavailable"));
        };
        let role = format!("{HIDE_THREAD_ROLE}:{thread}");
        let mut runs = Vec::with_capacity(agents.len());
        for id in agents {
            match self.hide_delivery(&role) {
                Ok(delivery) => runs.push((delivery, id)),
                Err(code) => failed(&id, &code),
            }
        }
        if runs.is_empty() {
            return;
        }
        let ending = std::sync::Arc::clone(&self.desk.sessions_ending);
        lock(&ending).extend(runs.iter().map(|(_, id)| id.clone()));
        self.desk_hold_left_thread_end(thread);
        let ids: Vec<String> = runs.iter().map(|(_, id)| id.clone()).collect();
        let held = std::sync::Arc::clone(&ending);
        let spawned = std::thread::Builder::new()
            .name("hide-core-desk-thread-sessions-end".into())
            .spawn(move || {
                for ((client, authority, actor), id) in runs {
                    let command = AgentCommand::End {
                        id: id.clone(),
                        actor: None,
                        keep_pane: false,
                    };
                    if let Err(code) = crate::coordination::run(client, authority, actor, command) {
                        failed(&id, &code);
                    }
                    lock(&held).remove(&id);
                }
                handle.apply(move |runtime| runtime.desk_release_left_thread_end(thread));
            });
        if spawned.is_err() {
            let mut ending = lock(&ending);
            for id in &ids {
                ending.remove(id);
                failed(id, "thread_unavailable");
            }
            drop(ending);
            self.desk_release_left_thread_end(thread);
        }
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
            && lock(&self.desk.sessions_ending).contains(id)
            && ledger
                .agents
                .iter()
                .find(|record| &record.id == id && !record.ended)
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
    use serde_json::json;

    use super::super::parent::tests::{Bot, CHILD_PANE};
    use super::super::thread_call::tests::{call, rows};
    use crate::coordination::started::tests::{Child, pane_on, spawn};
    use crate::model::TurnEnd;

    const NODE: &str = "test-node";

    /// Thread 1 with two sessions of its own, the first at work and the
    /// second at rest, and a mission's Conductor it handed off: its row and
    /// the mission's title.
    fn thread_with_a_mission(fixture: &mut Bot) -> (serde_json::Value, String) {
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
        let conductor = fixture.ledger.agents.last().unwrap().id.clone();
        fixture.install();
        let mut mission = crate::missions::tests::mission();
        mission.conductor.agent_id = Some(conductor.clone());
        let title = mission.title().to_owned();
        fixture.runtime.missions.book.missions.push(mission);
        let conducting = pane_on(NODE, "w1:p4", "w1:p4");
        fixture.lay(&[
            (CHILD_PANE, &child, None, 1),
            ("w1:p3", &second, Some(TurnEnd::Done), 1),
            ("w1:p4", &conducting, None, 1),
        ]);
        fixture.runtime.compose_desk_sections();
        let row = rows(&fixture.runtime)
            .into_iter()
            .find(|row| row["number"] == 1)
            .expect("thread 1's row");
        assert_eq!(row["running"], 3, "its two sessions and the Conductor run");
        (row, title)
    }

    /// The question names what `세션도 끝내기` ends: the thread's own
    /// sessions with the marks their rows wear, never the Conductor of the
    /// mission it handed off, which it names as staying.
    #[test]
    fn a_thread_s_row_lists_its_own_sessions_and_the_mission_it_leaves() {
        let root = tempfile::tempdir().unwrap();
        let mut fixture = Bot::new(root.path());
        let (row, title) = thread_with_a_mission(&mut fixture);
        let marks: Vec<_> = fixture
            .runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .map(|agent| serde_json::to_value(agent.mark).unwrap())
            .collect();
        let ending = &row["ending"];
        let panes: Vec<&str> = ending["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|session| session["pane_id"].as_str().unwrap())
            .collect();
        assert_eq!(panes, [CHILD_PANE, "w1:p3"], "the Conductor is not listed");
        assert_eq!(ending["sessions"][0]["mark"], marks[0]);
        assert_eq!(ending["sessions"][1]["mark"], marks[1]);
        assert_eq!(ending["sessions"][0]["working"], true, "the first works");
        assert_eq!(ending["sessions"][1]["working"], false, "the second rests");
        assert_eq!(
            ending["missions"],
            json!([{"id": "mission-1", "title": title}])
        );
        assert_eq!(ending["mission_sessions"], 1);
    }

    /// `세션도 끝내기` is the delete itself: one call ends the thread's own
    /// sessions, and only those, while `스레드만 지우기` ends none.
    #[test]
    fn deleting_a_thread_with_its_sessions_ends_its_own_sessions_in_the_same_call() {
        for end_sessions in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let mut fixture = Bot::new(root.path());
            thread_with_a_mission(&mut fixture);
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
            let (first, second) = (id(CHILD_PANE), id("w1:p3"));
            let runtime = &mut fixture.runtime;
            assert_eq!(
                call(
                    runtime,
                    json!({"delete": {"thread": 1, "end_sessions": end_sessions}})
                ),
                Ok(json!({"thread": 1}))
            );
            let expected = if end_sessions {
                vec![first, second]
            } else {
                Vec::new()
            };
            assert_eq!(
                runtime.desk.sessions_ended, expected,
                "end_sessions {end_sessions}"
            );
            // Asked again, the thread is gone and nothing more is ended.
            call(
                runtime,
                json!({"delete": {"thread": 1, "end_sessions": end_sessions}}),
            )
            .unwrap();
            assert_eq!(runtime.desk.sessions_ended, expected);
        }
    }

    /// Once a deleted thread left, its identity may end the sessions its
    /// `세션도 끝내기` is ending, and nothing else: not another session of
    /// its own, not the Conductor it handed off, and not before it left.
    #[test]
    fn a_deleted_thread_may_end_only_the_sessions_its_delete_handed_it() {
        let root = tempfile::tempdir().unwrap();
        let mut fixture = Bot::stored(root.path());
        thread_with_a_mission(&mut fixture);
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
        super::lock(&runtime.desk.sessions_ending).extend([first.clone(), conductor.clone()]);
        let may = |runtime: &crate::runtime::Runtime, id: &str| {
            let end = crate::coordination::Mutation::End {
                id: id.to_owned(),
                actor: None,
            };
            runtime.desk_left_thread_ends_its_session(&thread.pane_id, &thread, &end, &ledger)
        };
        assert!(!may(runtime, &first), "not while the thread is there");
        call(runtime, json!({"delete": {"thread": 1}})).unwrap();
        assert!(may(runtime, &first), "a session its delete handed it");
        assert!(!may(runtime, &second), "not one its delete did not hand it");
        assert!(
            !may(runtime, &conductor),
            "never the Conductor it handed off"
        );
        let other = crate::delivery::Actor::desk_thread(2, NODE);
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
