//! A start that failed is told by its ledger record, whatever Desk's queue
//! still keeps of it (with-hide/hide#4585): its card reads failed and its
//! thread rests, and `다시 시도` goes on with the same start.

use std::collections::HashSet;
use std::sync::{Arc, MutexGuard};

use super::tests::{card, desk, session_row, spawn_command, thread_row};
use crate::coordination::identity_wait::{IdentityWait, Owed};
use crate::coordination::started::tests::register;
use crate::coordination::{Command, Mutation, apply, executor};
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
use crate::delivery::typed::SendRoute;
use crate::desk::MAX_QUEUE;
use crate::model::{DeskJobFailure, DeskJobReason, DeskJobState, DeskThreadState};
use crate::node::TEST_NODE;
use crate::runtime::Runtime;
use crate::runtime::desk::{DeskEvent, JobPayload};

/// The pane the start opened, gone since.
const PANE: &str = "p-gone";

/// A thread's start as a run that ended partway left it in the ledger: no
/// agent registered, and nothing owing one.
struct Left {
    /// Its cards are read by the run that holds the start line, which every
    /// test on this process shares.
    turn: MutexGuard<'static, ()>,
    runtime: Runtime,
    thread: u64,
    spawn: String,
    command: Command,
}

/// One that ended before it made its place.
fn reserved_start(root: &std::path::Path) -> Left {
    let turn = crate::recover::lock(&executor::SPAWN_TURN);
    let mut runtime = desk(root, &[]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    let caller = Actor::desk_thread(thread, TEST_NODE);
    let mut ledger = Ledger::default();
    let parent = register(&mut ledger, &caller);
    let mut command = spawn_command("fix", None);
    if let Command::Spawn {
        parent: under,
        brief,
        ..
    } = &mut command
    {
        *under = Some(parent.clone());
        *brief = Some("fix it".into());
    }
    let reserve = Mutation::Reserve {
        parent,
        command: command.clone(),
    };
    let spawn = apply(&mut ledger, &caller, &reserve, 1).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.desk_thread_spawned(thread, "intent-fix");
    runtime.refresh_desk_jobs();
    Left {
        turn,
        runtime,
        thread,
        spawn,
        command,
    }
}

/// One that ended after its pane was made and its brief typed, the pane gone
/// since: the record of with-hide/hide#4585.
fn left_start(root: &std::path::Path) -> Left {
    let mut left = reserved_start(root);
    let caller = Actor::desk_thread(left.thread, TEST_NODE);
    let mut ledger = (*left.runtime.delivery_state().unwrap()).clone();
    let mut step = |mutation| apply(&mut ledger, &caller, &mutation, 1).unwrap();
    let spawn = left.spawn.clone();
    step(Mutation::Advance {
        open_folder: false,
        seed_tab: None,
        id: spawn.clone(),
        path: Some("/repo-fix".into()),
        made: true,
        pane: Some(PANE.into()),
        terminal: Some("term-gone".into()),
        shell: None,
        child: None,
    });
    step(Mutation::Typed {
        id: spawn.clone(),
        profile: None,
    });
    step(Mutation::BriefTyping { id: spawn.clone() });
    step(Mutation::Briefed {
        id: spawn,
        route: SendRoute::Typed,
    });
    left.runtime.delivery_ledger = Ok(Arc::new(ledger));
    left.runtime.refresh_desk_jobs();
    left
}

fn requeue() -> DeskEvent {
    DeskEvent::JobRequeue(JobPayload {
        id: "intent-fix".into(),
    })
}

/// The queue never held the start (its hided ended before the answer),
/// holds its failure, or let it go for later ones: its card reads failed and
/// its thread rests each time, and only the failure's own words go with the
/// queue's entry. With its pane gone it can never go on, so no other try is
/// offered.
#[test]
fn a_failed_start_is_no_work_whatever_the_queue_keeps_of_it() {
    let root = tempfile::tempdir().unwrap();
    let Left {
        turn: _turn,
        mut runtime,
        thread,
        command,
        ..
    } = left_start(root.path());
    let read = |runtime: &Runtime| {
        // As its thread reads it, past the section's newest cards.
        let card = runtime
            .desk_cards_of(
                &runtime.desk_card_index(),
                Some(&HashSet::from(["intent-fix"])),
            )
            .pop()
            .expect("its card");
        assert!(!card.has_work());
        assert_eq!(card.pane_id, None, "the pane is no longer its own");
        assert!(card.no_retry);
        (
            card.state,
            card.reason,
            card.failure,
            thread_row(runtime, thread).state,
        )
    };
    let unsaid = (
        DeskJobState::Failed,
        Some(DeskJobReason::SpawnFailed),
        None,
        DeskThreadState::Done,
    );
    assert_eq!(read(&runtime), unsaid, "the queue never held it");

    runtime.fail_test_desk_start(command, "branch_in_use");
    assert_eq!(
        read(&runtime),
        (
            DeskJobState::Failed,
            Some(DeskJobReason::SpawnFailed),
            Some(DeskJobFailure::BranchInUse),
            DeskThreadState::Done,
        )
    );

    for at in 0..MAX_QUEUE {
        runtime.fail_test_desk_start(
            spawn_command(&format!("later{at}"), None),
            "agent_not_started",
        );
    }
    assert!(
        !runtime
            .desk
            .stored
            .queue
            .iter()
            .any(|job| job.intent == "intent-fix"),
        "the queue let its oldest failure go"
    );
    assert_eq!(read(&runtime), unsaid, "and it is still a failed start");
}

/// The start reads starting, and its thread working, exactly while a run
/// carries it, with no publish of the rows in between.
#[test]
fn a_start_reads_starting_only_while_a_run_carries_it() {
    let root = tempfile::tempdir().unwrap();
    let Left {
        turn: _turn,
        mut runtime,
        thread,
        spawn,
        ..
    } = left_start(root.path());
    let read = |runtime: &Runtime| {
        (
            card(runtime, "fix").state,
            thread_row(runtime, thread).state,
        )
    };

    let line = executor::hold_start_line(&spawn);
    runtime.start_line_moved(None);
    assert_eq!(
        read(&runtime),
        (DeskJobState::Starting, DeskThreadState::Working)
    );

    drop(line);
    runtime.start_line_moved(None);
    assert_eq!(
        read(&runtime),
        (DeskJobState::Failed, DeskThreadState::Done)
    );
}

/// A pane id can name another agent's pane later: once nothing owes the
/// start an agent, one at work there is not its own.
#[test]
fn a_failed_start_does_not_follow_another_agent_in_its_old_pane() {
    let root = tempfile::tempdir().unwrap();
    let Left {
        turn: _turn,
        mut runtime,
        thread,
        ..
    } = left_start(root.path());
    runtime.snapshot.navigator.agents = vec![session_row(PANE, "another", false, true)];
    runtime.refresh_desk_jobs();
    assert_eq!(card(&runtime, "fix").state, DeskJobState::Failed);
    assert_eq!(thread_row(&runtime, thread).state, DeskThreadState::Done);
}

/// While the ledger still owes the start its agent, its card follows that
/// agent in the pane it was left in, on this machine or a device: open while
/// it works, failed with the pane to open once it rests.
#[test]
fn a_failed_start_follows_the_agent_it_left_on_this_machine_and_on_a_device() {
    for (machine, pane) in [
        (None, PANE.to_owned()),
        (Some("mini"), crate::address::scoped_pane_id("mini", PANE)),
    ] {
        let root = tempfile::tempdir().unwrap();
        let Left {
            turn: _turn,
            mut runtime,
            thread,
            spawn,
            ..
        } = left_start(root.path());
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        ledger.spawns[0].machine = machine.map(str::to_owned);
        ledger.identity_waits.push(IdentityWait {
            id: "wait-1".into(),
            machine: machine.unwrap_or(TEST_NODE).into(),
            pane: PANE.into(),
            name: "child-fix".into(),
            kind: "codex".into(),
            owed: Owed::Spawn { spawn },
        });
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        for (working, state, of) in [
            (true, DeskJobState::Open, DeskThreadState::Working),
            (false, DeskJobState::Failed, DeskThreadState::Done),
        ] {
            runtime.snapshot.navigator.agents = vec![session_row(&pane, "left", false, working)];
            runtime.refresh_desk_jobs();
            let card = card(&runtime, "fix");
            assert_eq!(card.state, state, "{machine:?}");
            assert_eq!(thread_row(&runtime, thread).state, of, "{machine:?}");
            if !working {
                assert_eq!(card.pane_id.as_ref(), Some(&pane), "{machine:?}");
            }
        }
    }
}

/// `다시 시도` on a failed start that made no place yet, and that the queue
/// holds no more, asks for the same start: the ledger answers it with the
/// record it has and makes no second one, and a second press while it starts
/// asks nothing more.
#[test]
fn trying_again_goes_on_with_a_start_the_queue_holds_no_more() {
    let root = tempfile::tempdir().unwrap();
    let Left {
        turn: _turn,
        mut runtime,
        thread,
        spawn,
        ..
    } = reserved_start(root.path());
    assert!(runtime.desk.stored.queue.is_empty());
    assert!(!card(&runtime, "fix").no_retry);

    assert!(runtime.desk_event(requeue()));
    assert_eq!(runtime.desk.launched, ["intent-fix"]);
    assert_eq!(card(&runtime, "fix").state, DeskJobState::Starting);
    assert_eq!(thread_row(&runtime, thread).state, DeskThreadState::Working);
    runtime.desk_event(requeue());
    assert_eq!(runtime.desk.launched, ["intent-fix"]);

    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let parent = ledger.spawns[0].parent.clone();
    let again = apply(
        &mut ledger,
        &Actor::desk_thread(thread, TEST_NODE),
        &Mutation::Reserve {
            parent,
            command: runtime.desk.stored.queue[0].command.clone(),
        },
        2,
    )
    .unwrap();
    assert_eq!(again["id"], spawn);
    assert_eq!(ledger.spawns.len(), 1);
}
