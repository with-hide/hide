//! The core's lists against the notice table (`agent_state::notice_table`,
//! mission-132): for every kind of item a runtime that holds one of it, and
//! where the core's own lists put it, the sidebar's 내 차례 and 읽을 것, the
//! task list's groups, the row's mark, the bot tile, the automation line's
//! number, the phone's lists, the notifier's list (`TurnList`), the app's
//! number, the device tile and what a machine that opens this one shows of it, each as the table says, or as its known gap
//! says while the core decides that gap; the screens' surfaces are read from
//! the one notice list the snapshot carries (`agent_state::notices`,
//! mission-135). What the screens draw of it is
//! `web/src/noticeSurfaces.test.ts`'s.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::*;
use crate::agent_state::notice_table::{self, Decider, NoticeKind, Place, Surface};
use crate::agent_state::notices::{NoticePlace, Notices};
use crate::agent_state::phone::{
    PhoneAutomations, PhoneBots, PhoneMissions, PhoneNotices, Projection,
};
use crate::agent_state::push::{OwnAsks, TurnList};
use crate::agent_state::sessions::Revisit;
use crate::agent_state::tally::scope::OwnGroups;
use crate::agent_state::tally::tasks::TaskGroup;
use crate::agent_state::{AgentGroup, RowMark};
use serde_json::{Value, json};

