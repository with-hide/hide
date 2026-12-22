//! An agent's open the operator has not looked at (PRD unseen-agent-views):
//! the row it puts in 읽을 것 once the agent stopped, never in Needs You
//! (operator decision 2026-12-03), what looking at it takes, and what a
//! delegated child's open does to its ancestors. Each test drives the
//! runtime's own opens, events and reads, and reads the rows it publishes.

use super::super::look::FocusScreen;
use super::*;
use crate::agent_state::RowMark;
use crate::view_layout::DisplayKind;
use crate::workspace_control::Action;
use serde_json::json;

pub(super) const CHECKOUT: &str = "/checkouts/fixture";
/// The fixture's one Agent tab, which holds both panes.
const TAB: &str = "tab";

pub(super) fn key() -> (String, String) {
    (crate::node::TEST_NODE.into(), CHECKOUT.into())
}

fn agent(pane: &str, session: &str) -> crate::model::SidebarAgentSnapshot {
    let mut agent = crate::sidebar::project_agents(
        crate::sidebar::owned_label_fixture(json!({"agents": [
            {"id": pane, "pane_id": pane, "agent_status": "working", "state_change_seq": 1}
        ]}))
        .unwrap(),
    )
    .agents
    .remove(0);
    agent.agent_kind = "codex".into();
    agent.lineage_session = Some(session.into());
    agent.session_id = Some(format!("native-{pane}"));
    agent.identity_label = format!("Agent {pane}");
    agent
}

/// The delivery fixture's two panes, `sender` and `recipient`, each running
/// a working Codex agent in its own terminal, in the one front checkout,
/// with the Files lane open, a window holding the keyboard and the operator
/// in neither pane. With `child`, `recipient` is `sender`'s delegated child.
pub(super) fn fixture(child: bool) -> (tempfile::TempDir, Arc<Mutex<Runtime>>) {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, _) = crate::runtime::delivery::tests::fixture(root.path());
    {
        let mut guard = runtime.lock().unwrap();
        for pane in guard.snapshot.navigator.workspaces[0].checkouts[0].tabs[0]
            .panes
            .iter_mut()
        {
            pane.terminal_id = Some(format!("term-{}", pane.id));
        }
        let sender = agent("sender", "sender-session");
        let mut recipient = agent("recipient", "recipient-session");
        if child {
            recipient.declared_parent_pane_id = Some("sender".into());
            recipient.declared_parent_session = Some("sender-session".into());
        }
        guard.snapshot.navigator.agents = vec![sender, recipient];
        guard.snapshot.navigator.focused_workspace_id = Some("workspace".into());
        guard.snapshot.navigator.focused_checkout_id = Some("checkout".into());
        guard.snapshot.navigator.workspaces[0].checkouts[0].active_tab_id = Some(TAB.into());
        let store = guard.workspace_views.as_mut().unwrap();
        let entry = store.views.entry(crate::node::TEST_NODE, CHECKOUT);
        entry.open = true;
        entry.tray_entry(TAB).shown = true;
        guard.set_window_focus(Some(FocusScreen::Workspace));
        guard.refresh_agent_lineage();
        guard.refresh_pane_read_state();
    }
    (root, runtime)
}

/// The operator's keyboard on `pane`, or on no pane, as the strip settles
/// it before the next frame.
pub(super) fn keyboard(runtime: &mut Runtime, pane: Option<&str>) {
    runtime.snapshot.terminal.pane_id = pane.map(str::to_owned);
    runtime.set_operator_focus(pane.map(str::to_owned));
    runtime.refresh_pane_read_state();
    runtime.sync_workspace_view();
}

/// `hide file open <path>` (or a page) from `caller`, as the daemon applies
/// it once the file is read: on the desk of the caller's tab when the
/// operator watches the caller, else on no desk (PRD lane-desk-pair-view
/// B1), a View that already shows the file taken where it is (D-20), and
/// marked by its caller.
pub(super) fn open(runtime: &mut Runtime, caller: &str, path: &str) -> String {
    let key = key();
    let place = runtime.control_place(&key, caller);
    let watched = place != crate::workspace_views::Place::Shelf;
    let view = match runtime.claim_existing_view(&key, &place, |display| {
        display.shows(path, DisplayKind::File, None)
    }) {
        // An open the operator does not watch leaves every front as it was.
        Some((id, _)) if !watched => id,
        Some((id, at)) => runtime
            .change_view_layout(&key, &at, |layout, stamp| {
                Ok((id.clone(), layout.focus(&id, stamp)?))
            })
            .unwrap(),
        None => runtime
            .change_view_layout(&key, &place, |layout, stamp| {
                let display = layout.new_display(path, DisplayKind::File, None, false);
                let id = display.id.clone();
                let area = layout.active_area().id.clone();
                layout.insert(&area, display, stamp)?;
                Ok((id, true))
            })
            .unwrap(),
    };
    let action = Action::OpenFile {
        path: path.into(),
        source: false,
    };
    runtime.stamp_control_opener(&key, caller, &action, &view);
    runtime.sync_workspace_view();
    view
}

fn row<'a>(runtime: &'a Runtime, pane: &str) -> &'a crate::model::SidebarAgentSnapshot {
    runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|agent| agent.pane_id == pane)
        .unwrap()
}

fn unseen(runtime: &Runtime, view: &str) -> bool {
    runtime
        .view_display(&key(), view)
        .is_some_and(|display| display.unseen.is_some())
}

/// `hide view show <view>` or a `hide browser` read from `caller`'s pane,
/// as the CLI reports it after the read (`Action::Read`).
fn read(runtime: &mut Runtime, caller: &str, view: &str) {
    let expected = runtime
        .workspace_control_query(
            crate::node::TEST_NODE,
            caller,
            crate::workspace_control::Query::Info,
        )
        .unwrap()
        .context;
    let answer = runtime
        .workspace_control_action(
            crate::node::TEST_NODE,
            caller,
            &expected,
            &format!("{}-read-{caller}-{view}", unix_milliseconds()),
            Action::Read {
                view_id: view.to_owned(),
            },
            Ok(None),
        )
        .unwrap();
    assert!(!answer.changed);
}

/// `pane`'s agent ended its turn with nothing asked, unread.
fn stop(runtime: &mut Runtime, pane: &str) {
    let agent = runtime
        .snapshot
        .navigator
        .agents
        .iter_mut()
        .find(|agent| agent.pane_id == pane)
        .unwrap();
    agent.set_activity("stopped");
    runtime.refresh_agent_lineage();
}

/// The recipient's prompt blocked on the operator, or answered.
fn blocked(runtime: &mut Runtime, blocked: bool) {
    let recipient = runtime
        .snapshot
        .navigator
        .agents
        .iter_mut()
        .find(|agent| agent.pane_id == "recipient")
        .unwrap();
    recipient.blocked = blocked;
    runtime.refresh_agent_lineage();
}

/// The operator's press on the View: from its pane's list or a tab, it
/// comes onto the desk in front and forward there.
fn look_at(runtime: &mut Runtime, view: &str) {
    assert!(runtime.dispatch_json(&explorer_event(
        "view_layout",
        json!({
            "workspace": {"device_id": crate::node::TEST_NODE, "path": CHECKOUT},
            "action": "focus", "display_id": view,
        }),
    )));
    runtime.sync_workspace_view();
}

#[test]
fn an_agents_open_waits_on_its_working_row_and_is_to_read_once_it_stops() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let view = open(&mut guard, "recipient", "src/login.ts");
    let recipient = row(&guard, "recipient");
    // B1, D-08: at once, as a chip on the row; while the agent still works
    // it stays in Working with its own mark (operator decision 2026-12-03).
    assert_eq!(recipient.activity, "working");
    assert_eq!(recipient.group, "working");
    assert_eq!(recipient.mark, RowMark::Going);
    let look = recipient.look.as_ref().unwrap();
    assert_eq!((look.count, look.view_id.as_str()), (1, view.as_str()));
    assert_eq!(look.label, "login.ts");
    assert_eq!(look.group, "working", "the row without it");
    // Stopped, it is something to read, never the operator's turn: in
    // 읽을 것, with the View's mark counted with the rows to read.
    stop(&mut guard, "recipient");
    let recipient = row(&guard, "recipient");
    assert_eq!(recipient.group, "done");
    assert_eq!(recipient.mark, RowMark::Look);
    assert!(!recipient.state.needs_you);
    let mut counts = crate::model::MarkCountsSnapshot::default();
    recipient.mark.count_into(&mut counts);
    assert_eq!((counts.turn, counts.unread), (0, 1));
    // B4, D-20: seeing it moves the row back without reading the pane; the
    // keyboard reaching the pane brings nothing onto the desk (PRD
    // lane-desk-pair-view B1), the operator's press does.
    keyboard(&mut guard, Some("recipient"));
    assert!(unseen(&guard, &view));
    look_at(&mut guard, &view);
    assert!(!unseen(&guard, &view));
    let recipient = row(&guard, "recipient");
    assert_eq!(recipient.group, "seen");
    assert_eq!(recipient.mark, RowMark::Quiet);
    assert!(recipient.look.is_none());
}

