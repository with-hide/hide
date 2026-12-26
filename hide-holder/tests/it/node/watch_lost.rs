//! A node that stops reading for a while, as a stopped or overloaded daemon
//! does: each holder gives up the watch it can no longer write, and the node
//! follows its panes again by itself.
use super::*;
use crate::role::EXIT_TOLD;

/// Holds each call of a sink while it is closed, so the node reads no watch.
#[derive(Default)]
struct Gate {
    closed: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    fn set(&self, closed: bool) {
        *self.closed.lock().unwrap() = closed;
        self.opened.notify_all();
    }

    fn pass(&self) {
        let closed = self.closed.lock().unwrap();
        drop(self.opened.wait_while(closed, |closed| *closed).unwrap());
    }
}

/// Opens the gate however the test ends, so no thread of the node's stays.
struct Open(Arc<Gate>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

fn busy(facts: &PaneFacts) -> bool {
    facts.screen
        == ScreenRead::Read {
            state: ScreenState::Working,
            rule: Some("busy".to_owned()),
        }
}

fn lost(facts: &PaneFacts) -> bool {
    facts.screen
        == ScreenRead::Unknown {
            reason: WATCH_LOST.to_owned(),
        }
}

/// Three panes lose their watches at once while the node reads nothing. The
/// one whose holder lives is followed again, read by its rules, with what
/// changed meanwhile; the one whose program exited meanwhile is told ended;
/// and the one whose holder was killed is left as it was, never opened
/// again.
#[test]
fn a_node_that_stopped_reading_follows_the_panes_whose_holders_live_again() {
    let _listening = diagnostics();
    let folder = Folder::new();
    let node = Node::start(folder.home.path(), &folder.state);
    let ended = Arc::new(Mutex::new(Vec::<String>::new()));
    node.holders().watch_ends(Arc::new({
        let ended = Arc::clone(&ended);
        move |pane: &str| ended.lock().unwrap().push(pane.to_owned())
    }));
    let told = Arc::new(Told::default());
    let gate = Arc::new(Gate::default());
    let _open = Open(Arc::clone(&gate));
    node.holders().watch_facts(Arc::new({
        let sink = told.sink();
        let gate = Arc::clone(&gate);
        move |pane: &str, facts: &PaneFacts| {
            gate.pass();
            sink(pane, facts);
        }
    }));

    let panes = ["lives", "exits", "killed"].map(|what| format!("wl-{what}"));
    let [lives, exits, killed] = &panes;
    for pane in &panes {
        let mut env = vec![
            (ROLE.into(), "retitle_until_told".into()),
            (GO.into(), folder.go().into()),
        ];
        if pane == exits {
            env.push((EXIT_TOLD.into(), "1".into()));
        }
        node.start_pane(&request(
            folder.home.path(),
            pane,
            role_program("retitle_until_told"),
            env,
        ));
        // Only its watch can say this pane ended.
        node.service.control(TerminalControl::Release {
            pane: pane.clone(),
            message: "off screen".to_owned(),
        });
        node.holders()
            .set_rules(
                pane,
                Some(ScreenRules {
                    agent: "test".to_owned(),
                    sets: vec![RuleSet {
                        source: "built-in".to_owned(),
                        version: "1".to_owned(),
                        min_engine_version: 1,
                        manifest: r#"{"version":"1","min_engine_version":1,"rules":[{"id":"busy","state":"working","contains":["busy"]}]}"#.to_owned(),
                    }],
                }),
            )
            .unwrap();
        told.wait(pane, "its screen read by its rules", busy);
    }

    gate.set(true);
    for pane in &panes {
        let log = layout::holder_log(&folder.state, pane);
        wait_until("the holder to give up the watch", || {
            std::fs::read_to_string(&log)
                .unwrap_or_default()
                .contains("holder.watch_closed")
        });
    }
    std::fs::write(folder.go(), b"").unwrap();
    wait_until("the program's exit to be recorded", || {
        folder.record(exits).phase == Phase::Ended
    });
    hide_platform::process::kill_tree(folder.record(killed).holder.unwrap().pid).unwrap();
    gate.set(false);

    for pane in &panes {
        wait_diagnostic("pane_holder.watch_lost", |record| {
            record["pane_id"] == **pane
        });
    }
    let now = told.wait(lives, "its watch followed again", |facts| {
        facts.title.as_deref() == Some("settled")
    });
    assert!(busy(&now), "{now:?}");
    wait_until("the exited pane's end", || {
        !ended.lock().unwrap().is_empty()
    });
    wait_diagnostic("pane_holder.watch_not_followed_again", |record| {
        record["pane_id"] == **killed && record["reason"] == "holder_ended"
    });
    assert_eq!(*ended.lock().unwrap(), std::slice::from_ref(exits));
    let left = told.wait(killed, "its watch lost", lost);
    assert!(left.title.is_some(), "{left:?}");
    for pane in &panes {
        let said = told
            .facts
            .lock()
            .unwrap()
            .iter()
            .filter(|(named, facts)| named == pane && lost(facts))
            .count();
        assert_eq!(said, 1, "{pane} was told its watch was lost more than once");
    }
    node.holders()
        .terminate(node.owner(), &node.service, lives)
        .unwrap();
}