/// What a fixture holds, by the id each list names it by.
enum Item {
    Agent(&'static str),
    Mission(&'static str),
    Automation(&'static str),
    Thread(u64),
    /// A paired machine, by its device id, whose update failed.
    PeerUpdate(&'static str),
}

/// Where the core put the item on each surface it decides.
type Cells = BTreeMap<Surface, Option<Place>>;

fn group(name: &str) -> Option<Place> {
    match name {
        "needs_you" => Some(Place::NEEDS_YOU),
        "done" => Some(Place::DONE),
        "working" => Some(Place::WORKING),
        "seen" => Some(Place::SEEN),
        other => panic!("no group {other}"),
    }
}

fn place(group: AgentGroup) -> Option<Place> {
    Some(Place::Group(group))
}

fn task(group: TaskGroup) -> Option<Place> {
    match group {
        TaskGroup::NeedsYou => Some(Place::NEEDS_YOU),
        TaskGroup::Done => Some(Place::DONE),
        TaskGroup::Working => Some(Place::WORKING),
        TaskGroup::Revisit | TaskGroup::Resting | TaskGroup::Cleanup => Some(Place::SEEN),
    }
}

/// A row's mark by its tone: the operator's turn, read or not, a result to
/// read, work in progress, or a quiet ring.
fn mark(mark: RowMark, read: bool, unread: bool) -> Option<Place> {
    match mark {
        RowMark::Turn if read => Some(Place::SEEN),
        RowMark::Turn => Some(Place::NEEDS_YOU),
        RowMark::Going | RowMark::Waiting => Some(Place::WORKING),
        RowMark::Done | RowMark::Unread | RowMark::Look => Some(Place::DONE),
        RowMark::Quiet | RowMark::Unknown | RowMark::Asleep if unread => Some(Place::DONE),
        RowMark::Quiet | RowMark::Unknown | RowMark::Asleep => Some(Place::SEEN),
    }
}

fn counted(yes: bool) -> Option<Place> {
    yes.then_some(Place::Counted)
}

/// The sections hided keeps for the phone and the notices
/// (`hided/src/mobile/projection.rs`).
fn rest(runtime: &Runtime) -> Value {
    json!({
        "navigator": {
            "agents": &runtime.snapshot.navigator.agents,
            "workspaces": &runtime.snapshot.navigator.workspaces,
            "devices": &runtime.snapshot.navigator.devices,
            "agent_scope": &runtime.snapshot.navigator.agent_scope,
            "notices": notices(runtime),
        },
        "status": {"remote": &runtime.snapshot.status.remote},
        "missions": &runtime.snapshot.missions,
    })
}

fn local(runtime: &Runtime) -> String {
    runtime.snapshot.navigator.devices[0].id.clone()
}

fn projection(runtime: &Runtime) -> Projection {
    crate::agent_state::phone::project(&rest(runtime), &local(runtime))
}

fn bots(runtime: &Runtime) -> PhoneBots {
    PhoneBots::project(
        runtime.snapshot.desk.as_deref(),
        runtime.snapshot.desk_threads.as_deref(),
    )
}

/// The one list every notice reads, as hided builds it.
fn turn_list(runtime: &Runtime) -> TurnList {
    TurnList::of(
        &projection(runtime),
        &bots(runtime),
        &OwnAsks::read(&rest(runtime), runtime.snapshot.automations.as_deref()),
    )
}

/// The one notice list as the core lays it on the snapshot at a publish
/// (`agent_state::notices`).
fn notices(runtime: &Runtime) -> Notices {
    crate::agent_state::notices::Memo::default().compose(&runtime.snapshot)
}

/// The notice list as the phone reads it (`PhoneNotices`, mission-135
/// phone): what its frame carries and its 알림 tab counts.
fn phone_notices(runtime: &Runtime) -> PhoneNotices {
    PhoneNotices::project(&notices(runtime), &projection(runtime))
}

/// The group the phone's list stands an item at `place` in, when its words
/// are in their frame (`framed`): where the phone draws its line.
fn on_phone(
    runtime: &Runtime,
    place: impl Fn(&NoticePlace) -> bool,
    framed: impl Fn(AgentGroup) -> bool,
) -> Option<Place> {
    phone_notices(runtime)
        .items
        .iter()
        .find(|item| place(&item.place) && framed(item.group))
        .map(|item| Place::Group(item.group))
}

/// Whether the notice list holds a `group` item of `kind` at `place`.
fn listed(
    list: &Notices,
    kind: NoticeKind,
    group: AgentGroup,
    place: impl Fn(&NoticePlace) -> bool,
) -> bool {
    list.items
        .iter()
        .any(|item| item.kind == kind && item.group == group && place(&item.place))
}

/// Where the core's counts and tiles stand in a settled `runtime`, which
/// holds one item.
fn counts(runtime: &Runtime) -> Cells {
    let scope = &runtime.snapshot.navigator.agent_scope;
    let threads = runtime.snapshot.desk_threads.as_deref();
    let list = notices(runtime);
    let mut cells = Cells::new();
    cells.insert(
        Surface::DeviceTile,
        if list.tiles.iter().any(|tile| tile.needs_you > 0) {
            Some(Place::NEEDS_YOU)
        } else if list.tiles.iter().any(|tile| tile.done > 0) {
            Some(Place::DONE)
        } else {
            None
        },
    );
    cells.insert(Surface::AppBadge, counted(scope.needs_you_lines > 0));
    cells.insert(
        Surface::PhoneTab,
        counted(phone_notices(runtime).needs_you > 0),
    );
    cells.insert(
        Surface::AutomationCount,
        counted(
            runtime
                .snapshot
                .automations
                .as_ref()
                .is_some_and(|section| section.unseen > 0),
        ),
    );
    let tiles = threads
        .map(|section| section.bots.as_slice())
        .unwrap_or_default();
    let working = list
        .items
        .iter()
        .any(|item| item.kind == NoticeKind::BotThreadWorking && item.group == AgentGroup::Working);
    cells.insert(
        Surface::BotTile,
        if tiles.iter().any(|bot| bot.turn) {
            Some(Place::NEEDS_YOU)
        } else if tiles.iter().any(|bot| bot.unread) {
            Some(Place::DONE)
        } else if working {
            Some(Place::WORKING)
        } else {
            None
        },
    );
    cells
}

/// Where the core's lists put `item` in a settled `runtime`.
fn observe(runtime: &Runtime, item: &Item) -> Cells {
    let scope = &runtime.snapshot.navigator.agent_scope;
    // Each kind of own line the scope lists, by the group it stands in: a new
    // kind of own line does not compile here until it has a kind, a row and
    // a fixture.
    let OwnGroups {
        mission_asks: mission_group,
        automation_asks: ask_group,
        automation_looks: look_group,
        desk_asks: desk_group,
        desk_reads: read_group,
        connection_requests: _,
        peer_updates: peer_update_group,
    } = scope.own_groups;
    let phone = projection(runtime);
    let list = turn_list(runtime);
    let rung = |id: &str| list.rows().any(|row| row.notice.key.pane_id == id);
    let threads = runtime.snapshot.desk_threads.as_deref();
    let mut cells = counts(runtime);
    match item {
        Item::Agent(pane) => {
            let raised = runtime
                .snapshot
                .navigator
                .devices
                .iter()
                .flat_map(|device| &device.agent_scope.raised)
                .find(|raised| {
                    raised
                        .shown
                        .iter()
                        .chain(&raised.more)
                        .any(|row| row.pane_id == *pane)
                })
                .and_then(|raised| place(raised.group));
            cells.insert(Surface::Sidebar, raised);
            let card = runtime
                .snapshot
                .navigator
                .devices
                .iter()
                .flat_map(|device| &device.agent_scope.tasks.cards)
                .find(|card| card.root == *pane)
                .and_then(|card| task(card.group));
            cells.insert(Surface::Tasks, card);
            let row = runtime
                .snapshot
                .navigator
                .agents
                .iter()
                .chain(
                    runtime
                        .snapshot
                        .status
                        .remote
                        .iter()
                        .filter_map(|remote| remote.session.as_ref())
                        .flat_map(|session| &session.agents),
                )
                .find(|row| row.pane_id == *pane)
                .expect("the fixture's row");
            cells.insert(
                Surface::RowMark,
                mark(RowMark::of(row), row.state.mark_tone.read, false),
            );
            let listed = phone
                .agents()
                .find(|row| row.pane_id == *pane)
                .and_then(|row| group(&row.group));
            cells.insert(Surface::Phone, listed);
            cells.insert(Surface::Push, counted(rung(pane)));
        }
        Item::Mission(id) => {
            let asks = scope.mission_asks.iter().any(|ask| ask == id);
            let line = if asks { place(mission_group) } else { None };
            cells.insert(Surface::Sidebar, line);
            cells.insert(Surface::Tasks, line);
            let frame = PhoneMissions::project(&rest(runtime), &local(runtime), &phone);
            // The phone's list draws a mission's own line for these kinds
            // (`OWN_LINE_OF` in `web/src/mobile/protocol.ts`); a thread's
            // mission item is there for its 미션 tab alone.
            let own = phone_notices(runtime).items.iter().any(|item| {
                matches!(
                    item.kind,
                    NoticeKind::MissionAsk | NoticeKind::FinishedMissionAsk
                ) && matches!(&item.place, NoticePlace::Mission { id: listed, .. } if listed == id)
            });
            cells.insert(
                Surface::Phone,
                on_phone(
                    runtime,
                    |place| own && matches!(place, NoticePlace::Mission { id: listed, .. } if listed == id),
                    |_| frame.find(id).is_some(),
                ),
            );
            cells.insert(Surface::Push, counted(rung(id)));
        }
        Item::Automation(id) => {
            let line = if scope.automation_asks.iter().any(|ask| ask == id) {
                place(ask_group)
            } else if scope.automation_looks.iter().any(|look| look == id) {
                place(look_group)
            } else {
                None
            };
            cells.insert(Surface::Sidebar, line);
            let rests = listed(
                &notices(runtime),
                NoticeKind::AutomationRest,
                AgentGroup::Seen,
                |place| matches!(place, NoticePlace::Automation { id: listed, run: Some(_), .. } if listed == id),
            );
            cells.insert(Surface::Tasks, line.or(rests.then_some(Place::SEEN)));
            let frame = PhoneAutomations::project(runtime.snapshot.automations.as_deref());
            cells.insert(
                Surface::Phone,
                on_phone(
                    runtime,
                    |place| matches!(place, NoticePlace::Automation { id: listed, .. } if listed == id),
                    |_| frame.find(id).is_some(),
                ),
            );
            cells.insert(Surface::Push, counted(rung(id)));
        }
        Item::PeerUpdate(device) => {
            let line = if scope
                .peer_updates
                .iter()
                .any(|one| one.device_id == *device)
            {
                place(peer_update_group)
            } else {
                None
            };
            cells.insert(Surface::Sidebar, line);
            cells.insert(Surface::Tasks, line);
            // No phone frame names it, and only this computer's Help asks again.
            cells.insert(Surface::Phone, None);
            cells.insert(Surface::Push, counted(rung(device)));
        }
        Item::Thread(number) => {
            let section = threads.expect("Hide Bot's threads");
            let line = if scope.desk_asks.contains(number) {
                place(desk_group)
            } else if scope.desk_reads.contains(number) {
                place(read_group)
            } else {
                None
            };
            cells.insert(Surface::Sidebar, line);
            let at = |place: &NoticePlace| matches!(place, NoticePlace::Bot { thread, .. } if thread == number);
            let list = notices(runtime);
            let rests = listed(
                &list,
                NoticeKind::BotThreadReadQuestion,
                AgentGroup::Seen,
                at,
            );
            let works = listed(&list, NoticeKind::BotThreadWorking, AgentGroup::Working, at);
            cells.insert(
                Surface::Tasks,
                line.or(rests.then_some(Place::SEEN))
                    .or(works.then_some(Place::WORKING)),
            );
            let row = section
                .rows
                .iter()
                .chain(&section.live_rows)
                .find(|row| row.number == *number)
                .unwrap_or_else(|| {
                    panic!(
                        "thread {number}'s row among {:?} / {:?}",
                        section
                            .rows
                            .iter()
                            .map(|row| row.number)
                            .collect::<Vec<_>>(),
                        section
                            .live_rows
                            .iter()
                            .map(|row| row.number)
                            .collect::<Vec<_>>()
                    )
                });
            cells.insert(Surface::RowMark, mark(row.mark, row.mark_read, row.unread));
            let phone_bots = bots(runtime);
            let ask = phone_bots.asks.iter().find(|ask| ask.thread == *number);
            // Each group's line draws its words from its own part of the
            // bots frame: a question its ask, a reply and work its row, a
            // read question its resting line.
            let framed = |group| match group {
                AgentGroup::NeedsYou => ask.is_some(),
                AgentGroup::Done | AgentGroup::Working => phone_bots.row(*number).is_some(),
                AgentGroup::Seen => phone_bots.resting.iter().any(|line| line.thread == *number),
            };
            cells.insert(
                Surface::Phone,
                on_phone(
                    runtime,
                    |place| matches!(place, NoticePlace::Bot { thread, .. } if thread == number),
                    framed,
                ),
            );
            cells.insert(Surface::Push, counted(ask.is_some_and(|ask| rung(&ask.id))));
        }
    }
    cells.insert(Surface::OtherMachine, on_other_machine(runtime, item));
    cells
}

/// Where `item` of `sender` stands on a machine that opens it, once that
/// machine was told: `sender`'s row or line under it, and its tile there,
/// which must agree.
fn on_other_machine(sender: &Runtime, item: &Item) -> Option<Place> {
    let opener = opener(told(sender));
    let work = &opener.snapshot.navigator.peer_work[0].told;
    let line = |kind: &str, id: &dyn Fn(&str) -> bool| {
        notices(&opener)
            .items
            .iter()
            .find(|item| {
                matches!(&item.place, NoticePlace::PeerLine { device, line, id: there }
                    if device == "other" && line == kind && id(there))
            })
            .map(|item| item.group)
    };
    let stands = match item {
        Item::Agent(pane) => {
            work.rows
                .iter()
                .find(|row| row.id == *pane)
                .map(|row| match row.group.as_str() {
                    "needs_you" => AgentGroup::NeedsYou,
                    "done" => AgentGroup::Done,
                    other => panic!("no told group {other}"),
                })
        }
        Item::Mission(id) => line("mission", &|there| there == *id),
        Item::Automation(id) => line("automation", &|there| {
            there == *id || there == format!("{id}:1")
        }),
        Item::Thread(number) => line("bot", &|there| {
            there == format!("desk:{number}") || there.starts_with(&format!("desk:{number}:"))
        }),
        Item::PeerUpdate(_) => {
            assert_eq!(*work, crate::peer_work::Told::default());
            None
        }
    };
    let tile = notices(&opener)
        .tiles
        .into_iter()
        .find(|tile| tile.device == "other")
        .expect("the told machine's tile");
    match stands {
        Some(AgentGroup::NeedsYou) => assert!(tile.needs_you > 0),
        Some(AgentGroup::Done) => assert!(tile.done > 0),
        Some(group) => panic!("told in {}", group.name()),
        // Its thread's line calls for a mission a thread conducts, and
        // nothing else is counted that is not told.
        None => {
            let threads = work.lines.iter().filter(|line| line.kind == "bot").count();
            assert_eq!((tile.needs_you, tile.done), (threads, 0), "{work:?}");
        }
    }
    stands.map(Place::Group)
}

// --- Agent sessions ---------------------------------------------------------

/// A runtime holding one agent row standing in `group`, drawn in a tab of
/// this Mac, its scopes refreshed (`phone_task_list.rs`, `every_state`).
fn agent(edit: impl FnOnce(&mut SidebarAgentSnapshot)) -> Runtime {
    let mut runtime = runtime();
    let local_id = local(&runtime);
    let mut rows = project_agents(
        serde_json::from_value(json!({"agents": [
            {"pane_id": "item", "agent": "claude", "agent_status": "idle", "state_change_seq": 1}
        ]}))
        .unwrap(),
    )
    .agents;
    rows[0].last_activity = "1".into();
    edit(&mut rows[0]);
    // The mark the core derives from the axes the row now stands on.
    rows[0].mark = RowMark::of(&rows[0]);
    runtime.snapshot.navigator.agents = rows;
    let mut project = workspace(
        "ide",
        "ide",
        "/ide",
        vec![checkout(
            "ide",
            "item",
            "/ide/item",
            Some(pane("item", "/ide/item")),
        )],
    );
    project.device_id.clone_from(&local_id);
    runtime.snapshot.navigator.workspaces = vec![project];
    assert!(runtime.refresh_agent_scopes());
    runtime
}

fn stand(row: &mut SidebarAgentSnapshot, group: &str, demand: &str, activity: &str) {
    row.group = group.into();
    row.demand = demand.into();
    row.set_activity(activity);
}

fn agent_turn() -> Cells {
    let runtime = agent(|row| {
        stand(row, "needs_you", "question", "stopped");
        row.state.request_since = Some(30);
    });
    observe(&runtime, &Item::Agent("item"))
}

const AWAY: &str = "remote:mini:pane:p1";

/// The same turn on a connected device, as `phone_task_list.rs` places one.
fn device_agent_turn() -> Cells {
    observe(&device_turn(), &Item::Agent(AWAY))
}

fn device_turn() -> Runtime {
    let away = AWAY;
    let mut runtime = runtime();
    let mut device = crate::workspace::local_device(&crate::node::test_node(), None, None);
    device.id = "mini".into();
    device.label = Some("mini".into());
    device.kind = "remote".into();
    runtime.snapshot.navigator.devices.push(device);
    let mut rows = project_agents(
        serde_json::from_value(json!({"agents": [
            {"pane_id": away, "agent": "claude", "agent_status": "idle", "state_change_seq": 1}
        ]}))
        .unwrap(),
    )
    .agents;
    rows[0].last_activity = "1".into();
    stand(&mut rows[0], "needs_you", "question", "stopped");
    rows[0].state.request_since = Some(30);
    rows[0].mark = RowMark::of(&rows[0]);
    let mut project = workspace(
        "docs",
        "docs",
        "/docs",
        vec![checkout("docs", "main", "/docs", Some(pane(away, "/docs")))],
    );
    project.device_id = "mini".into();
    runtime.snapshot.status.remote = vec![RemoteStatusSnapshot {
        target_id: "mini".into(),
        state: "connected".into(),
        unreachable_since_unix_ms: None,
        message: None,
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        session: Some(RemoteSessionSnapshot {
            workspaces: vec![project],
            agents: rows,
            active_tab_ids: Default::default(),
            focused_workspace_id: None,
            focused_checkout_id: None,
            focused_tab_id: None,
            focused_pane_id: None,
            pane_layouts: Vec::new(),
            pane_hook_tokens: Default::default(),
            issue_tokens: Default::default(),
            issue_links: Default::default(),
        }),
    }];
    assert!(runtime.refresh_agent_scopes());
    runtime
}

fn agent_done() -> Cells {
    let runtime = agent(|row| {
        stand(row, "done", "none", "stopped");
        row.completed = true;
    });
    observe(&runtime, &Item::Agent("item"))
}

fn agent_working() -> Cells {
    let runtime = agent(|row| stand(row, "working", "none", "working"));
    observe(&runtime, &Item::Agent("item"))
}

fn agent_resting() -> Cells {
    let runtime = agent(|row| {
        stand(row, "seen", "none", "stopped");
        row.revisit = Some(Revisit {
            starred: false,
            read_ask: false,
            since_unix_ms: 20,
        });
    });
    observe(&runtime, &Item::Agent("item"))
}

// --- Missions ---------------------------------------------------------------

/// A running mission whose node `fix` holds a raise only the operator
/// settles (`missions.rs`, `raise_on`), with `then` done to it after, as
/// `look` reads it.
fn mission(then: impl FnOnce(&mut Runtime), look: impl FnOnce(&Runtime) -> Cells) -> Cells {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    for step in [
        json!({"op": "create", "title": "Fix the bug"}),
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
        ]}}),
        json!({"op": "start"}),
    ] {
        super::missions::command(&mut runtime, "sender", step).unwrap();
    }
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let reason = crate::missions::AttentionReason::ConductorFailed;
    assert!(!crate::runtime::mission_health::raise(mission, "fix", reason, None, 1).is_empty());
    runtime.save_missions();
    then(&mut runtime);
    runtime.snapshot_delta_payload(0);
    look(&runtime)
}