#[test]
fn an_open_the_operator_is_already_looking_at_is_never_unseen() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("recipient"));
    open(&mut guard, "recipient", "src/a.ts");
    let view = open(&mut guard, "recipient", "src/login.ts");
    // B5, B14: decided in the same event as the open, so no frame shows it.
    assert!(!unseen(&guard, &view));
    assert_eq!(row(&guard, "recipient").group, "working");
}

#[test]
fn a_view_stays_unseen_while_no_window_holds_the_keyboard_or_the_lane_shows_something_else() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("recipient"));
    // B6: the window lost the keyboard; the View is in front all the same.
    guard.set_window_focus(None);
    let view = open(&mut guard, "recipient", "src/login.ts");
    assert!(unseen(&guard, &view));
    // The operator is at its pane, so the row is read and the View waits as
    // its chip, calling no one (operator decision 2026-11-23).
    let recipient = row(&guard, "recipient");
    assert_eq!(recipient.group, "working");
    assert_eq!(recipient.look.as_ref().unwrap().view_id, view);
    // B7: the lane shows no documents.
    {
        let store = guard.workspace_views.as_mut().unwrap();
        for tray in &mut store.views.entry(crate::node::TEST_NODE, CHECKOUT).trays {
            tray.shown = false;
        }
    }
    guard.set_window_focus(Some(FocusScreen::Workspace));
    guard.sync_workspace_view();
    assert!(unseen(&guard, &view));
    // Back on the documents, with a window holding the keyboard, it is seen.
    {
        let store = guard.workspace_views.as_mut().unwrap();
        for tray in &mut store.views.entry(crate::node::TEST_NODE, CHECKOUT).trays {
            tray.shown = true;
        }
    }
    guard.sync_workspace_view();
    assert!(!unseen(&guard, &view));
}

/// A window showing another computer's screen draws no View of this
/// machine (`window_screen`): while no window of this machine shows its own
/// screen a View in front stays unseen, even with a window naming the
/// Workspace, as the shell does before it says it came back, and showing
/// this machine's screen again sees it.
#[test]
fn a_view_stays_unseen_while_the_window_shows_another_computer() {
    use super::super::look::WindowScreen;
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("recipient"));
    guard.set_window_screen(WindowScreen::Computer, Vec::new());
    let view = open(&mut guard, "recipient", "src/login.ts");
    assert!(unseen(&guard, &view), "opened while another computer shows");
    guard.set_window_focus(None);
    guard.set_window_focus(Some(FocusScreen::Workspace));
    guard.sync_workspace_view();
    assert!(unseen(&guard, &view), "a window naming the Workspace first");
    assert!(guard.set_window_screen(WindowScreen::Own, Vec::new()));
    assert!(
        !unseen(&guard, &view),
        "seen once this machine's screen shows"
    );
}

#[test]
fn a_view_in_an_area_that_is_not_active_stays_unseen() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    guard.set_window_focus(None);
    keyboard(&mut guard, Some("recipient"));
    let first = open(&mut guard, "recipient", "src/a.ts");
    let second = open(&mut guard, "recipient", "src/b.ts");
    // The first View moves to an area of its own; the second stays active.
    guard
        .change_front_layout(&key(), |layout, stamp| {
            let area = layout.active_area().id.clone();
            layout
                .split(&first, &area, crate::view_layout::Edge::Right, stamp)
                .map(|_| ((), true))
        })
        .unwrap();
    guard
        .change_front_layout(&key(), |layout, stamp| {
            let area = layout.area_of(&second).unwrap().id.clone();
            layout.focus_area(&area, stamp).map(|changed| ((), changed))
        })
        .unwrap();
    guard.set_window_focus(Some(FocusScreen::Workspace));
    keyboard(&mut guard, Some("recipient"));
    // B7: shown in an area that is not the active one is not looked at.
    assert!(unseen(&guard, &first));
    assert!(!unseen(&guard, &second));
}

#[test]
fn several_unseen_views_name_the_newest_and_count_down_as_each_is_seen() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let a = open(&mut guard, "recipient", "src/a.ts");
    let b = open(&mut guard, "recipient", "src/b.ts");
    let c = open(&mut guard, "recipient", "src/c.ts");
    let look = row(&guard, "recipient").look.clone().unwrap();
    // B9, D-14: the newest leads, and the rest are counted.
    assert_eq!((look.count, look.view_id.as_str()), (3, c.as_str()));
    // The keyboard reaches their pane while the window is away, so only
    // the View brought forward below is looked at.
    guard.set_window_focus(None);
    keyboard(&mut guard, Some("recipient"));
    look_at(&mut guard, &a);
    guard.set_window_focus(Some(FocusScreen::Workspace));
    let look = row(&guard, "recipient").look.clone().unwrap();
    assert_eq!((look.count, look.view_id.as_str()), (2, c.as_str()));
    look_at(&mut guard, &c);
    let look = row(&guard, "recipient").look.clone().unwrap();
    assert_eq!((look.count, look.view_id.as_str()), (1, b.as_str()));
    look_at(&mut guard, &b);
    assert!(row(&guard, "recipient").look.is_none());
}

#[test]
fn a_view_closed_before_it_is_seen_takes_its_look_with_it() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let view = open(&mut guard, "recipient", "src/login.ts");
    stop(&mut guard, "recipient");
    assert_eq!(row(&guard, "recipient").group, "done");
    // B13, B32: the record lives on the View and goes with it.
    let place = guard.view_place(&key(), &view).unwrap();
    guard
        .change_view_layout(&key(), &place, |layout, _| {
            layout.remove(&view);
            Ok(((), true))
        })
        .unwrap();
    guard.sync_workspace_view();
    assert!(row(&guard, "recipient").look.is_none());
    assert_eq!(row(&guard, "recipient").group, "seen");
}

#[test]
fn an_open_again_of_a_seen_view_is_to_look_at_again() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("recipient"));
    let view = open(&mut guard, "recipient", "src/login.ts");
    assert!(!unseen(&guard, &view));
    open(&mut guard, "recipient", "src/a.ts");
    keyboard(&mut guard, Some("sender"));
    // B14, D-11: the same path opened again by the agent, now behind.
    assert_eq!(open(&mut guard, "recipient", "src/login.ts"), view);
    assert!(unseen(&guard, &view));
    assert!(row(&guard, "recipient").look.is_some());
    stop(&mut guard, "recipient");
    assert_eq!(row(&guard, "recipient").mark, RowMark::Look);
}

#[test]
fn only_an_agents_open_makes_a_view_to_look_at() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, None);
    // B15: a checkout caller is nobody's, so the operator's.
    let checkout = crate::workspace_control::checkout_caller_id(&"a".repeat(32), CHECKOUT);
    let mine = open(&mut guard, &checkout, "src/mine.ts");
    assert!(!unseen(&guard, &mine));
    // A terminal link the operator clicked in the agent's pane names the
    // agent as opener, and is still the operator's open.
    guard.expect_view_opener(&key(), "src/link.ts", DisplayKind::File, Some("recipient"));
    let link = guard
        .change_front_layout(&key(), |layout, stamp| {
            let display = layout.new_display("src/link.ts", DisplayKind::File, None, false);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    assert!(guard.claim_view_opener(&key(), "src/link.ts", DisplayKind::File, None));
    assert!(!unseen(&guard, &link));
    // A page's own new target, opened by an agent's `hide browser` action.
    let target = Action::OpenBrowser {
        url: "https://example.test/popup".into(),
        area_id: Some("a1".into()),
        new_target: true,
    };
    guard.stamp_control_opener(&key(), "recipient", &target, &link);
    assert!(!unseen(&guard, &link));
    assert!(row(&guard, "recipient").look.is_none());
}

#[test]
fn the_last_agent_to_open_a_view_is_the_one_whose_row_has_it() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, None);
    let view = open(&mut guard, "recipient", "src/login.ts");
    assert!(row(&guard, "recipient").look.is_some());
    // B16, D-19.
    assert_eq!(open(&mut guard, "sender", "src/login.ts"), view);
    assert!(row(&guard, "recipient").look.is_none());
    assert_eq!(row(&guard, "sender").look.as_ref().unwrap().view_id, view);
}

