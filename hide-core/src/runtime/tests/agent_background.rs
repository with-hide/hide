//! An agent whose conversation Claude Code moved to its own background
//! session, outside its pane (`/bg` or `←`, with-hide/hide#4066): Hide types
//! nothing for it there (operator decision 2026-12-16), so every answer reads
//! it `background`, no letter reaches it, and it is reachable again once its
//! session is taken up in its pane (docs/delivery/commands.md, An agent in
//! its background).

use super::agent_sleep::{delivery_agent, delivery_panes};
use super::closed_registrations::{Store, life_of};
use super::tree_reopen::{registered_tree, registration_of, session_of};
use super::*;
use crate::delivery::answer::Runtime as Life;
use crate::labels::overlay::LabelOverlay;
use hide_session::turns::{TurnMark, WakeMark};

/// The background session a [`moved`] conversation went on in.
pub(in crate::runtime) const WENT_ON_IN: &str = "background-session";

/// agent-3 runs in `w1:p3`; the tree's letter from agent-2 waits for it.
const PANE: &str = "w1:p3";
const AGENT: &str = "agent-3";
const EVERY: [&str; 5] = ["w1:p1", "w1:p2", "w1:p3", "w1:p4", "w5:p5"];

/// The label overlay of a Claude Code pane whose session `session` was read
/// to these records.
pub(in crate::runtime) fn read_overlay(
    pane: &str,
    session: &str,
    marks: &[TurnMark],
) -> LabelOverlay {
    let mut turns = hide_session::turns::TurnTracker::default();
    for (offset, mark) in marks.iter().enumerate() {
        turns.fold(offset as u64 * 10, mark);
    }
    let record = crate::labels::store::PaneRecord {
        owner: hide_session::label_reference_token("claude", "id", session),
        native_session_id: Some(session.to_owned()),
        turns: Some(turns),
        turns_seq: Some(4),
        ..Default::default()
    };
    LabelOverlay::of_records([(&pane.to_owned(), &record)], true, false)
}

/// The records of a session whose conversation Claude Code moved to its
/// background, [`WENT_ON_IN`] (`continued-in`), and, when `resumed`, then
/// took up again in the pane (`claude --resume` writes its `SessionStart`
/// hook's record).
pub(in crate::runtime) fn moved(resumed: bool) -> Vec<TurnMark> {
    let mut marks = vec![
        TurnMark::Prompt,
        TurnMark::Reply,
        TurnMark::Completed { turn: None },
        TurnMark::ContinuedElsewhere {
            session: WENT_ON_IN.to_owned(),
        },
    ];
    if resumed {
        marks.push(TurnMark::Wake(vec![WakeMark::Boot]));
    }
    marks
}

/// One pass of this machine over every pane of the tree, with `PANE`'s
/// session read as `marks`. While `client` the pane runs a client of the
/// background session, which reports no session (`claude attach`), as
/// Claude Code leaves it after `/bg`; otherwise the agent's own process
/// still runs there, showing the background session or its list (`←`).
fn observe(runtime: &mut Runtime, marks: &[TurnMark], client: bool) {
    let node = runtime.node.as_str().to_owned();
    let agents = EVERY
        .iter()
        .map(|pane| {
            if *pane == PANE && client {
                serde_json::json!({"pane_id": pane, "agent": "claude", "agent_status": "working"})
            } else {
                delivery_agent(registration_of(pane), pane, "claude", &session_of(pane))
            }
        })
        .collect();
    let labels = read_overlay(PANE, &session_of(PANE), marks);
    runtime.observe_delivery_laid(&node, &delivery_panes(agents), Some("scope"), Some(&labels));
}

/// The letter sent under `intent`: its state and why it did not reach its
/// recipient, when it says.
fn letter(store: &Store, intent: &str) -> (crate::delivery::ledger::State, Option<String>) {
    let runtime = store.shared.lock().unwrap();
    let ledger = runtime.delivery_state().unwrap();
    let letter = ledger
        .letters
        .iter()
        .find(|letter| letter.intent == intent)
        .unwrap_or_else(|| panic!("no letter under {intent}"));
    (
        letter.state,
        letter
            .bell_failure
            .as_ref()
            .map(|failure| failure.code.clone()),
    )
}

/// Every answer reads the agent `background` while its conversation runs in
/// its own background session, whether its own process still runs in the
/// pane or a client that reports no session does: a letter to it, by id or
/// by pane, is refused at once with why, the letters that waited for it end
/// saying why, no bell is rung into its pane, and `hide agent show` cannot
/// read what it does. Taking its session up in the pane again makes it
/// reachable, and the other agents are untouched throughout.
#[test]
fn an_agent_in_its_background_takes_no_letter_until_its_session_is_taken_up_again() {
    use crate::delivery::ledger::State::{NoRecipient, Pending};
    for client in [false, true] {
        let store = Store::beside(registered_tree());
        assert_eq!(store.send(AGENT, "before")["state"], "pending");
        observe(&mut store.shared.lock().unwrap(), &moved(false), client);
        {
            let runtime = store.shared.lock().unwrap();
            assert_eq!(
                life_of(&runtime, AGENT),
                Life::Background,
                "client {client}"
            );
            assert_eq!(life_of(&runtime, "agent-2"), Life::Running);
            let ledger = runtime.delivery_state().unwrap();
            let record = ledger
                .agents
                .iter()
                .find(|record| record.id == AGENT)
                .unwrap();
            let shown = serde_json::to_value(crate::coordination::agent_view(
                record,
                &ledger,
                &runtime.registration_facts(&ledger.agents),
                record.actor.pane_reader(),
            ))
            .unwrap();
            assert_eq!(shown["runtime"], "background");
            assert_eq!(shown["connection"], "disconnected");
            let state = runtime
                .agent_state_facts(&record.actor, &[])
                .state(Some(Life::Background), record.parent.as_deref());
            assert_eq!(
                serde_json::to_value(&state).unwrap()["activity"],
                "unknown",
                "client {client}"
            );
            assert_eq!(
                runtime
                    .delivery_bell_verdict(
                        &record.actor,
                        crate::delivery::doorbell::Patience {
                            arrived_at_unix_ms: 0,
                            now: false,
                            forced: false,
                            answers: false,
                        },
                        crate::delivery::worker::now(),
                    )
                    .err(),
                Some(if client {
                    crate::delivery::doorbell::Hold::Absent
                } else {
                    crate::delivery::doorbell::Hold::Background
                }),
                "no bell is typed into what the pane shows"
            );
        }
        for target in [AGENT, PANE] {
            assert_eq!(
                store.prepared(target, "after").err().as_deref(),
                Some("target_in_background"),
                "{target}, client {client}"
            );
        }
        assert_eq!(store.send("agent-2", "elsewhere")["state"], "pending");
        store.pass();
        for intent in ["before", "ask"] {
            assert_eq!(
                letter(&store, intent),
                (NoRecipient, Some("target_in_background".to_owned())),
                "{intent}, client {client}"
            );
        }
        assert_eq!(letter(&store, "elsewhere"), (Pending, None));

        // `claude stop <background id>`, then `claude --resume <session>` in
        // the pane: the agent's own process reports its session again.
        observe(&mut store.shared.lock().unwrap(), &moved(true), false);
        assert_eq!(
            life_of(&store.shared.lock().unwrap(), AGENT),
            Life::Running,
            "client {client}"
        );
        assert_eq!(store.send(AGENT, "back")["state"], "pending");
        store.pass();
        assert_eq!(letter(&store, "back"), (Pending, None));
    }
}