fn the_mission(runtime: &Runtime) -> Cells {
    observe(runtime, &Item::Mission("mission-1"))
}

fn mission_ask() -> Cells {
    mission(|_| {}, the_mission)
}

fn finished_mission_ask() -> Cells {
    mission(
        |runtime| {
            let mission = runtime.missions.book.get_mut("mission-1").unwrap();
            mission.status = crate::missions::MissionStatus::Done;
            mission.closed_at_unix_ms = Some(2);
            runtime.save_missions();
        },
        the_mission,
    )
}

fn put_away_mission_ask() -> Cells {
    mission(
        |runtime| {
            // The operator puts away the row they see, as the core published it.
            runtime.snapshot_delta_payload(0);
            assert!(runtime.mission_put_away_event("mission-1"));
        },
        the_mission,
    )
}

/// The same mission, conducted by a session a Hide Bot thread started
/// (with-hide/hide#3802): its thread's line calls for it. The counts, the
/// tiles and the phone's tab are that line's, which `bot_thread_asks`
/// holds to its row, so the mission is read on the surfaces it is drawn on
/// itself.
fn thread_mission_ask() -> Cells {
    mission(
        |runtime| {
            runtime.open_test_desk();
            let thread = runtime.test_thread();
            runtime.test_thread_mission(thread, "mission-1");
            let current = runtime.missions.book.get_mut("mission-1").unwrap();
            current.conductor.actor =
                crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
            current.conductor.agent_id = None;
            runtime.save_missions();
        },
        |runtime| {
            let mut cells = the_mission(runtime);
            for surface in [
                Surface::AppBadge,
                Surface::DeviceTile,
                Surface::PhoneTab,
                Surface::BotTile,
                Surface::AutomationCount,
            ] {
                cells.remove(&surface);
            }
            cells
        },
    )
}

/// with-hide/hide#3802, operator decision 2026-12-09: a mission a thread's
/// session conducts calls once in 내 차례, as its thread's line, counted
/// once; the mission's own line stands only while Hide Bot calls no one;
/// the phone keeps the mission in its 미션 tab to answer; and once the
/// mission asks nothing the thread's line goes.
/// Review round 2, R1 (with-hide/hide#3802): a thread past the row caps
/// still calls for its mission once, on the desktop and on the phone, and
/// the mission's own line still stays away.
#[test]
fn a_thread_past_the_row_caps_still_calls_once_for_its_mission() {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    for step in [
        json!({"op": "create", "title": "Fix the bug"}),
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
        ]}}),
        json!({"op": "start"}),
    ] {
        super::missions::command(&mut runtime, "sender", step).unwrap();
    }
    runtime.open_test_desk();
    // A thread of its own: the seat's thread has work and never leaves.
    let thread = runtime.test_new_thread();
    runtime.test_thread_mission(thread, "mission-1");
    let current = runtime.missions.book.get_mut("mission-1").unwrap();
    current.conductor.actor = crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
    current.conductor.agent_id = None;
    runtime.save_missions();
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let reason = crate::missions::AttentionReason::ConductorFailed;
    assert!(!crate::runtime::mission_health::raise(mission, "fix", reason, None, 1).is_empty());
    // Closed, it still asks: a raise it holds keeps reaching the operator
    // after the close. An open one would keep the thread at work, which no
    // cap drops (mission-147).
    mission.status = crate::missions::MissionStatus::Done;
    runtime.save_missions();
    // Newer threads that ask too push it, with no work of its own, past the
    // newest rows and the live rows, beside the seat's thread.
    let others = crate::model::DESK_THREAD_ROWS + crate::model::DESK_LIVE_ROWS - 1;
    runtime.test_question_threads(others);
    runtime.snapshot_delta_payload(0);
    let section = runtime.snapshot.desk_threads.as_deref().unwrap();
    assert!(
        !section
            .rows
            .iter()
            .chain(&section.live_rows)
            .any(|row| row.number == thread),
        "the thread is past both row caps"
    );
    assert_eq!(section.live_more, 1);
    let lines: Vec<_> = section
        .asks
        .iter()
        .filter(|ask| ask.thread == thread)
        .collect();
    assert_eq!(lines.len(), 1, "the thread's one line stays");
    assert_eq!(lines[0].missions, ["mission-1"]);
    let scope = &runtime.snapshot.navigator.agent_scope;
    assert!(
        scope.mission_asks.is_empty(),
        "never the mission's own line as well"
    );
    assert_eq!(
        scope.needs_you_lines,
        section.asks.len(),
        "the mission adds no line of its own to the count"
    );
    let called = |kind: NoticeKind, place: &NoticePlace| {
        kind == NoticeKind::ThreadMissionAsk
            && matches!(place, NoticePlace::Mission { id, .. } if id == "mission-1")
    };
    let list = notices(&runtime);
    assert_eq!(
        list.items
            .iter()
            .filter(|item| called(item.kind, &item.place))
            .count(),
        1,
        "the desktop's list calls for it once"
    );
    assert_eq!(
        phone_notices(&runtime)
            .items
            .iter()
            .filter(|item| called(item.kind, &item.place))
            .count(),
        1,
        "the phone keeps it to answer"
    );
}