#[test]
fn a_block_takes_the_mark_and_the_view_leaves_the_row_to_read_after_it() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    open(&mut guard, "recipient", "src/login.ts");
    stop(&mut guard, "recipient");
    // B11, D-18: a block outranks the View for the mark and the group.
    blocked(&mut guard, true);
    let recipient = row(&guard, "recipient");
    assert_eq!(recipient.group, "needs_you");
    assert_eq!(recipient.mark, RowMark::Turn);
    assert!(recipient.look.is_some());
    assert_eq!(recipient.look.as_ref().unwrap().group, "needs_you");
    // The core's one 내 차례 count, the app icon's, holds the block.
    guard.refresh_agent_scopes();
    assert_eq!(guard.snapshot.navigator.agent_scope.needs_you_lines, 1);
    // Answered, the View is left to read, not the operator's turn, and
    // the count lets it go (operator decision 2026-12-03).
    blocked(&mut guard, false);
    let recipient = row(&guard, "recipient");
    assert_eq!(recipient.group, "done");
    assert_eq!(recipient.mark, RowMark::Look);
    guard.refresh_agent_scopes();
    assert_eq!(guard.snapshot.navigator.agent_scope.needs_you_lines, 0);
}

#[test]
fn a_read_row_leaves_its_reading_with_its_view_kept_and_a_later_open_is_to_read_again() {
    // Operator decision 2026-11-23: a View holds the row to read only while
    // the row is unread; read, the row stands where its own axes put it,
    // the View still unseen as its chip. Neither is the operator's turn
    // (operator decision 2026-12-03).
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let view = open(&mut guard, "recipient", "src/login.ts");
    stop(&mut guard, "recipient");
    assert_eq!(row(&guard, "recipient").group, "done");
    // The operator goes to the pane and away again, without the View.
    keyboard(&mut guard, Some("recipient"));
    keyboard(&mut guard, Some("sender"));
    assert!(unseen(&guard, &view));
    let recipient = row(&guard, "recipient");
    assert_eq!(
        (recipient.group.as_str(), recipient.mark),
        ("seen", RowMark::Quiet)
    );
    assert_eq!(recipient.look.as_ref().unwrap().view_id, view);
    let mut counts = crate::model::MarkCountsSnapshot::default();
    recipient.mark.count_into(&mut counts);
    assert_eq!((counts.turn, counts.unread), (0, 0));
    // Another open is news again, the first View counted under its chip.
    let report = open(&mut guard, "recipient", "src/report.md");
    let recipient = row(&guard, "recipient");
    assert_eq!(
        (recipient.group.as_str(), recipient.mark),
        ("done", RowMark::Look)
    );
    let look = recipient.look.as_ref().unwrap();
    assert_eq!((look.view_id.as_str(), look.count), (report.as_str(), 2));
}

#[test]
fn a_view_to_look_at_rings_no_needs_you_notice_and_a_block_keeps_its_own() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let rows = |runtime: &Runtime| json!({"navigator": {"agents": serde_json::to_value(&runtime.snapshot.navigator.agents).unwrap()}});
    let mut transitions = crate::agent_state::push::Rings::default();
    let mut judge = |runtime: &Runtime| {
        transitions.observe(&crate::agent_state::phone::project(
            &rows(runtime),
            crate::node::TEST_NODE,
        ))
    };
    judge(&guard);
    // Operator decision 2026-12-03: a View to look at is to read, so its
    // open, and its agent's stop, ring nothing.
    open(&mut guard, "recipient", "src/login.ts");
    stop(&mut guard, "recipient");
    assert_eq!(judge(&guard), (Vec::new(), Default::default()));
    // A block on the same row calls the operator with its own notice.
    blocked(&mut guard, true);
    let (notices, _) = judge(&guard);
    assert_eq!(notices.len(), 1);
    assert_ne!(notices[0].status_code.as_deref(), Some("look"));
    // Answered, the notice is taken back and the View rings nothing.
    blocked(&mut guard, false);
    let (notices, cleared) = judge(&guard);
    assert!(notices.is_empty());
    assert_eq!(cleared.len(), 1);
}

#[test]
fn a_childs_unseen_view_turns_its_ancestors_unread_until_one_reads_it_or_the_operator_looks() {
    let (_root, runtime) = fixture(true);
    let mut guard = runtime.lock().unwrap();
    // The operator read the parent before the child opened anything.
    keyboard(&mut guard, Some("sender"));
    keyboard(&mut guard, None);
    assert!(!row(&guard, "sender").unread);
    // (1) The child opens: it stays where it was and its parent is to read.
    let view = open(&mut guard, "recipient", "src/report.md");
    let child = row(&guard, "recipient");
    assert!(child.delegated);
    assert_eq!(child.group, "working", "B20, D-10");
    assert!(child.look.is_none());
    assert!(row(&guard, "sender").unread);
    assert_ne!(row(&guard, "sender").group, "needs_you");
    // The child's own read and a caller that is no ancestor change nothing
    // (B23).
    read(&mut guard, "recipient", &view);
    guard.note_ancestor_read(&key(), &view, "stranger");
    assert!(row(&guard, "sender").unread);
    // (3) Its parent reads it: the signal goes, the View stays unseen (B22).
    read(&mut guard, "sender", &view);
    assert!(!row(&guard, "sender").unread);
    assert!(unseen(&guard, &view));
    // (5) The parent opens it again from its own pane: it is the parent's
    // to show now (B24).
    open(&mut guard, "sender", "src/report.md");
    let parent = row(&guard, "sender");
    assert_eq!(
        parent.group, "working",
        "its work in progress keeps it there"
    );
    assert_eq!(parent.look.as_ref().unwrap().view_id, view);
    // (2) The operator looks at it: seen, and nothing is left on either.
    keyboard(&mut guard, Some("sender"));
    look_at(&mut guard, &view);
    assert!(!unseen(&guard, &view));
    assert!(row(&guard, "sender").look.is_none());
}

/// PRD hide-external-control D-55 (operator decision, session based): a View
/// the tool itself opens with `hide file open`, from its connection and with
/// no Hide session behind it, is the operator's own open as on any caller
/// that is no agent: a tab for every strip, no mark and no stamp.
#[test]
fn a_tools_direct_open_is_the_operators_own_open() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    let connection = crate::access::LOCAL.to_owned();
    keyboard(&mut guard, Some("sender"));
    let caller = crate::workspace_control::access_caller_id(&connection, None);
    let view = open(&mut guard, &caller, "src/hello.html");
    let display = guard.view_display(&key(), &view).unwrap();
    assert!(display.operator && display.openers.is_empty() && display.opener.is_none());
    assert!(
        display.unseen.is_none(),
        "no mark: nobody opened it for them"
    );
    assert!(
        guard
            .snapshot
            .navigator
            .agents
            .iter()
            .all(|agent| agent.look.is_none())
    );
}

#[test]
fn reading_the_parent_takes_in_the_childs_view_signal_and_a_close_drops_it() {
    let (_root, runtime) = fixture(true);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, None);
    let view = open(&mut guard, "recipient", "src/report.md");
    assert!(row(&guard, "sender").unread);
    // (4) The operator reads the parent pane: the signal is consumed by the
    // descendant rule, and the View is still unseen in the child's list (B25).
    keyboard(&mut guard, Some("sender"));
    keyboard(&mut guard, None);
    assert!(!row(&guard, "sender").unread);
    assert!(unseen(&guard, &view));
    // (6) Closed, it is gone everywhere.
    let place = guard.view_place(&key(), &view).unwrap();
    guard
        .change_view_layout(&key(), &place, |layout, _| {
            layout.remove(&view);
            Ok(((), true))
        })
        .unwrap();
    guard.sync_workspace_view();
    assert!(row(&guard, "recipient").unseen_views.is_empty());
    assert!(!row(&guard, "sender").unread);
}

#[test]
fn a_report_names_the_views_its_sender_opened_and_whether_they_were_seen() {
    let (_root, runtime) = fixture(true);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, None);
    let view = open(&mut guard, "recipient", "src/report.md");
    let mut body = "Done.".to_owned();
    guard.list_opened_views("recipient", &mut body);
    assert!(
        body.starts_with("Done.\n\nViews this agent opened"),
        "{body}"
    );
    assert!(
        body.contains(&format!(
            "- {view} src/report.md (not seen by the operator)"
        )),
        "{body}"
    );
    // An agent that opened nothing adds nothing.
    let mut quiet = "Done.".to_owned();
    guard.list_opened_views("sender", &mut quiet);
    assert_eq!(quiet, "Done.");
}

#[test]
fn a_row_pressed_in_a_list_brings_its_newest_unseen_view_forward_and_sees_it() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let view = open(&mut guard, "recipient", "src/login.ts");
    {
        let store = guard.workspace_views.as_mut().unwrap();
        for tray in &mut store.views.entry(crate::node::TEST_NODE, CHECKOUT).trays {
            tray.shown = false;
        }
    }
    // B3: the View comes forward on its pane, and is seen once in front.
    keyboard(&mut guard, Some("recipient"));
    guard.reveal_unseen_view("recipient");
    guard.sync_workspace_view();
    assert!(!unseen(&guard, &view));
    assert!(row(&guard, "recipient").look.is_none());
}

#[test]
fn a_restart_keeps_an_unseen_view_unseen_and_a_seen_one_seen() {
    let (root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let unread = open(&mut guard, "recipient", "src/a.ts");
    let read = open(&mut guard, "recipient", "src/b.ts");
    guard.set_window_focus(None);
    keyboard(&mut guard, Some("recipient"));
    look_at(&mut guard, &read);
    guard.set_window_focus(Some(FocusScreen::Workspace));
    assert!(unseen(&guard, &unread) && !unseen(&guard, &read));
    keyboard(&mut guard, Some("sender"));

    // B17: the views file the saver writes, read again as a restart does.
    let path = root.path().join("views.json");
    let views = guard.workspace_views.as_ref().unwrap().views.clone();
    crate::workspace_views::save(&path, &views).unwrap();
    let panel = (
        guard.snapshot.ui_state.right_panel_visible,
        guard.snapshot.ui_state.right_panel_section,
    );
    guard.workspace_views = Some(WorkspaceViewStore::open(path, panel).0);
    guard.sync_workspace_view();

    assert!(unseen(&guard, &unread) && !unseen(&guard, &read));
    // The operator read the row with `unread` open, so it keeps its chip
    // where its own axes put it (operator decision 2026-11-23).
    let recipient = row(&guard, "recipient");
    assert_eq!(
        (recipient.group.as_str(), recipient.mark),
        ("working", RowMark::Going)
    );
    assert_eq!(recipient.look.as_ref().unwrap().view_id, unread);
}

/// `hide browser open <url>` from `caller`, through the action the daemon
/// commits.
fn open_page(runtime: &mut Runtime, caller: &str, url: &str) -> String {
    let expected = runtime
        .workspace_control_query(
            crate::node::TEST_NODE,
            caller,
            crate::workspace_control::Query::Info,
        )
        .unwrap()
        .context;
    runtime
        .workspace_control_action(
            crate::node::TEST_NODE,
            caller,
            &expected,
            &format!("{}-page-{caller}-{url}", unix_milliseconds()),
            Action::OpenBrowser {
                url: url.to_owned(),
                area_id: None,
                new_target: false,
            },
            Ok(None),
        )
        .unwrap()
        .view_id
}

/// Claude Code's one supervisor runs every background session under the pane
/// that started it first, so the daemon proves a command of any of them as
/// that pane's (`sender`, whose session finished). What such a command opens
/// is to look at on the row of the agent whose conversation the session is,
/// and on nobody's when Hide knows of none, never on the proved pane's. The
/// agent still reads the View as the one it opened.
#[test]
fn what_a_background_session_opens_is_its_own_agents_to_look_at() {
    use super::agent_background::{WENT_ON_IN, moved, read_overlay};
    use crate::workspace_control::{Query, background_caller_id};
    let recipient = Some("recipient");
    for (case, moved_pane, session, opener) in [
        ("another pane's", recipient, WENT_ON_IN, recipient),
        (
            "the proved pane's",
            Some("sender"),
            WENT_ON_IN,
            Some("sender"),
        ),
        ("no pane's", recipient, "started-elsewhere", None),
        ("a move not read yet", None, WENT_ON_IN, None),
    ] {
        let (_root, runtime) = fixture(false);
        let mut guard = runtime.lock().unwrap();
        if let Some(pane) = moved_pane {
            let labels = read_overlay(pane, &format!("native-{pane}"), &moved(false));
            guard.lay_agents_in_background(crate::node::TEST_NODE, Some(&labels));
            assert_eq!(
                guard
                    .phone_pane_conversation(pane)
                    .and_then(|read| read.continued_in)
                    .as_deref(),
                Some(WENT_ON_IN),
                "{case}: the phone reads it where it went on"
            );
        }
        let caller = background_caller_id(session, "sender");
        let view = open_page(&mut guard, &caller, "http://127.0.0.1:4173/");
        guard.sync_workspace_view();
        for pane in ["sender", "recipient"] {
            let to_look_at = row(&guard, pane).look.as_ref().map(|look| &look.view_id);
            assert_eq!(
                to_look_at,
                (opener == Some(pane)).then_some(&view),
                "{case}: {pane}"
            );
        }
        let listed = guard
            .workspace_control_query(crate::node::TEST_NODE, &caller, Query::ViewList)
            .unwrap()
            .views
            .unwrap()
            .into_iter()
            .find(|listed| listed.view_id == view)
            .unwrap();
        assert_eq!(listed.operator, opener.is_none(), "{case}");
        assert_eq!(
            listed
                .openers
                .iter()
                .map(|by| (by.pane_id.as_deref(), by.here))
                .collect::<Vec<_>>(),
            opener
                .map(|pane| (Some(pane), true))
                .into_iter()
                .collect::<Vec<_>>(),
            "{case}"
        );
    }
}

/// Which session a command says it ran in is its own word, so naming
/// another agent's session lists that agent's outside page as its own and
/// drives nothing: a page is driven from the pane it is proved to be of, or
/// by the background session that opened it under the same proof.
#[test]
fn naming_a_session_never_drives_the_outside_page_its_agent_opened() {
    use super::agent_background::{WENT_ON_IN, moved, read_overlay};
    use crate::workspace_control::{Query, background_caller_id};
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    let labels = read_overlay("recipient", "native-recipient", &moved(false));
    guard.lay_agents_in_background(crate::node::TEST_NODE, Some(&labels));
    let background = background_caller_id(WENT_ON_IN, "sender");
    for (opened_by, driven_by) in [
        ("recipient", vec!["recipient"]),
        (background.as_str(), vec!["recipient", background.as_str()]),
    ] {
        let grant = if opened_by == "recipient" { "a" } else { "b" }.repeat(32);
        let view = open_outside(&mut guard, opened_by, &grant, "out.html", &grant[..1]);
        for caller in ["sender", "recipient", background.as_str()] {
            let openers = guard
                .workspace_control_query(crate::node::TEST_NODE, caller, Query::ViewList)
                .unwrap()
                .views
                .unwrap()
                .into_iter()
                .find(|listed| listed.view_id == view)
                .unwrap()
                .openers;
            assert_eq!(openers.len(), 1);
            assert_eq!(openers[0].pane_id.as_deref(), Some("recipient"));
            assert_eq!(
                openers[0].here,
                caller != "sender",
                "{opened_by} to {caller}"
            );
            assert_eq!(
                openers[0].drives,
                driven_by.contains(&caller),
                "opened by {opened_by}, driven by {caller}"
            );
        }
    }
}

#[test]
fn an_open_again_from_behind_is_unseen_even_when_it_passed_through_the_front() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let page = open_page(&mut guard, "recipient", "https://example.test/a");
    let other = open_page(&mut guard, "recipient", "https://example.test/b");
    // The operator brings both onto the desk and sees them, the second in
    // front.
    look_at(&mut guard, &page);
    look_at(&mut guard, &other);
    assert!(!unseen(&guard, &page) && !unseen(&guard, &other));
    // B14: the agent behind opens the first page again; the operator's front
    // is put back, so the page is news, though it was in front mid-action.
    assert_eq!(
        open_page(&mut guard, "recipient", "https://example.test/a"),
        page
    );
    guard.sync_workspace_view();
    assert!(unseen(&guard, &page));
    assert_eq!(
        row(&guard, "recipient").look.as_ref().unwrap().view_id,
        page
    );
    // B5: an open from the pane the operator is in is seen in the same event.
    keyboard(&mut guard, Some("recipient"));
    let shown = open_page(&mut guard, "recipient", "https://example.test/c");
    assert!(!unseen(&guard, &shown));
}

#[test]
fn reads_keep_no_receipt_so_any_number_of_them_leaves_room_for_an_open() {
    let (_root, runtime) = fixture(true);
    let mut guard = runtime.lock().unwrap();
    // The operator read the parent before the child opened anything.
    keyboard(&mut guard, Some("sender"));
    keyboard(&mut guard, None);
    let view = open_page(&mut guard, "recipient", "https://example.test/report");
    assert!(row(&guard, "sender").unread);
    // More reads than the kept results hold, each still taken in (D-22).
    for _ in 0..200 {
        read(&mut guard, "sender", &view);
    }
    assert!(!row(&guard, "sender").unread);
    open_page(&mut guard, "recipient", "https://example.test/next");
}