#[test]
fn a_threads_mission_calls_once_as_its_threads_line_and_the_phone_keeps_it_to_answer() {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    for step in [
        json!({"op": "create", "title": "Fix the bug"}),
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
        ]}}),
        json!({"op": "start"}),
    ] {
        super::missions::command(&mut runtime, "sender", step).unwrap();
    }
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "mission-1");
    let current = runtime.missions.book.get_mut("mission-1").unwrap();
    current.conductor.actor = crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
    current.conductor.agent_id = None;
    runtime.save_missions();
    runtime.snapshot_delta_payload(0);
    let asks = |runtime: &Runtime| {
        runtime
            .snapshot
            .desk_threads
            .as_deref()
            .map(|section| {
                section
                    .asks
                    .iter()
                    .map(|ask| (ask.thread, ask.ask.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    assert!(
        asks(&runtime).is_empty(),
        "a mission that asks nothing calls no one"
    );

    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let reason = crate::missions::AttentionReason::ConductorFailed;
    assert!(!crate::runtime::mission_health::raise(mission, "fix", reason, None, 1).is_empty());
    runtime.save_missions();
    runtime.snapshot_delta_payload(0);
    let scope = &runtime.snapshot.navigator.agent_scope;
    assert_eq!(
        asks(&runtime),
        [(
            thread,
            crate::model::DeskThreadAskKind::Mission {
                mission: "mission-1".into(),
                title: "Fix the bug".into(),
                line: None,
            }
        )],
        "the thread's line calls for its mission"
    );
    assert!(
        scope.mission_asks.is_empty(),
        "never the mission's own line as well"
    );
    assert_eq!(scope.needs_you_lines, 1, "counted once");
    let list = notices(&runtime);
    assert!(listed(
        &list,
        NoticeKind::ThreadMissionAsk,
        AgentGroup::NeedsYou,
        |place| { matches!(place, NoticePlace::Mission { id, .. } if id == "mission-1") }
    ));
    // The phone answers it in its 미션 tab: the mission is in its frame and
    // its list holds the item that stands it in that tab's 내 차례.
    let phone = projection(&runtime);
    assert!(
        PhoneMissions::project(&rest(&runtime), &local(&runtime), &phone)
            .find("mission-1")
            .is_some()
    );
    assert!(phone_notices(&runtime).items.iter().any(|item| {
        item.kind == NoticeKind::ThreadMissionAsk
            && matches!(&item.place, NoticePlace::Mission { id, .. } if id == "mission-1")
    }));

    // Hide Bot off calls no one: the mission's own line stands again.
    desk(&mut runtime, "desk_settings_set", json!({"enabled": false}));
    runtime.snapshot_delta_payload(0);
    assert_eq!(
        runtime.snapshot.navigator.agent_scope.mission_asks,
        ["mission-1"]
    );
    desk(&mut runtime, "desk_settings_set", json!({"enabled": true}));
    runtime.snapshot_delta_payload(0);
    assert!(
        runtime
            .snapshot
            .navigator
            .agent_scope
            .mission_asks
            .is_empty()
    );

    // Settled, the mission asks nothing and the thread's line goes.
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap()
        .attention = None;
    runtime.save_missions();
    runtime.snapshot_delta_payload(0);
    assert!(asks(&runtime).is_empty());
}

// --- Automations ------------------------------------------------------------

/// A runtime whose automations book holds `automations`, as the core keeps
/// it, read in UTC (`automations.rs`, the stored books).
fn automations(automations: Vec<Value>) -> Runtime {
    let state = tempfile::tempdir().unwrap();
    let mut runtime = live_runtime();
    runtime.home_path = Some(state.path().join("home"));
    let book = serde_json::from_value(json!({"schema_version": 1, "automations": automations}))
        .expect("a book the core keeps");
    let (store, _, _) = crate::runtime::automations::restore(state.path().join("automations.json"));
    runtime.install_automations_store(store, book, jiff::tz::TimeZone::UTC);
    runtime.snapshot_delta_payload(0);
    runtime
}

/// An automation of an agent in `/srv/notes`, with `extra` over it.
fn automation(id: &str, once: bool, extra: Value) -> Value {
    let schedule = if once {
        json!({"kind": "once", "date": "2026-01-01", "time": "09:00"})
    } else {
        json!({"kind": "daily", "time": "09:00"})
    };
    let mut automation = json!({
        "id": id, "name": format!("automation {id}"), "task": "Look",
        "schedule": schedule, "agent": {"kind": "claude"},
        "folder": {"path": "/srv/notes"}, "machine": crate::node::TEST_NODE,
        "created_at_unix_ms": 1,
    });
    for (key, value) in extra.as_object().unwrap() {
        automation[key] = value.clone();
    }
    automation
}

/// The same automation run by Hide Bot: a bot in place of an agent and a
/// folder.
fn bot_automation(id: &str, extra: Value) -> Value {
    let mut automation = automation(id, true, extra);
    let fields = automation.as_object_mut().unwrap();
    fields.remove("agent");
    fields.remove("folder");
    fields.insert("bot".into(), json!({"id": "hide"}));
    automation
}

/// One ended run, seen or not, with `extra` over it.
fn ended(seen: bool, extra: Value) -> Value {
    let mut run = json!({
        "kind": "run", "number": 1, "trigger": "scheduled", "started_at_unix_ms": 10,
        "ended_at_unix_ms": 10, "state": "succeeded", "attempt": 1, "seen": seen,
    });
    for (key, value) in extra.as_object().unwrap() {
        run[key] = value.clone();
    }
    json!([run])
}

fn paused(reason: &str) -> Value {
    json!({"paused": {"reason": reason, "at_unix_ms": 1}})
}

fn one_automation(automation: Value) -> Cells {
    let runtime = automations(vec![automation]);
    observe(&runtime, &Item::Automation("item"))
}

fn automation_paused() -> Cells {
    one_automation(automation("item", false, paused("login_expired")))
}

fn automation_paused_by_operator() -> Cells {
    one_automation(automation("item", false, paused("operator")))
}

fn automation_look() -> Cells {
    one_automation(automation(
        "item",
        true,
        json!({"records": ended(false, json!({})), "next_run_number": 1, "look_run": 1}),
    ))
}

fn automation_rest() -> Cells {
    one_automation(automation(
        "item",
        true,
        json!({"records": ended(true, json!({})), "next_run_number": 1}),
    ))
}

fn automation_unseen_run() -> Cells {
    one_automation(automation(
        "item",
        false,
        json!({"records": ended(false, json!({})), "next_run_number": 1}),
    ))
}

/// The automation the phone's frame has no room for: the last of more than
/// it keeps, each stopped for a person.
fn automation_past_phone_frame() -> Cells {
    let max = crate::agent_state::phone::MAX_AUTOMATIONS;
    let book = (0..=max)
        .map(|at| {
            let id = if at == max {
                "item".to_owned()
            } else {
                format!("a{at:03}")
            };
            // The last one stopped last, so it is among the newest a paired
            // machine is told of.
            let mut stopped = paused("login_expired");
            stopped["paused"]["at_unix_ms"] = json!(at + 1);
            automation(&id, false, stopped)
        })
        .collect();
    let runtime = automations(book);
    observe(&runtime, &Item::Automation("item"))
}

fn bot_automation_posted() -> Cells {
    one_automation(bot_automation(
        "item",
        json!({"records": ended(true, json!({"thread": {"number": 1, "bot": "hide"}})), "next_run_number": 1}),
    ))
}

fn bot_automation_no_post() -> Cells {
    one_automation(bot_automation(
        "item",
        json!({
            "records": ended(false, json!({"state": "failed", "reason": "desk_not_started"})),
            "next_run_number": 1, "look_run": 1,
        }),
    ))
}

fn bot_automation_paused() -> Cells {
    one_automation(bot_automation("item", paused("bot_deleted")))
}

// --- Hide Bot threads -------------------------------------------------------

/// Hide Bot running with a thread in its seat, `then` done to it.
fn thread(then: impl FnOnce(&mut Runtime, u64)) -> Cells {
    let mut runtime = runtime();
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    then(&mut runtime, thread);
    // The sections as Desk publishes them after each change it makes.
    runtime.compose_desk_sections();
    runtime.snapshot_delta_payload(0);
    observe(&runtime, &Item::Thread(thread))
}

fn ask(runtime: &mut Runtime) {
    let node = runtime.node.as_str().to_owned();
    runtime
        .desk_thread_ask_command(
            &node,
            &crate::runtime::desk::test_desk_caller(),
            "Merge the fix?",
            &["Merge".to_owned()],
            None,
        )
        .expect("the thread asks");
}

fn desk(runtime: &mut Runtime, event: &str, payload: Value) {
    let event = crate::runtime::desk::DeskEvent::decode(event, payload).expect("a Desk event");
    runtime.desk_event(event);
}

fn read(runtime: &mut Runtime, thread: u64) {
    desk(runtime, "desk_thread_seen", json!({"thread": thread}));
}

fn turn_off(runtime: &mut Runtime) {
    desk(runtime, "desk_settings_set", json!({"enabled": false}));
}

fn bot_thread_asks() -> Cells {
    thread(|runtime, _| ask(runtime))
}

fn bot_thread_screen_asks() -> Cells {
    thread(|runtime, _| {
        let node = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_screen_ask_command(
                &node,
                &crate::runtime::desk::test_desk_caller(),
                ("s-1-a", "1.1"),
                &crate::model::ScreenAsk::default(),
            )
            .expect("Hide asks for the screen");
    })
}

fn bot_thread_unread_reply() -> Cells {
    thread(|runtime, thread| runtime.test_thread_reply(thread, 1))
}

fn bot_thread_read_question() -> Cells {
    thread(|runtime, thread| {
        ask(runtime);
        read(runtime, thread);
    })
}

/// A turn under way in the thread's seat: Hide Bot writes its answer. A
/// post that only waits for a seat is no work on the tile.
fn bot_thread_working() -> Cells {
    thread(|runtime, _| runtime.test_turn_start())
}

fn bot_thread_asks_while_off() -> Cells {
    thread(|runtime, _| {
        ask(runtime);
        turn_off(runtime);
    })
}

fn bot_thread_read_while_off() -> Cells {
    thread(|runtime, thread| {
        ask(runtime);
        read(runtime, thread);
        turn_off(runtime);
    })
}

// --- A paired machine -------------------------------------------------------

/// `sender`'s own work as hided's follower lays it (`peer_work::OwnWork`).
fn own_work(sender: &Runtime) -> crate::peer_work::OwnWork {
    let agents = projection(sender);
    let missions = PhoneMissions::project(&rest(sender), &local(sender), &agents);
    crate::peer_work::OwnWork {
        here: local(sender),
        notices: Arc::new(notices(sender)),
        agents: Arc::new(agents),
        bots: Arc::new(bots(sender)),
        threads: sender.snapshot.desk_threads.clone(),
        jobs: sender.snapshot.desk_jobs.clone(),
        automations: sender.snapshot.automations.clone(),
        asks: Arc::new(OwnAsks::read(
            &rest(sender),
            sender.snapshot.automations.as_deref(),
        )),
        missions: Arc::new(missions),
    }
}

/// What `sender` tells the machines that may open it (`peer_work::told`).
fn told(sender: &Runtime) -> crate::peer_work::Told {
    let told = crate::peer_work::told(&own_work(sender));
    assert!(crate::peer_work::valid(&told), "{told:?}");
    told
}

/// The connection id a peer's key spells.
fn peer_key() -> String {
    "ab".repeat(32)
}

/// A machine that opens another, `other`, and was `told` its work as hided
/// hands it on (`peer_machines`, then `peer_work`). What it was told rings
/// nothing on it.
fn opener(told: crate::peer_work::Told) -> Runtime {
    let key = peer_key();
    let mut runtime = runtime();
    for (kind, payload) in [
        (
            "peer_machines",
            json!({"machines": [{
                "key": key, "device_id": "other", "name": "Other", "opens": "active",
                "opened_by": null, "connected": true, "path": "direct", "reason": null, "update": null,
            }]}),
        ),
        ("peer_work", json!({"key": key, "work": told})),
    ] {
        let event = serde_json::to_vec(&json!({
            "schema_version": SCHEMA_VERSION, "kind": kind, "payload": payload,
        }))
        .expect("event");
        runtime.dispatch_json(&event);
    }
    // What was told rings on the machine that told it and nothing here: the
    // receiving machine's one list every notice reads holds none of it.
    assert_eq!(
        turn_list(&runtime).len(),
        0,
        "a told row or line rings nothing on the machine that receives it"
    );
    runtime
}

/// What a machine that may open `sender` shows of `sender`'s item `id`:
/// `sender` rings for its own lines, which go to the computer in use.
fn peer(sender: &Runtime, id: &str) -> Cells {
    let runtime = opener(told(sender));
    let key = peer_key();
    let work = runtime
        .snapshot
        .navigator
        .peer_work
        .iter()
        .find(|work| work.key == key)
        .expect("the machine's work is listed");
    let row = work.told.rows.first();
    // An agent row stands in the machine's told rows, its own line in the
    // notice list under that machine.
    let list = notices(&runtime);
    let line = row.and_then(|row| group(&row.group)).or_else(|| {
        list.items
            .iter()
            .find(|item| {
                matches!(&item.place, NoticePlace::PeerLine { device, id: line, .. } if device == "other" && line == id)
            })
            .map(|item| Place::Group(item.group))
    });
    let mut cells = counts(&runtime);
    cells.insert(Surface::Sidebar, line);
    cells.insert(Surface::Tasks, line);
    cells.insert(
        Surface::RowMark,
        row.map(|row| {
            if row.mark == "turn" {
                Place::NEEDS_YOU
            } else {
                Place::DONE
            }
        }),
    );
    let tile = list
        .tiles
        .iter()
        .find(|tile| tile.device == "other")
        .expect("the paired machine's tile");
    cells.insert(
        Surface::DeviceTile,
        if tile.needs_you > 0 {
            Some(Place::NEEDS_YOU)
        } else if tile.done > 0 {
            Some(Place::DONE)
        } else {
            None
        },
    );
    cells.insert(
        Surface::Phone,
        projection(&runtime)
            .agents()
            .next()
            .and(Some(Place::NEEDS_YOU)),
    );
    let rung = turn_list(sender)
        .rows()
        .any(|row| row.notice.key.pane_id == id);
    cells.insert(Surface::Push, counted(rung));
    // Nothing told is told on to a third machine (D-50).
    assert_eq!(
        crate::peer_work::told(&own_work(&runtime)),
        crate::peer_work::Told::default()
    );
    cells.insert(Surface::OtherMachine, None);
    cells
}

fn peer_agent_turn() -> Cells {
    let sender = agent(|row| {
        stand(row, "needs_you", "question", "stopped");
        row.state.request_since = Some(30);
    });
    peer(&sender, "item")
}

/// with-hide/hide#3786: a paired machine whose app did not update on this
/// machine's ask is a line of this machine's own 내 차례, and nothing else of
/// an update of another machine is.
fn peer_update_failed() -> Cells {
    let mut runtime = runtime();
    let machines = |update: &str| {
        serde_json::to_vec(&json!({
            "schema_version": SCHEMA_VERSION, "kind": "peer_machines",
            "payload": {"machines": [{
                "key": "ab".repeat(32), "device_id": "other", "name": "Other", "opens": "active",
                "opened_by": null, "connected": true, "path": "direct", "reason": null,
                "update": update,
                "hide": {"version": "1.3.2", "older": true, "takes": "auto", "auto_match": false, "tells": true},
            }]},
        }))
        .expect("event")
    };
    // Asked, and updating: nothing in 내 차례.
    for update in ["there_asked", "updating"] {
        runtime.dispatch_json(&machines(update));
        runtime.snapshot_delta_payload(0);
        assert!(
            runtime
                .snapshot
                .navigator
                .agent_scope
                .peer_updates
                .is_empty(),
            "{update}"
        );
    }
    runtime.dispatch_json(&machines("update_download_failed"));
    runtime.snapshot_delta_payload(0);
    observe(&runtime, &Item::PeerUpdate("other"))
}

fn peer_own_line() -> Cells {
    mission(|_| {}, |sender| peer(sender, "mission-1"))
}

/// A runtime whose one thread holds a reply no window has read, and the
/// thread's number.
fn replied() -> (Runtime, u64) {
    let mut sender = runtime();
    sender.open_test_desk();
    let thread = sender.test_thread();
    sender.test_thread_reply(thread, 1);
    sender.test_thread_judged(thread, crate::labels::analysis::LabelEnd::Done);
    sender.compose_desk_sections();
    sender.snapshot_delta_payload(0);
    (sender, thread)
}

fn peer_done_line() -> Cells {
    let (sender, thread) = replied();
    peer(&sender, &format!("desk:{thread}"))
}

/// Where the core puts one item of `kind`: the one fixture per kind, which
/// a new kind does not compile without.
fn observed(kind: NoticeKind) -> Cells {
    use NoticeKind::*;
    match kind {
        AgentTurn => agent_turn(),
        AgentDone => agent_done(),
        DeviceAgentTurn => device_agent_turn(),
        AgentWorking => agent_working(),
        AgentResting => agent_resting(),
        MissionAsk => mission_ask(),
        FinishedMissionAsk => finished_mission_ask(),
        PutAwayMissionAsk => put_away_mission_ask(),
        ThreadMissionAsk => thread_mission_ask(),
        AutomationPaused => automation_paused(),
        AutomationPausedByOperator => automation_paused_by_operator(),
        AutomationLook => automation_look(),
        AutomationRest => automation_rest(),
        AutomationUnseenRun => automation_unseen_run(),
        AutomationPastPhoneFrame => automation_past_phone_frame(),
        BotAutomationPosted => bot_automation_posted(),
        BotAutomationNoPost => bot_automation_no_post(),
        BotAutomationPaused => bot_automation_paused(),
        BotThreadAsks => bot_thread_asks(),
        BotThreadScreenAsks => bot_thread_screen_asks(),
        BotThreadUnreadReply => bot_thread_unread_reply(),
        BotThreadReadQuestion => bot_thread_read_question(),
        BotThreadWorking => bot_thread_working(),
        BotThreadAsksWhileOff => bot_thread_asks_while_off(),
        BotThreadReadWhileOff => bot_thread_read_while_off(),
        PeerAgentTurn => peer_agent_turn(),
        PeerOwnLine => peer_own_line(),
        PeerDoneLine => peer_done_line(),
        PeerUpdateFailed => peer_update_failed(),
    }
}

fn wire(place: Option<Place>) -> &'static str {
    place.map_or("-", Place::wire)
}

#[test]
fn every_kind_stands_in_the_core_s_lists_where_the_notice_table_says() {
    let mut wrong = Vec::new();
    let mut checked = Vec::new();
    for &kind in NoticeKind::ALL {
        for (surface, shows) in observed(kind) {
            let gap = notice_table::known_gap(kind, surface);
            let expected = match gap {
                Some(gap) if gap.decider == Decider::Core => gap.today,
                _ => notice_table::on(kind, surface),
            };
            if shows != expected {
                wrong.push(format!(
                    "{} on {}: the core shows {}, {} says {}",
                    kind.wire(),
                    surface.wire(),
                    wire(shows),
                    if gap.is_some_and(|gap| gap.decider == Decider::Core) {
                        "its known gap"
                    } else {
                        "the table"
                    },
                    wire(expected),
                ));
            }
            checked.push((kind, surface));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    for gap in notice_table::KNOWN_GAPS {
        if gap.decider == Decider::Core {
            assert!(
                checked.contains(&(gap.kind, gap.surface)),
                "the core's gap {gap:?} is checked here"
            );
        }
    }
}

/// mission-135 desktop: a pane of a connected device stands in the one
/// notice list as a pane of this Mac does, in the same group with the same
/// alerts, and is counted on its own device's tile as the local one is on
/// this Mac's.
#[test]
fn a_device_pane_stands_in_the_notice_list_as_a_local_pane_does() {
    let here = agent(|row| {
        stand(row, "needs_you", "question", "stopped");
        row.state.request_since = Some(30);
    });
    let away = device_turn();
    let pane = |list: &Notices, id: &str| {
        list.items
            .iter()
            .find(|item| matches!(&item.place, NoticePlace::Pane { pane_id, .. } if pane_id == id))
            .map(|item| (item.group, item.alerts))
            .expect("the pane's item")
    };
    let (here_list, away_list) = (notices(&here), notices(&away));
    assert_eq!(pane(&here_list, "item"), pane(&away_list, AWAY));
    let tile = |list: &Notices, device: &str| {
        list.tiles
            .iter()
            .find(|tile| tile.device == device)
            .map(|tile| (tile.needs_you, tile.done))
            .expect("the device's tile")
    };
    assert_eq!(tile(&here_list, &local(&here)), (1, 0));
    assert_eq!(tile(&away_list, "mini"), (1, 0));
    assert_eq!(tile(&away_list, &local(&away)), (0, 0));
}

/// The list rides the snapshot: a publish lays it, each tile counting what
/// its device's scope counts, and a publish that moved nothing lays nothing
/// again (hide-core/AGENTS.md, Performance Guide).
#[test]
fn a_publish_lays_the_notice_list_once_and_the_tiles_count_what_the_scopes_count() {
    mission(
        |_| {},
        |runtime| {
            let list = &runtime.snapshot.navigator.notices;
            assert!(list.items.iter().any(|item| {
                item.kind == NoticeKind::MissionAsk
                    && item.group == AgentGroup::NeedsYou
                    && matches!(&item.place, NoticePlace::Mission { id, .. } if id == "mission-1")
            }));
            for device in &runtime.snapshot.navigator.devices {
                let tile = list
                    .tiles
                    .iter()
                    .find(|tile| tile.device == device.id)
                    .expect("one tile per device");
                let groups = device.agent_scope.groups;
                assert_eq!((tile.needs_you, tile.done), (groups.needs_you, groups.done));
            }
            let mut snapshot = runtime.snapshot.clone();
            let mut memo = crate::agent_state::notices::Memo::default();
            assert!(
                !memo.publish(&mut snapshot),
                "nothing moved since the publish"
            );
            Cells::new()
        },
    );
}

/// PRD device-connect-iroh D-50, D-55, mission-135: a paired machine's tile
/// counts what it told of its own work; this computer's tile counts its own
/// items and its work on each connected paired machine; a paired machine
/// that is not connected adds nothing to it.
#[test]
fn each_tile_counts_its_device_as_the_rail_says() {
    use crate::agent_state::tally::scope::{Raised, RowRef};
    let key = "ab".repeat(32);
    let mut runtime = runtime();
    let here = local(&runtime);
    let mut mini = crate::workspace::local_device(&crate::node::test_node(), None, None);
    mini.id = "mini".into();
    mini.kind = "remote".into();
    mini.peer_key = Some(key.clone());
    // This computer's work that runs on the paired machine.
    mini.agent_scope.raised = vec![Raised {
        group: AgentGroup::NeedsYou,
        shown: vec![RowRef {
            pane_id: "remote:mini:pane:1".into(),
            occurrence: 0,
        }],
        more: Vec::new(),
    }];
    runtime.snapshot.navigator.devices.push(mini);
    runtime.snapshot.navigator.peer_work = vec![crate::peer_work::PeerWork {
        device_id: "mini".into(),
        key,
        told: crate::peer_work::Told {
            needs_you: 4,
            done: 2,
            ..Default::default()
        },
    }];
    let tile = |runtime: &Runtime, device: &str| {
        notices(runtime)
            .tiles
            .into_iter()
            .find(|tile| tile.device == device)
            .map(|tile| (tile.needs_you, tile.done))
            .expect("one tile per device")
    };
    assert_eq!(tile(&runtime, "mini"), (4, 2));
    assert_eq!(
        tile(&runtime, &here),
        (0, 0),
        "not connected, it adds nothing"
    );
    runtime.snapshot.status.remote = vec![RemoteStatusSnapshot {
        target_id: "mini".into(),
        state: "connected".into(),
        unreachable_since_unix_ms: None,
        message: None,
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        session: None,
    }];
    assert_eq!(tile(&runtime, &here), (1, 0));
    assert_eq!(tile(&runtime, "mini"), (4, 2));
}

/// mission-135 peer: what a machine tells of its own lines in 내 차례 is
/// what rings there, a mission's ask, an automation stopped for a person and
/// a Hide Bot question, each by the id its notice names it by.
#[test]
fn a_machine_tells_its_asking_lines_by_the_id_their_notices_name() {
    use crate::agent_state::push::LineKind;
    let rung = |sender: &Runtime| -> Vec<(String, String)> {
        turn_list(sender)
            .rows()
            .filter(|row| {
                matches!(
                    row.notice.kind,
                    LineKind::Mission | LineKind::Automation | LineKind::Bot
                )
            })
            .map(|row| {
                (
                    row.notice.kind.as_str().to_owned(),
                    row.notice.key.pane_id.clone(),
                )
            })
            .collect()
    };
    let tells = |sender: &Runtime| -> Vec<(String, String)> {
        let told = told(sender);
        assert_eq!(told.lines_needs_you as usize, told.lines.len());
        told.lines
            .iter()
            .map(|line| (line.kind.clone(), line.id.clone()))
            .collect()
    };
    mission(
        |_| {},
        |sender| {
            assert_eq!(
                tells(sender),
                [("mission".to_owned(), "mission-1".to_owned())]
            );
            assert_eq!(tells(sender), rung(sender));
            // The line carries the mission as this machine's phones get it,
            // so the reader words what it asks as its own rows do.
            let line = told(sender).lines.remove(0);
            let missions =
                PhoneMissions::project(&rest(sender), &local(sender), &projection(sender));
            assert_eq!(
                line.mission,
                Some(serde_json::to_value(&missions.items[0]).unwrap())
            );
            assert!(
                line.mission.unwrap()["asks"]
                    .as_array()
                    .is_some_and(|asks| !asks.is_empty())
            );
            Cells::new()
        },
    );
    let sender = automations(vec![automation("item", false, paused("login_expired"))]);
    assert_eq!(
        tells(&sender),
        [("automation".to_owned(), "item".to_owned())]
    );
    assert_eq!(tells(&sender), rung(&sender));
    let mut sender = runtime();
    sender.open_test_desk();
    let _ = sender.test_thread();
    ask(&mut sender);
    sender.compose_desk_sections();
    sender.snapshot_delta_payload(0);
    let lines = tells(&sender);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].0, "bot");
    assert_eq!(lines, rung(&sender));
    // What it asks goes as its own row reads it too, beside its notice's
    // words, which name the bot and which an older build draws.
    let mut work = own_work(&sender);
    let bots = Arc::make_mut(&mut work.bots);
    bots.asks[0].title = "Fix the login".into();
    let words = serde_json::to_value(&bots.asks[0].ask).unwrap();
    let line = crate::peer_work::told(&work).lines.remove(0);
    assert_eq!(line.ask, Some(json!({"bot": "Hide", "ask": words})));
    assert!(
        line.detail
            .is_some_and(|words| words.starts_with("Hide · "))
    );
    // A question of a bot whose name is the title names it once.
    Arc::make_mut(&mut work.bots).asks[0].title = "Hide".into();
    let line = crate::peer_work::told(&work).lines.remove(0);
    assert_eq!(line.ask, Some(json!({"ask": words})));
}

/// mission-181: a thread's reply to read and a once automation's ended run
/// are told with the words their own rows draw, ring nowhere, and go once
/// read.
#[test]
fn a_machine_tells_what_it_has_to_read_in_its_own_rows_words() {
    use crate::model::{DeskThreadPreview, DeskThreadSource};
    let (mut sender, thread) = replied();
    assert_eq!(turn_list(&sender).len(), 0, "a reply to read rings nowhere");
    let mut say = |edit: &dyn Fn(&mut crate::model::DeskThreadRow)| {
        let section = Arc::make_mut(sender.snapshot.desk_threads.as_mut().unwrap());
        edit(
            section
                .rows
                .iter_mut()
                .find(|row| row.number == thread)
                .unwrap(),
        );
        let mut told = told(&sender);
        assert_eq!((told.lines_done, told.lines_needs_you), (1, 0));
        told.done_lines.remove(0)
    };
    let line = say(&|row| {
        row.title = "Fix the login".into();
        row.last_reply_at_unix_ms = Some(40);
        row.ended_at_unix_ms = None;
        row.preview = Some(DeskThreadPreview::Text {
            text: "**The login** is fixed.\nTests pass.".into(),
        });
        row.summary = Some("The login is fixed.".into());
    });
    assert_eq!(
        line,
        crate::peer_work::WorkLine {
            kind: "bot".into(),
            id: format!("desk:{thread}"),
            title: format!("#{thread} Fix the login"),
            changed_at_unix_ms: Some(40),
            place: Some("Hide".into()),
            mark: Some("done".into()),
            reply: Some(json!({
                "summary": "The login is fixed.",
                "preview": {"kind": "text", "text": ""},
            })),
            ..Default::default()
        }
    );
    // A reply that only handed a letter says to whom; one a stop cut wears
    // the cut mark; a bot's lasting conversation has no number.
    let line = say(&|row| {
        row.summary = None;
        row.preview = Some(DeskThreadPreview::Handed {
            name: "Review".into(),
            line: "Read the diff.".into(),
        });
        row.mark = RowMark::Unread;
        row.source = Some(DeskThreadSource::Conversation);
    });
    assert_eq!((line.title.as_str(), line.place), ("Fix the login", None));
    assert_eq!(
        line.reply,
        Some(json!({
            "summary": null,
            "preview": {"kind": "handed", "name": "Review", "line": "Read the diff."},
        }))
    );
    assert_eq!(line.mark.as_deref(), Some("unread"));
    read(&mut sender, thread);
    sender.compose_desk_sections();
    sender.snapshot_delta_payload(0);
    assert_eq!(told(&sender), crate::peer_work::Told::default());

    let sender = automations(vec![automation(
        "item",
        true,
        json!({
            "records": ended(false, json!({
                "ended_at_unix_ms": 30, "state": "failed", "reason": "desk_not_started",
                "answer": "\nTwo files are left.\n",
            })),
            "next_run_number": 1, "look_run": 1,
        }),
    )]);
    assert_eq!(turn_list(&sender).len(), 0, "an ended run rings nowhere");
    let told = told(&sender);
    assert_eq!((told.lines_done, told.lines_needs_you), (1, 0));
    let line = &told.done_lines[0];
    assert_eq!(
        (line.kind.as_str(), line.id.as_str()),
        ("automation", "item:1")
    );
    assert_eq!(line.title, "automation item");
    assert_eq!(line.detail.as_deref(), Some("Two files are left."));
    assert_eq!(line.changed_at_unix_ms, Some(30));
    // How it ended goes with it, as its phones are told.
    let run = line.run.as_ref().expect("the run");
    assert_eq!(
        (&run["state"], &run["reason"]),
        (&json!("failed"), &json!("desk_not_started"))
    );
}

/// docs/CODE_REVIEW.md, Reviewing a cap: past the lines a machine tells, the
/// newest replies are the ones told, the newest on top as its own lists stand
/// them, and the count says how many there are.
#[test]
fn a_machine_tells_the_newest_of_more_replies_than_it_may() {
    let (sender, thread) = replied();
    let mut work = own_work(&sender);
    let past = crate::peer_work::MAX_ROWS as u64 + 6;
    let section = Arc::make_mut(work.threads.as_mut().unwrap());
    let first = section
        .rows
        .iter()
        .find(|row| row.number == thread)
        .unwrap()
        .clone();
    section.rows = (1..=past)
        .map(|number| {
            let mut row = first.clone();
            row.number = number;
            row.last_reply_at_unix_ms = Some(number * 10);
            row
        })
        .collect();
    let list = Arc::make_mut(&mut work.notices);
    let unread = list
        .items
        .iter()
        .find(|item| item.kind == NoticeKind::BotThreadUnreadReply)
        .unwrap()
        .clone();
    // Oldest first, as the section keeps them.
    list.items = (1..=past)
        .map(|number| {
            let mut item = unread.clone();
            let NoticePlace::Bot { thread, .. } = &mut item.place else {
                panic!("a thread's place");
            };
            *thread = number;
            item
        })
        .collect();
    let told = crate::peer_work::told(&work);
    assert!(crate::peer_work::valid(&told));
    assert_eq!(u64::from(told.lines_done), past);
    let ids: Vec<_> = told.done_lines.iter().map(|line| line.id.clone()).collect();
    let newest: Vec<_> = (7..=past)
        .rev()
        .map(|number| format!("desk:{number}"))
        .collect();
    assert_eq!(ids, newest);
}

/// mission-135 peer: a paired machine's own lines stand in the one notice
/// list under that machine, as lines none of this core's missions,
/// automations or threads is, and its tile counts them by its count beside
/// its agent rows; this computer's tile never counts them. A list from a
/// build before the lines has none, and its tile counts its agent rows
/// alone, as before.
#[test]
fn a_paired_machines_own_lines_stand_under_it_and_its_tile_counts_them() {
    let key = "ab".repeat(32);
    let mut runtime = runtime();
    let here = local(&runtime);
    let mut mini = crate::workspace::local_device(&crate::node::test_node(), None, None);
    mini.id = "mini".into();
    mini.kind = "remote".into();
    mini.peer_key = Some(key.clone());
    runtime.snapshot.navigator.devices.push(mini);
    runtime.snapshot.status.remote = vec![RemoteStatusSnapshot {
        target_id: "mini".into(),
        state: "connected".into(),
        unreachable_since_unix_ms: None,
        message: None,
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        session: None,
    }];
    let line = |kind: &str, id: &str| crate::peer_work::WorkLine {
        kind: kind.into(),
        id: id.into(),
        title: format!("{kind} {id}"),
        changed_at_unix_ms: Some(5),
        ..Default::default()
    };
    let told = |lines: Vec<crate::peer_work::WorkLine>, more: u32| crate::peer_work::Told {
        needs_you: 1,
        done: 2,
        lines_needs_you: lines.len() as u32 + more,
        lines,
        // Two replies to read, one past the lines it lists.
        lines_done: 2,
        done_lines: vec![line("bot", "desk:9")],
        ..Default::default()
    };
    let tell = |runtime: &mut Runtime, told: crate::peer_work::Told| {
        runtime.snapshot.navigator.peer_work = vec![crate::peer_work::PeerWork {
            device_id: "mini".into(),
            key: key.clone(),
            told,
        }];
    };
    let tile = |list: &Notices, device: &str| {
        list.tiles
            .iter()
            .find(|tile| tile.device == device)
            .map(|tile| (tile.needs_you, tile.done))
            .expect("one tile per device")
    };
    tell(
        &mut runtime,
        told(vec![line("mission", "mission-1"), line("bot", "ask-3")], 3),
    );
    let list = notices(&runtime);
    let lines: Vec<_> = list
        .items
        .iter()
        .filter(|item| matches!(item.place, NoticePlace::PeerLine { .. }))
        .map(|item| {
            (
                item.place.clone(),
                item.group,
                item.alerts.count,
                item.alerts.push,
            )
        })
        .collect();
    let place = |line: &str, id: &str| NoticePlace::PeerLine {
        device: "mini".into(),
        line: line.into(),
        id: id.into(),
    };
    assert_eq!(
        lines,
        [
            (
                place("mission", "mission-1"),
                AgentGroup::NeedsYou,
                true,
                true
            ),
            (place("bot", "ask-3"), AgentGroup::NeedsYou, true, true),
            (place("bot", "desk:9"), AgentGroup::Done, true, false),
        ]
    );
    assert!(
        !list
            .items
            .iter()
            .any(|item| matches!(item.place, NoticePlace::Mission { .. })),
        "another machine's mission is no mission of this core's"
    );
    assert_eq!(
        tile(&list, "mini"),
        (1 + 2 + 3, 2 + 2),
        "its counts go past its lines"
    );
    assert_eq!(
        tile(&list, &here),
        (0, 0),
        "never this computer's work there"
    );

    // A build before the lines.
    let older: crate::peer_work::Told =
        serde_json::from_value(json!({"needs_you": 1, "done": 2})).expect("an older list reads");
    tell(&mut runtime, older);
    let list = notices(&runtime);
    assert!(
        !list
            .items
            .iter()
            .any(|item| matches!(item.place, NoticePlace::PeerLine { .. }))
    );
    assert_eq!(tile(&list, "mini"), (1, 2));
}

/// Ended runs in the order the book keeps them, oldest first: each its
/// number, its end, whether it is seen, and `extra` over it.
fn runs(list: &[(u64, u64, bool, Value)]) -> Value {
    let runs = list
        .iter()
        .map(|(number, at, seen, extra)| {
            let mut run = ended(*seen, extra.clone())[0].clone();
            run["number"] = json!(number);
            run["started_at_unix_ms"] = json!(at - 1);
            run["ended_at_unix_ms"] = json!(at);
            run
        })
        .collect();
    Value::Array(runs)
}

/// Operator decision 2026-11-26 and PRD bot-automation D-18, B14: the list
/// rests each automation's newest run the operator looked at after it came
/// to Needs You (a once automation's by its end, another's by what its
/// agent opened); a run told in a bot rests nothing, and the older runs
/// under it do not come back.
#[test]
fn the_list_rests_each_automations_newest_run_looked_at_after_it_came_to_needs_you() {
    // Its agent opened a file for the operator.
    let results = json!({"results": [{
        "display_id": "d1", "at_unix_ms": 1,
        "kept": {"kind": "file", "label": "notes.md", "address": "/srv/notes/notes.md"},
    }]});
    let posted = json!({"thread": {"number": 23, "bot": "hide"}});
    let failed = json!({"state": "failed", "reason": "desk_not_started"});
    let mut converted = bot_automation(
        "converted",
        json!({"records": runs(&[(1, 900, true, results.clone()), (2, 3_000, true, posted.clone())]), "next_run_number": 3}),
    );
    converted["schedule"] = json!({"kind": "daily", "time": "09:00"});
    let runtime = automations(vec![
        // The newest run opened nothing, so the one before it, which did, rests.
        automation(
            "brief",
            false,
            json!({"records": runs(&[(1, 500, true, results.clone()), (2, 3_000, true, results.clone()), (3, 5_000, true, json!({}))]), "next_run_number": 4}),
        ),
        automation(
            "migrate",
            true,
            json!({"records": runs(&[(1, 1_000, true, json!({}))]), "next_run_number": 2}),
        ),
        // Not looked at yet.
        automation(
            "triage",
            false,
            json!({"records": runs(&[(4, 4_000, false, results.clone())]), "next_run_number": 5}),
        ),
        // A run told in a bot, with an older one by hand that wrote no post.
        bot_automation(
            "posted",
            json!({"records": runs(&[(1, 1_000, true, failed.clone()), (2, 3_000, true, posted.clone())]), "next_run_number": 3}),
        ),
        automation(
            "moved",
            true,
            json!({"records": runs(&[(2, 3_000, true, posted)]), "next_run_number": 3}),
        ),
        converted,
        bot_automation(
            "unposted",
            json!({"records": runs(&[(1, 2_000, true, failed)]), "next_run_number": 2}),
        ),
    ]);
    let mut rests: Vec<(String, Option<u64>)> = notices(&runtime)
        .items
        .into_iter()
        .filter(|item| item.kind == NoticeKind::AutomationRest)
        .map(|item| {
            assert_eq!(item.group, AgentGroup::Seen);
            match item.place {
                NoticePlace::Automation { id, run, .. } => (id, run),
                other => panic!("a rest at {other:?}"),
            }
        })
        .collect();
    rests.sort();
    assert_eq!(
        rests,
        [
            ("brief".to_owned(), Some(2)),
            ("migrate".to_owned(), Some(1)),
            ("unposted".to_owned(), Some(1)),
        ]
    );
}

/// PRD Hide Bot 2 B2: a thread that only waits for a seat is not at work, so
/// its bot's tile breathes for none of it; one that thinks is.
#[test]
fn a_thread_waiting_for_its_seat_is_not_at_work_and_one_that_thinks_is() {
    let mut runtime = runtime();
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    let working = |runtime: &mut Runtime| {
        runtime.compose_desk_sections();
        runtime.snapshot_delta_payload(0);
        listed(
            &notices(runtime),
            NoticeKind::BotThreadWorking,
            AgentGroup::Working,
            |place| matches!(place, NoticePlace::Bot { thread: at, .. } if *at == thread),
        )
    };
    runtime.test_thread_waits(thread);
    assert!(!working(&mut runtime), "a wait for a seat is not work");
    runtime.test_turn_start();
    assert!(working(&mut runtime), "a turn under way is");
}

/// What the phone's 알림 tab counts is what it draws: its agents frame's
/// 내 차례, its own lines there and what its frames left out (mission-135
/// phone), and the desktop app's number too; a root put away while it asks
/// and a delegated child that asks are counted by neither.
#[test]
fn the_phones_count_is_what_it_draws_and_the_desktops_number() {
    let mut runtime = runtime();
    let local_id = local(&runtime);
    let mut rows = project_agents(
        serde_json::from_value(json!({"agents": [
            {"pane_id": "asks", "agent": "claude", "agent_status": "idle", "state_change_seq": 1},
            {"pane_id": "away", "agent": "claude", "agent_status": "idle", "state_change_seq": 1},
            {"pane_id": "child", "agent": "claude", "agent_status": "idle", "state_change_seq": 1},
        ]}))
        .unwrap(),
    )
    .agents;
    for row in &mut rows {
        row.last_activity = "1".into();
        stand(row, "needs_you", "question", "stopped");
        row.state.request_since = Some(30);
    }
    rows[1].resolved = Some(crate::agent_state::sessions::Resolution {
        at_unix_ms: 1,
        source: crate::agent_state::sessions::ResolveSource::Operator,
        session: None,
        activity: "stopped".into(),
    });
    rows[2].delegated = true;
    rows[2].lineage_parent_pane_id = Some("asks".into());
    for row in &mut rows {
        row.mark = RowMark::of(row);
    }
    runtime.snapshot.navigator.agents = rows;
    let mut project = workspace(
        "ide",
        "ide",
        "/ide",
        ["asks", "away", "child"]
            .into_iter()
            .map(|id| {
                checkout(
                    id,
                    id,
                    &format!("/ide/{id}"),
                    Some(pane(id, &format!("/ide/{id}"))),
                )
            })
            .collect(),
    );
    project.device_id.clone_from(&local_id);
    runtime.snapshot.navigator.workspaces = vec![project];
    assert!(runtime.refresh_agent_scopes());

    let phone = phone_notices(&runtime);
    let rows_drawn = projection(&runtime)
        .groups
        .iter()
        .find(|group| group.group == "needs_you")
        .map_or(0, |group| group.count);
    let own = phone
        .items
        .iter()
        .filter(|item| item.group == AgentGroup::NeedsYou)
        .count();
    assert_eq!(
        phone.needs_you,
        rows_drawn + own + phone.omitted,
        "the tab counts the rows it draws, its own lines and what its frames left out"
    );
    assert_eq!(
        phone.needs_you, runtime.snapshot.navigator.agent_scope.needs_you_lines,
        "the phone's number is the desktop app's"
    );
    assert_eq!(phone.needs_you, 1, "only the root that asks");
    assert_eq!(machines_turns(&runtime), phone.needs_you);
}

/// What the phone's device sheet counts in 내 차례 on every machine.
fn machines_turns(runtime: &Runtime) -> usize {
    projection(runtime)
        .devices
        .iter()
        .map(|device| device.needs_you)
        .sum()
}

/// mission-135 peer: the phone's device sheet counts each machine's 내 차례
/// from the one notice list, a mission's line as an agent's, so the
/// machines' numbers add up to the 알림 tab's.
#[test]
fn the_phones_machines_count_a_missions_line_as_the_tab_does() {
    mission(
        |_| {},
        |runtime| {
            let phone = phone_notices(runtime);
            assert_eq!(phone.needs_you, 1);
            assert_eq!(machines_turns(runtime), 1);
            Cells::new()
        },
    );
}