/// An agent's `hide file open` or `hide browser open` of a file outside
/// every checkout reaches the core as the window's grant alone
/// (`open_external`, made by hided), and is tracked as any agent's open: it
/// waits in Needs You under its file name, `hide view list` names who opened
/// it and nothing of the file, a second open brings the same tab forward,
/// and looking at it ends the wait.
/// `hide browser open <outside file>` from `caller`, as hided hands it on
/// once the window granted the file: an outside file named by `grant`.
fn open_outside(
    runtime: &mut Runtime,
    caller: &str,
    grant: &str,
    name: &str,
    request: &str,
) -> String {
    open_outside_as(
        runtime,
        caller,
        grant,
        name,
        crate::view_layout::ExternalKind::Html,
        request,
    )
}

/// `open_outside` for a file the window granted in `kind`'s viewer.
fn open_outside_as(
    runtime: &mut Runtime,
    caller: &str,
    grant: &str,
    name: &str,
    kind: crate::view_layout::ExternalKind,
    request: &str,
) -> String {
    let action = Action::OpenExternal {
        grant: grant.into(),
        name: name.into(),
        kind,
    };
    let expected = runtime
        .workspace_control_query(
            crate::node::TEST_NODE,
            caller,
            crate::workspace_control::Query::Info,
        )
        .unwrap()
        .context;
    let request = format!("{}-{request}", unix_milliseconds());
    let prepared = runtime
        .workspace_control_prepare_action(
            crate::node::TEST_NODE,
            caller,
            &expected,
            &request,
            &action,
        )
        .unwrap();
    assert!(matches!(
        prepared,
        crate::workspace_control::ActionPreparation::Ready
    ));
    let answer = runtime
        .workspace_control_action(
            crate::node::TEST_NODE,
            caller,
            &expected,
            &request,
            action,
            Ok(None),
        )
        .unwrap();
    runtime.sync_workspace_view();
    answer.view_id
}

/// The rows of `pane`'s `N views` as the front Workspace publishes them.
fn pane_views(runtime: &Runtime, pane: &str) -> Vec<crate::model::OpenedViewSnapshot> {
    runtime
        .snapshot
        .workspace_view
        .as_ref()
        .and_then(|view| view.feedback.as_ref())
        .map(|feedback| {
            feedback
                .opened
                .iter()
                .filter(|row| row.pane_id == pane)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The same file in two areas is one row of the opener's `N views`; while
/// the tab the operator has not looked at is the second, the row wears its
/// 볼 것 mark and names that tab, so pressing the row brings it forward.
#[test]
fn a_row_for_a_file_in_two_tabs_names_the_tab_still_to_look_at() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("recipient"));
    let first = open(&mut guard, "recipient", "src/a.ts");
    let other = open(&mut guard, "recipient", "src/b.ts");
    let second_area = guard
        .change_front_layout(&key(), |layout, stamp| {
            let area = layout.active_area().id.clone();
            layout
                .split(&other, &area, crate::view_layout::Edge::Right, stamp)
                .map(|area| (area, true))
        })
        .unwrap();
    look_at(&mut guard, &first);
    keyboard(&mut guard, Some("recipient"));
    assert!(!unseen(&guard, &first));
    keyboard(&mut guard, Some("sender"));
    // The agent, no longer watched, opens the file again in the second area;
    // its open leaves the operator's front where it was (B1).
    let again = guard
        .change_front_layout(&key(), |layout, stamp| {
            let display = layout.new_display("src/a.ts", DisplayKind::File, None, false);
            let id = display.id.clone();
            layout.insert(&second_area, display, stamp)?;
            layout.focus(&first, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let action = Action::OpenFile {
        path: "src/a.ts".into(),
        source: false,
    };
    guard.stamp_control_opener(&key(), "recipient", &action, &again);
    guard.sync_workspace_view();
    assert!(unseen(&guard, &again));
    let rows = pane_views(&guard, "recipient");
    let row = rows.iter().find(|row| row.path == "src/a.ts").unwrap();
    assert_eq!(rows.iter().filter(|row| row.path == "src/a.ts").count(), 1);
    assert_eq!((row.view_id.as_str(), row.unseen), (again.as_str(), true));
}

/// Outside files carry no path, so only their grant tells them apart: each
/// is a row of its own in the opener's `N views`, and the one not looked at
/// keeps its 볼 것 mark there (UI_BEHAVIOR, View openers and comments).
#[test]
fn each_outside_file_an_agent_opens_is_its_own_row_and_keeps_its_unseen_mark() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let first = open_outside(
        &mut guard,
        "recipient",
        &"a1".repeat(16),
        "first.html",
        "first",
    );
    look_at(&mut guard, &first);
    keyboard(&mut guard, Some("recipient"));
    assert!(!unseen(&guard, &first));
    keyboard(&mut guard, Some("sender"));
    let second = open_outside(
        &mut guard,
        "recipient",
        &"b2".repeat(16),
        "second.html",
        "second",
    );
    assert_ne!(first, second);
    assert!(unseen(&guard, &second));
    let rows = pane_views(&guard, "recipient");
    let listed: Vec<(&str, bool)> = rows
        .iter()
        .map(|row| (row.label.as_str(), row.unseen))
        .collect();
    assert_eq!(listed, [("second.html", true), ("first.html", false)]);
}

/// Another machine's screen loads an outside HTML file an agent here opened
/// from a route this machine's daemon reads through the window that granted
/// it (BROWSER_DISPLAYS, Pages on a paired machine's screen): the core names
/// that page by the grant and the file's name alone, under the stand-in
/// root, and names it for no other load.
#[test]
fn an_outside_page_is_routed_by_its_grant_and_its_name_alone() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    let grant = "c3".repeat(16);
    let page = open_outside(&mut guard, "recipient", &grant, "room names.html", "page");
    let (node, checkout) = key();
    let load = guard
        .view_displays(&(node.clone(), checkout.clone()))
        .find(|display| display.id == page)
        .expect("the outside page's tab")
        .load;
    assert_eq!(
        guard.browser_route_source(&node, &checkout, &page, load),
        Some(crate::workspace_control::BrowserRouteSource {
            device_id: node.clone(),
            checkout_path: "/".into(),
            url: "file:///room%20names.html".into(),
            load,
            grant: Some(grant),
            outside_kind: Some(crate::view_layout::ExternalKind::Html),
        })
    );
    assert_eq!(
        guard.browser_route_source(&node, &checkout, &page, load + 1),
        None
    );
}

/// A link to a file outside every checkout that the operator pressed in
/// `pane`'s terminal, as the shell sends it once the window granted it.
fn click_outside(
    runtime: &mut Runtime,
    pane: &str,
    grant: &str,
    name: &str,
    kind: crate::view_layout::ExternalKind,
) -> String {
    let (device_id, path) = key();
    let event = json!({
        "schema_version": 2,
        "kind": "external_open",
        "payload": {
            "grant": grant, "name": name, "kind": kind,
            "workspace": {"device_id": device_id, "path": path},
            "opener_pane": pane,
        },
    });
    runtime.dispatch_json(event.to_string().as_bytes());
    assert_eq!(runtime.snapshot.status.last_error, None);
    runtime.sync_workspace_view();
    runtime
        .view_displays(&key())
        .find(|display| {
            display
                .external
                .as_ref()
                .is_some_and(|file| file.grant == grant)
        })
        .expect("the clicked file's tab")
        .id
        .clone()
}

/// What another machine's screen of this one is told of `view`'s file at
/// its current load: its grant and viewer, or nothing.
fn outside_source(
    runtime: &Runtime,
    view: &str,
) -> Option<(String, crate::view_layout::ExternalKind)> {
    let (node, checkout) = key();
    let load = runtime
        .view_displays(&(node.clone(), checkout.clone()))
        .find(|display| display.id == view)?
        .load;
    let source = runtime.browser_route_source(&node, &checkout, view, load)?;
    Some((source.grant?, source.outside_kind?))
}

/// Another machine's screen shows an image, a PDF or a text file outside
/// every checkout that an agent here opened itself, and no outside file
/// the operator only pressed in a terminal, an HTML page's included, nor
/// one a pane with no agent opened (BROWSER_DISPLAYS, Its outside files):
/// the core names the grant of an agent's open alone, a later click keeps
/// it named, and a closed tab names nothing.
#[test]
fn only_an_outside_file_an_agent_opened_is_named_to_another_machines_screen() {
    use crate::view_layout::ExternalKind;
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    for (byte, name, kind) in [
        ("a1", "shot.png", ExternalKind::Image),
        ("a2", "paper.pdf", ExternalKind::Pdf),
        ("a3", "notes.txt", ExternalKind::Text),
    ] {
        let grant = byte.repeat(16);
        let view = open_outside_as(&mut guard, "recipient", &grant, name, kind, name);
        assert_eq!(outside_source(&guard, &view), Some((grant, kind)), "{name}");
    }
    let video = open_outside_as(
        &mut guard,
        "recipient",
        &"a4".repeat(16),
        "clip.mp4",
        ExternalKind::Video,
        "clip",
    );
    assert_eq!(outside_source(&guard, &video), None, "a video is not read");

    // A link the operator pressed in the agent's own terminal is that
    // agent's View, and still not its open.
    for (byte, name, kind) in [
        ("b1", "clicked.png", ExternalKind::Image),
        ("b2", "clicked.html", ExternalKind::Html),
    ] {
        let view = click_outside(&mut guard, "recipient", &byte.repeat(16), name, kind);
        assert_eq!(outside_source(&guard, &view), None, "{name}");
    }

    // The agent's open of a file the operator clicked first names it, and a
    // click after the agent's open keeps it named.
    let grant = "b1".repeat(16);
    let view = open_outside_as(
        &mut guard,
        "recipient",
        &grant,
        "clicked.png",
        ExternalKind::Image,
        "after",
    );
    assert_eq!(
        outside_source(&guard, &view),
        Some((grant.clone(), ExternalKind::Image))
    );
    let again = click_outside(
        &mut guard,
        "recipient",
        &grant,
        "clicked.png",
        ExternalKind::Image,
    );
    assert_eq!(again, view);
    assert_eq!(
        outside_source(&guard, &view),
        Some((grant, ExternalKind::Image))
    );

    // A pane with no agent whose sessions the core reads opens as the
    // operator does.
    guard
        .snapshot
        .navigator
        .agents
        .retain(|agent| agent.pane_id != "sender");
    let shell = open_outside_as(
        &mut guard,
        "sender",
        &"c1".repeat(16),
        "shell.txt",
        ExternalKind::Text,
        "shell",
    );
    assert_eq!(outside_source(&guard, &shell), None);

    // What hided may keep a place for is told by every open View, with
    // whether an agent opened it, which none the operator or a plain shell
    // opened is (`outside_grants`).
    let kept: std::collections::HashSet<String> = ["a1", "a2", "a3", "a4", "b1"]
        .map(|byte| byte.repeat(16))
        .into();
    let grants = guard.outside_grants();
    let agents: std::collections::HashSet<String> = grants
        .iter()
        .filter(|(_, agent)| **agent)
        .map(|(grant, _)| grant.clone())
        .collect();
    assert_eq!(agents, kept);
    assert!(grants.len() > kept.len(), "{grants:?}");

    // A closed tab names nothing.
    let notes = guard
        .view_displays(&key())
        .find(|display| {
            display
                .external
                .as_ref()
                .is_some_and(|file| file.name == "notes.txt")
        })
        .unwrap()
        .id
        .clone();
    let (node, checkout) = key();
    let load = guard.view_display(&key(), &notes).unwrap().load;
    guard.dispatch_json(
        json!({"schema_version": 2, "kind": "view_layout", "payload": {
            "action": "close", "display_id": notes,
            "workspace": {"device_id": node, "path": checkout},
        }})
        .to_string()
        .as_bytes(),
    );
    assert!(
        guard.view_display(&key(), &notes).is_none(),
        "{:?}",
        guard.snapshot.status.last_error
    );
    assert_eq!(
        guard.browser_route_source(&node, &checkout, &notes, load),
        None
    );
    assert!(!guard.outside_grants().contains_key(&"a3".repeat(16)));
}

/// A pane's `N views` lists its Views newest open first, whether or not the
/// operator has looked at them, and an agent's open again of an older View
/// brings it back to the top (UI_BEHAVIOR, View openers and comments).
#[test]
fn a_panes_views_list_the_newest_open_first_and_an_open_again_leads_it() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let first = open(&mut guard, "recipient", "src/a.ts");
    open(&mut guard, "recipient", "src/b.ts");
    let newest = open(&mut guard, "recipient", "src/c.ts");
    // The operator looks at the oldest and the newest, leaving the one
    // between to look at.
    keyboard(&mut guard, Some("recipient"));
    look_at(&mut guard, &first);
    look_at(&mut guard, &newest);
    keyboard(&mut guard, Some("sender"));
    let listed = |runtime: &Runtime| -> Vec<(String, bool)> {
        pane_views(runtime, "recipient")
            .into_iter()
            .map(|row| (row.path, row.unseen))
            .collect()
    };
    assert_eq!(
        listed(&guard),
        [
            ("src/c.ts".to_owned(), false),
            ("src/b.ts".to_owned(), true),
            ("src/a.ts".to_owned(), false),
        ]
    );
    // An open again of the oldest, on the desk behind the newest, marks it
    // To look at again and leads the list.
    assert_eq!(open(&mut guard, "recipient", "src/a.ts"), first);
    assert_eq!(
        listed(&guard),
        [
            ("src/a.ts".to_owned(), true),
            ("src/c.ts".to_owned(), false),
            ("src/b.ts".to_owned(), true),
        ]
    );
}

#[test]
fn an_agents_open_of_an_outside_file_is_tracked_as_its_open_by_grant_alone() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let grant = "a1".repeat(16);
    let open = |runtime: &mut Runtime, request: &str| {
        open_outside(runtime, "recipient", &grant, "report.html", request)
    };
    let view = open(&mut guard, "first");
    let display = guard.view_display(&key(), &view).unwrap().clone();
    assert_eq!(display.kind, DisplayKind::External);
    assert!(display.path.is_empty() && display.url.is_none());
    assert!(guard.snapshot.external_grants.contains(&grant));
    let recipient = row(&guard, "recipient");
    assert_eq!(recipient.group, "working");
    assert_eq!(recipient.look.as_ref().unwrap().label, "report.html");
    let listed = guard
        .workspace_control_query(
            crate::node::TEST_NODE,
            "sender",
            crate::workspace_control::Query::ViewList,
        )
        .unwrap()
        .views
        .unwrap()
        .into_iter()
        .find(|row| row.view_id == view)
        .unwrap();
    assert_eq!((listed.kind, listed.target.as_str()), ("external", ""));
    // hided reads the grant the window loads the page by; `hide view list`
    // never prints it.
    assert_eq!(listed.grant.as_deref(), Some(grant.as_str()));
    assert!(!serde_json::to_string(&listed).unwrap().contains(&grant));
    assert!(listed.unseen && !listed.operator);
    assert_eq!(listed.openers.len(), 1);
    assert_eq!(
        listed.openers[0].session.as_deref(),
        Some("native-recipient")
    );
    // B10: the same file again is the same tab, brought forward.
    assert_eq!(open(&mut guard, "again"), view);
    let externals = guard
        .view_displays(&key())
        .filter(|display| display.kind == DisplayKind::External)
        .count();
    assert_eq!(externals, 1);
    look_at(&mut guard, &view);
    keyboard(&mut guard, Some("recipient"));
    assert!(!unseen(&guard, &view));
}

/// `open_external` exists only as hided makes it: no pane's request decodes
/// one, so a caller cannot name a grant it was never given.
#[test]
fn no_pane_request_decodes_an_outside_file_open() {
    let wire = json!({
        "action": "open_external",
        "grant": "a1".repeat(16),
        "name": "report.html",
        "kind": "html",
    });
    assert!(serde_json::from_value::<Action>(wire).is_err());
}

#[test]
fn an_output_looked_at_in_desks_lane_is_seen_and_its_row_loses_the_view() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    guard.start_test_desk();
    keyboard(&mut guard, Some("sender"));
    let view = open(&mut guard, "recipient", "notes.md");
    assert!(row(&guard, "recipient").look.is_some());
    // PRD session-docs-and-assistant B31: Desk's 보기 column shows the
    // output with the file viewers, outside the checkout's View areas.
    guard.dispatch_json(&explorer_event(
        "desk_output_seen",
        json!({"device_id": crate::node::TEST_NODE, "checkout": CHECKOUT, "id": view}),
    ));
    assert!(!unseen(&guard, &view));
    let recipient = row(&guard, "recipient");
    assert_eq!(recipient.group, "working");
    assert!(recipient.look.is_none());
}

/// PRD mobile-companion-ui D-15: the phone marks a View it showed seen with
/// the event Desk's lane sends, and Desk being off or not installed (the
/// fixture runs none) does not refuse it.
#[test]
fn a_view_seen_on_the_phone_is_seen_with_desk_off_and_the_row_loses_the_view() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    assert!(!guard.desk_installed(), "the fixture runs no Desk");
    keyboard(&mut guard, Some("sender"));
    let view = open(&mut guard, "recipient", "notes.md");
    assert!(row(&guard, "recipient").look.is_some());
    guard.dispatch_json(&explorer_event(
        "desk_output_seen",
        json!({"device_id": crate::node::TEST_NODE, "checkout": CHECKOUT, "id": view}),
    ));
    assert!(!unseen(&guard, &view));
    assert_eq!(row(&guard, "recipient").group, "working");
    // B25: opened again, it is to look at again.
    keyboard(&mut guard, Some("sender"));
    open(&mut guard, "recipient", "notes.md");
    assert!(unseen(&guard, &view));
}

/// PRD mobile-companion-ui B12, B24, B27: the phone's list is what the
/// agent opened and has open, seen or not; another agent's, and a closed
/// View, are not in it.
#[test]
fn the_phones_list_is_the_views_the_agent_opened_that_are_open() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let notes = open(&mut guard, "recipient", "docs/notes.md");
    let login = open(&mut guard, "recipient", "src/login.ts");
    let other = open(&mut guard, "sender", "src/sender.ts");
    let listed = guard.phone_looks("recipient").unwrap().unwrap();
    let ids: Vec<&str> = listed.views.iter().map(|v| v.display_id.as_str()).collect();
    assert_eq!(listed.omitted, 0);
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&notes.as_str()) && ids.contains(&login.as_str()));
    assert!(
        !ids.contains(&other.as_str()),
        "another agent's View is not listed"
    );
    assert!(listed.views.iter().all(|view| view.unseen));
    let notes_row = listed.views.iter().find(|v| v.display_id == notes).unwrap();
    assert_eq!(
        (
            notes_row.device_id.as_str(),
            notes_row.checkout_path.as_str()
        ),
        (crate::node::TEST_NODE, CHECKOUT)
    );
    assert_eq!(notes_row.label, "notes.md");
    // The phone's treatment of a file comes from the one table of outputs.
    assert_eq!(notes_row.output, Some("document"));
    let login_row = listed.views.iter().find(|v| v.display_id == login).unwrap();
    assert_eq!(login_row.output, None);
    // The same set the desktop's `N views` lists for that pane.
    let desktop: Vec<(String, bool)> = pane_views(&guard, "recipient")
        .into_iter()
        .map(|row| (row.view_id, row.unseen))
        .collect();
    let phone: Vec<(String, bool)> = listed
        .views
        .iter()
        .map(|v| (v.display_id.clone(), v.unseen))
        .collect();
    for pair in &desktop {
        assert!(phone.contains(pair), "{pair:?} in {phone:?}");
    }
    // Seen it stays listed, now as seen.
    guard.dispatch_json(&explorer_event(
        "desk_output_seen",
        json!({"device_id": crate::node::TEST_NODE, "checkout": CHECKOUT, "id": notes}),
    ));
    let listed = guard.phone_looks("recipient").unwrap().unwrap();
    let seen: Vec<(&str, bool)> = listed
        .views
        .iter()
        .map(|v| (v.display_id.as_str(), v.unseen))
        .collect();
    assert!(seen.contains(&(notes.as_str(), false)));
    assert!(seen.contains(&(login.as_str(), true)));
    // Closed on the desktop, it leaves the list (B12, B27).
    let place = guard.view_place(&key(), &login).unwrap();
    guard
        .change_view_layout(&key(), &place, |layout, _| {
            layout.remove(&login);
            Ok(((), true))
        })
        .unwrap();
    guard.sync_workspace_view();
    let listed = guard.phone_looks("recipient").unwrap().unwrap();
    assert!(listed.views.iter().all(|view| view.display_id != login));
    assert_eq!(listed.views.len(), 1);
}

/// The Views the phone may read of `pane`, by id; `None` when it may read
/// none, which is not a pane with no View open.
fn phone_lists(runtime: &Runtime, pane: &str) -> Option<Vec<String>> {
    let looks = runtime.phone_looks(pane).unwrap()?;
    Some(
        looks
            .views
            .into_iter()
            .map(|view| view.display_id)
            .collect(),
    )
}

/// What a registration recorded of the agent `open` opens as in `pane`.
fn registration(id: &str, pane: &str, session: &str) -> crate::coordination::AgentRecord {
    crate::coordination::AgentRecord {
        id: id.into(),
        name: None,
        machine: crate::node::TEST_NODE.into(),
        host_scope: "scope".into(),
        native_machine: "fixture-machine".into(),
        session: format!("native-{pane}"),
        instance: pane.into(),
        terminal_id: Some(format!("term-{pane}")),
        pane: pane.into(),
        parent: None,
        origin: None,
        project: None,
        actor: crate::delivery::Actor {
            pane_id: pane.into(),
            name: pane.into(),
            kind: "codex".into(),
            device_id: crate::node::TEST_NODE.into(),
            session: Some(session.into()),
        },
        ended: true,
        ended_explicitly: false,
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    }
}

fn register(runtime: &mut Runtime, records: &[crate::coordination::AgentRecord]) {
    runtime.delivery_ledger = Ok(Arc::new(crate::delivery::ledger::Ledger {
        agents: records.to_vec(),
        ..Default::default()
    }));
}

/// The pane closed on the engine, as an automation's cleanup and an ended
/// agent's close leave it: no row and no pane, and no editor close, which
/// would have taken its Views.
fn close_pane(runtime: &mut Runtime, pane: &str) {
    let navigator = &mut runtime.snapshot.navigator;
    navigator.agents.retain(|agent| agent.pane_id != pane);
    for tab in &mut navigator.workspaces[0].checkouts[0].tabs {
        tab.panes.retain(|shown| shown.id != pane);
    }
}

/// mission-123 phone-looks: the phone reads a View by what the pane opened,
/// not by the agent list. An agent that left the list while its pane lives
/// keeps its Views listed, and so does one whose pane closed under a View
/// still open, by the terminal or the session its registration recorded.
#[test]
fn a_view_still_open_is_listed_after_its_agent_left_and_after_its_pane_closed() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    let page = open(&mut guard, "recipient", "docs/metrics.html");
    let listed = Some(vec![page.clone()]);
    register(
        &mut guard,
        &[registration("agent-1", "recipient", "recipient-session")],
    );
    guard
        .snapshot
        .navigator
        .agents
        .retain(|agent| agent.pane_id != "recipient");
    assert_eq!(phone_lists(&guard, "recipient"), listed, "its pane lives");
    close_pane(&mut guard, "recipient");
    assert_eq!(phone_lists(&guard, "recipient"), listed, "its pane closed");
    // Another conversation registered last in the same terminal, or the
    // same conversation in another terminal.
    let mut other = registration("agent-1", "recipient", "another-session");
    register(&mut guard, &[other.clone()]);
    assert_eq!(phone_lists(&guard, "recipient"), listed, "by its terminal");
    other.terminal_id = Some("term-moved".into());
    other.actor.session = Some("recipient-session".into());
    register(&mut guard, &[other]);
    assert_eq!(phone_lists(&guard, "recipient"), listed, "by its session");
    // Closed on the desktop, the pane is known and lists nothing.
    let place = guard.view_place(&key(), &page).unwrap();
    guard
        .change_view_layout(&key(), &place, |layout, _| {
            layout.remove(&page);
            Ok(((), true))
        })
        .unwrap();
    guard.sync_workspace_view();
    assert_eq!(phone_lists(&guard, "recipient"), Some(Vec::new()));
}

/// The fixture's panes running the terminals the own engine runs in them
/// (`engine::own::terminal_of_pane`), as every pane does now.
fn own_terminals(runtime: &mut Runtime) {
    for pane in &mut runtime.snapshot.navigator.workspaces[0].checkouts[0].tabs[0].panes {
        pane.terminal_id = Some(crate::engine::own::terminal_of_pane(&pane.id));
    }
}

/// An agent that never registered, put to sleep or with its pane closed by
/// the engine (its shell ended), keeps the Views it opened readable: the
/// terminal the own engine ran in the pane names them. A pane nothing opened
/// a View from lists none.
#[test]
fn an_unregistered_agents_view_is_listed_by_the_terminal_its_pane_ran() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    own_terminals(&mut guard);
    keyboard(&mut guard, Some("sender"));
    let page = open(&mut guard, "recipient", "docs/metrics.html");
    let listed = Some(vec![page]);
    register(&mut guard, &[]);
    // Asleep: its row is the sleep's, its pane gone.
    let asleep: crate::agent_sleep::SleepRecord = serde_json::from_value(json!({
        "phase": "sleeping", "kind": "codex", "session_id": "native-recipient",
        "identity_label": "Agent recipient", "last_activity": "0",
        "workspace_label": "Fixture", "since_unix_ms": 1_000, "cwd": CHECKOUT,
    }))
    .unwrap();
    guard
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .insert("recipient".into(), asleep);
    close_pane(&mut guard, "recipient");
    assert_eq!(phone_lists(&guard, "recipient"), listed, "asleep");
    // Its pane closed by the engine, with no sleep.
    guard.snapshot.ui_state.agent_sleep.records.clear();
    assert_eq!(phone_lists(&guard, "recipient"), listed, "closed");
    // A pane nothing opened a View from lists none.
    assert_eq!(phone_lists(&guard, "w9:p9"), Some(Vec::new()));
    // A pane listed again under the id with no terminal known yet is not
    // asked of anything else.
    guard.snapshot.navigator.workspaces[0].checkouts[0].tabs[0]
        .panes
        .push(super::pane("recipient", CHECKOUT));
    assert_eq!(phone_lists(&guard, "recipient"), None);
    close_pane(&mut guard, "recipient");
    guard.delivery_ledger = Err("ledger_unavailable".into());
    assert!(guard.phone_looks("recipient").is_err());
}

/// A registration keeps the terminal its agent ran in when a move gave the
/// pane another id, so for a closed pane the registration is asked before
/// the engine's rule, which would name the new id.
#[test]
fn a_registration_whose_pane_moved_names_the_terminal_its_views_were_opened_in() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    own_terminals(&mut guard);
    keyboard(&mut guard, Some("sender"));
    let page = open(&mut guard, "recipient", "docs/metrics.html");
    close_pane(&mut guard, "recipient");
    let mut moved = registration("agent-1", "moved", "another-session");
    moved.terminal_id = Some(crate::engine::own::terminal_of_pane("recipient"));
    register(&mut guard, &[]);
    assert_eq!(
        phone_lists(&guard, "moved"),
        Some(Vec::new()),
        "by the rule"
    );
    register(&mut guard, &[moved]);
    assert_eq!(
        phone_lists(&guard, "moved"),
        Some(vec![page]),
        "by the registration"
    );
}

/// B40: a restarted engine gives a pane id to another agent. The id finds the
/// newest registration naming it, whose own terminal and session are matched,
/// so an older agent's Views are not listed as the newer one's.
#[test]
fn a_reused_pane_id_lists_the_newest_agents_views_only() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("sender"));
    open(&mut guard, "recipient", "docs/older.html");
    let older = registration("agent-1", "recipient", "recipient-session");
    let mut newer = registration("agent-2", "recipient", "newer-session");
    newer.terminal_id = Some("term-newer".into());
    for pane in &mut guard.snapshot.navigator.workspaces[0].checkouts[0].tabs[0].panes {
        if pane.id == "recipient" {
            pane.terminal_id.clone_from(&newer.terminal_id);
        }
    }
    for agent in &mut guard.snapshot.navigator.agents {
        if agent.pane_id == "recipient" {
            agent.lineage_session.clone_from(&newer.actor.session);
        }
    }
    let page = open(&mut guard, "recipient", "docs/newer.html");
    register(&mut guard, &[older, newer]);
    let listed = Some(vec![page]);
    assert_eq!(phone_lists(&guard, "recipient"), listed, "while it is open");
    close_pane(&mut guard, "recipient");
    assert_eq!(phone_lists(&guard, "recipient"), listed, "once it closed");
}

/// A pane of a connected device closes as one here does: its registration
/// keeps the device's own pane id, which the core names by its device, and
/// the session it recorded is the one the device's row opened the View as.
#[test]
fn a_devices_closed_panes_view_is_listed_by_its_registration_or_its_own_pane_id() {
    use super::read_on_look::{DEVICE, add_device, device_session, pane_id};
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    let origin = super::read_on_look::origins().into_iter().next().unwrap();
    let _views = add_device(&mut guard, origin, false);
    let mut session = device_session("/srv/repo", &[("p1", "working", 1)], "p1");
    // The device's own engine runs the terminal of its own pane id.
    session.workspaces[0].checkouts[0].tabs[0].panes[0].terminal_id =
        Some(crate::engine::own::terminal_of_pane("p1"));
    // As the engine lists it (`session_digest` of its native session).
    session.agents[0].lineage_session = crate::engine::tokens::session_digest("s-p1");
    let remote = guard
        .snapshot
        .status
        .remote
        .iter_mut()
        .find(|remote| remote.target_id == DEVICE)
        .unwrap();
    remote.session = Some(session);
    let pane = pane_id("p1");
    let opener = guard.pane_opener(&pane).unwrap();
    let mut record = registration("agent-1", "p1", "unused");
    record.machine = DEVICE.into();
    record.session = "s-p1".into();
    record.terminal_id = Some(crate::engine::own::terminal_of_pane("p1"));
    record.actor.device_id = DEVICE.into();
    record.actor.pane_id.clone_from(&pane);
    // As `validate_records` holds every registration to.
    record.actor.session = crate::engine::tokens::session_digest(&record.session);
    assert_eq!(opener.session, record.actor.session);
    assert_eq!(opener.device_id, record.machine);
    let place = crate::workspace_views::Place::Shelf;
    let key = (DEVICE.to_owned(), "/srv/repo".to_owned());
    let page = guard
        .change_view_layout(&key, &place, |layout, stamp| {
            let mut display =
                layout.new_display("docs/metrics.html", DisplayKind::File, None, false);
            display.opened_by(opener, stamp);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    assert_eq!(phone_lists(&guard, &pane), Some(vec![page.clone()]));
    let remote = guard
        .snapshot
        .status
        .remote
        .iter_mut()
        .find(|remote| remote.target_id == DEVICE)
        .unwrap();
    remote.session = None;
    register(&mut guard, &[]);
    assert_eq!(
        phone_lists(&guard, &pane),
        Some(vec![page.clone()]),
        "unregistered: by the device's own pane id"
    );
    register(&mut guard, &[record]);
    assert_eq!(phone_lists(&guard, &pane), Some(vec![page]), "registered");
    // The same bare id on this machine is another pane, which opened none.
    assert_eq!(phone_lists(&guard, "p1"), Some(Vec::new()));
}

/// Each row of `N views` carries the stamp its place in the list comes from,
/// so the time and the order cannot disagree: two tabs of one file are one
/// row whose time is the newest of them, and a View stored before opens were
/// stamped has none.
#[test]
fn a_row_carries_the_stamp_its_place_in_the_list_comes_from() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    keyboard(&mut guard, Some("recipient"));
    let old = open(&mut guard, "recipient", "src/old.ts");
    let first = open(&mut guard, "recipient", "src/a.ts");
    let newest = open(&mut guard, "recipient", "src/b.ts");
    let second_area = guard
        .change_front_layout(&key(), |layout, stamp| {
            let area = layout.active_area().id.clone();
            layout
                .split(&first, &area, crate::view_layout::Edge::Right, stamp)
                .map(|area| (area, true))
        })
        .unwrap();
    let again = guard
        .change_front_layout(&key(), |layout, stamp| {
            let display = layout.new_display("src/a.ts", DisplayKind::File, None, false);
            let id = display.id.clone();
            layout.insert(&second_area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let action = Action::OpenFile {
        path: "src/a.ts".into(),
        source: false,
    };
    guard.stamp_control_opener(&key(), "recipient", &action, &again);
    guard
        .change_front_layout(&key(), |layout, _| {
            layout.display_mut(&old).unwrap().opened_stamp = 0;
            Ok(((), true))
        })
        .unwrap();
    guard.sync_workspace_view();
    let stamp =
        |runtime: &Runtime, id: &str| runtime.view_display(&key(), id).unwrap().opened_stamp;
    let a = stamp(&guard, &first).max(stamp(&guard, &again));
    assert!(a > stamp(&guard, &newest));
    let rows = pane_views(&guard, "recipient");
    let listed: Vec<(&str, Option<u64>)> = rows
        .iter()
        .map(|row| (row.path.as_str(), row.opened_unix_ms))
        .collect();
    assert_eq!(
        listed,
        [
            ("src/a.ts", Some(a)),
            ("src/b.ts", Some(stamp(&guard, &newest))),
            ("src/old.ts", None),
        ]
    );
}
