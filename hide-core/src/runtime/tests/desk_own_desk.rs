use super::workspace_view::{second_checkout, with_new_views};
use super::*;
use crate::model::{ViewDisplaySnapshot, ViewNodeSnapshot};
use crate::workspace_control::{Action, ActionPreparation, ActionResult, Refusal};

// PRD desk-own-desk: Desk's own desk is the View areas a Workspace's Agent
// tab keeps, kept by the core in Desk's store. A file there is its own
// checkout's document, opened from Desk without bringing anything forward,
// and the core holds it while a View of Desk's desk shows it; Desk's desk and
// the Workspaces' desks never take in each other's opens (D-04, B15).

fn desk_runtime(name: &str) -> (Runtime, String, PathBuf) {
    let (runtime, checkout_id, directory) = strip_checkout(name);
    let mut runtime = with_new_views(runtime, name);
    runtime.start_test_desk();
    (runtime, checkout_id, directory)
}

/// `desk_runtime` with a second checkout, not in front, and Desk's agent
/// sitting in a thread's seat, whose desk the window shows, as it does while
/// the operator is in that thread.
pub(super) fn desk_runtime_with_other(name: &str) -> (Runtime, PathBuf, String) {
    let (mut runtime, _, directory) = strip_checkout(name);
    let (other, other_checkout) = second_checkout(&mut runtime, &directory);
    let mut runtime = with_new_views(runtime, name);
    // This machine's engine is connected, as an agent's file open requires.
    runtime.snapshot.status.engine.state = "connected".into();
    runtime.open_test_desk();
    let seat = runtime.test_thread();
    show_desk(&mut runtime, Some(seat));
    (runtime, other, other_checkout)
}

fn open_on_desk(runtime: &mut Runtime, workspace_id: &str, checkout_id: &str, path: &Path) {
    open_on_desk_as(
        runtime,
        workspace_id,
        checkout_id,
        path,
        serde_json::json!({}),
    );
}

fn open_on_desk_as(
    runtime: &mut Runtime,
    workspace_id: &str,
    checkout_id: &str,
    path: &Path,
    how: serde_json::Value,
) {
    let mut payload = serde_json::json!({
        "kind": "file",
        "workspace_id": workspace_id,
        "checkout_id": checkout_id,
        "path": path.to_string_lossy(),
    });
    if let (Some(payload), Some(how)) = (payload.as_object_mut(), how.as_object()) {
        payload.extend(how.clone());
    }
    runtime.dispatch_json(&explorer_event("desk_view_open", payload));
}

/// A `view_layout` on the desk in front, the one the window draws.
fn desk_layout(runtime: &mut Runtime, action: serde_json::Value) {
    let mut payload = action;
    payload["workspace"] =
        serde_json::json!({"device_id": runtime.node.as_str(), "path": runtime.front_desk_key().1});
    runtime.dispatch_json(&explorer_event("view_layout", payload));
}

fn front(runtime: &Runtime) -> (Option<String>, Option<String>) {
    let navigator = &runtime.snapshot.navigator;
    (
        navigator.focused_workspace_id.clone(),
        navigator.focused_checkout_id.clone(),
    )
}

fn open_tab(runtime: &Runtime, path: &Path) -> Option<String> {
    let path = path.to_string_lossy();
    runtime
        .snapshot
        .editor
        .tabs
        .iter()
        .find(|tab| tab.path == path)
        .map(|tab| tab.id.clone())
}

fn displays(node: &ViewNodeSnapshot) -> Vec<ViewDisplaySnapshot> {
    let mut found = Vec::new();
    let mut nodes = vec![node.clone()];
    while let Some(node) = nodes.pop() {
        match node {
            ViewNodeSnapshot::Area(area) => found.extend(area.displays),
            ViewNodeSnapshot::Split(split) => nodes.extend([*split.second, *split.first]),
        }
    }
    found
}

/// Every View of Desk's desk as the snapshot carries it.
pub(super) fn desk_views(runtime: &mut Runtime) -> Vec<ViewDisplaySnapshot> {
    runtime.sync_workspace_view();
    runtime
        .snapshot
        .desk_view
        .as_ref()
        .map(|view| displays(&view.layout.root))
        .unwrap_or_default()
}

/// Every display path the front Workspace's View shows.
fn shown(runtime: &mut Runtime) -> Vec<String> {
    runtime.sync_workspace_view();
    runtime
        .snapshot
        .workspace_view
        .as_ref()
        .map(|view| displays(&view.layout.root))
        .unwrap_or_default()
        .into_iter()
        .map(|display| display.path)
        .collect()
}

#[test]
fn a_file_desk_opens_is_on_desks_desk_in_front_and_in_no_workspace_view() {
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("own-desk-open");
    let file = other.join("plan.md");
    std::fs::write(&file, "plan\n").expect("fixture");
    let before = front(&runtime);

    open_on_desk(&mut runtime, "workspace:other", &other_checkout, &file);

    assert_eq!(runtime.snapshot.status.last_error, None);
    assert_eq!(front(&runtime), before, "the front checkout stays");
    let views = desk_views(&mut runtime);
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].path, file.to_string_lossy());
    assert_eq!(views[0].state, crate::model::ViewDisplayState::Open);
    assert_eq!(
        views[0].origin.as_ref().map(|origin| origin.path.clone()),
        Some(other.to_string_lossy().into_owned()),
        "the View names its checkout"
    );
    let tab = open_tab(&runtime, &file).expect("the document is open");
    assert!(
        runtime.visible_view_documents().contains(&tab),
        "its text rides the documents section"
    );
    assert!(
        !shown(&mut runtime).contains(&file.to_string_lossy().into_owned()),
        "no Workspace's View takes it in (B15)"
    );
}

// An HTML file Desk opens is its page, as a terminal's click on it opens one
// (operator decisions 2026-12-02, mission-123 conv-marks, and 2026-12-04, an
// HTML file opens as its page everywhere): a page of Desk's desk at the
// file's `file:` address, loading from the file's checkout.
/// An HTML file has one tab on Desk's desk too: its source, opened first,
/// turns into its page where it stands when the file is opened again.
#[test]
fn an_html_files_source_on_desks_desk_turns_into_its_page_in_the_same_tab() {
    use crate::view_layout::DisplayKind;
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("own-desk-page-turn");
    let file = other.join("report.html");
    std::fs::write(&file, "<title>Report</title>\n").expect("fixture");
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &file,
        serde_json::json!({"source": true}),
    );
    let source = desk_views(&mut runtime)[0].id.clone();

    open_on_desk(&mut runtime, "workspace:other", &other_checkout, &file);

    assert_eq!(runtime.snapshot.status.last_error, None);
    let shown: Vec<_> = runtime
        .desk_views()
        .expect("Desk's desk")
        .displays()
        .map(|display| (display.id.clone(), display.kind, display.url.clone()))
        .collect();
    let url = hide_platform::path::to_file_url(&file.to_string_lossy(), "");
    assert_eq!(
        shown,
        vec![(source.clone(), DisplayKind::Browser, Some(url))]
    );
    assert_eq!(desk_front(&runtime), source);
}

#[test]
fn an_html_file_desk_opens_as_a_page_is_a_page_of_desks_desk_from_its_checkout() {
    use crate::view_layout::DisplayKind;
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("own-desk-page");
    let file = other.join("목업 1.html");
    std::fs::write(&file, "<title>목업</title>\n").expect("fixture");
    let before = front(&runtime);

    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &file,
        serde_json::json!({"kind": "file"}),
    );

    assert_eq!(runtime.snapshot.status.last_error, None);
    assert_eq!(front(&runtime), before, "the front checkout stays");
    let url = hide_platform::path::to_file_url(&file.to_string_lossy(), "");
    let pages: Vec<_> = runtime
        .desk_views()
        .expect("Desk's desk")
        .displays()
        .filter(|display| display.kind == DisplayKind::Browser)
        .map(|display| {
            (
                display.id.clone(),
                display.url.clone(),
                display.origin.clone(),
            )
        })
        .collect();
    assert_eq!(pages.len(), 1, "one page, and no file tab");
    let (id, page_url, origin) = &pages[0];
    assert_eq!(page_url.as_deref(), Some(url.as_str()));
    assert_eq!(
        origin.as_ref().map(|origin| origin.path.clone()),
        Some(other.to_string_lossy().into_owned()),
        "it loads from the file's checkout"
    );
    assert_eq!(desk_front(&runtime), *id);
    assert!(
        open_tab(&runtime, &file).is_none(),
        "no document is read for it"
    );

    // Opened again, it is the same page in front.
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &file,
        serde_json::json!({"kind": "file"}),
    );
    let count = runtime
        .desk_views()
        .unwrap()
        .displays()
        .filter(|display| display.kind == DisplayKind::Browser)
        .count();
    assert_eq!(count, 1);

    // A checkout that is gone opens nothing and says why.
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        "checkout:gone",
        &file,
        serde_json::json!({"kind": "file"}),
    );
    assert_eq!(
        error_kind(&runtime).as_deref(),
        Some("file.invalid_context")
    );

    // hided checked the path only for an event naming this machine: one that
    // names another machine for a checkout of this one, or a path that is not
    // absolute, opens no page.
    let other_file = other.join("다른 목업.html");
    let spoofed = serde_json::json!({"kind": "file", "device_id": "another-machine"});
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &other_file,
        spoofed,
    );
    let relative = serde_json::json!({"kind": "file", "path": "목업 1.html"});
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &file,
        relative,
    );
    let urls: Vec<_> = runtime
        .desk_views()
        .unwrap()
        .displays()
        .filter_map(|display| display.url.clone())
        .collect();
    assert_eq!(urls, std::slice::from_ref(&url), "no page beside the first");
    // Naming this machine is the same as naming none.
    let node = runtime.node.as_str().to_owned();
    let named = serde_json::json!({"kind": "file", "device_id": node});
    std::fs::write(&other_file, "<title>다른</title>\n").expect("fixture");
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &other_file,
        named,
    );
    let pages = runtime
        .desk_views()
        .unwrap()
        .displays()
        .filter(|display| display.kind == DisplayKind::Browser)
        .count();
    assert_eq!(pages, 2, "a page of the second file");
}

#[test]
fn opening_the_same_file_again_brings_its_tab_forward_instead_of_a_second() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-again");
    let notes = directory.join("notes.md");
    let next = directory.join("next.md");
    std::fs::write(&next, "next\n").expect("fixture");
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &notes);
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &next);
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &notes);

    runtime.sync_workspace_view();
    let view = runtime.snapshot.desk_view.clone().expect("Desk's desk");
    let views = displays(&view.layout.root);
    assert_eq!(views.len(), 2, "one tab per file (B14)");
    let ViewNodeSnapshot::Area(area) = &view.layout.root else {
        panic!("one area");
    };
    let front = views
        .iter()
        .find(|display| Some(&display.id) == area.active.as_ref())
        .expect("a tab in front");
    assert_eq!(front.path, notes.to_string_lossy());
}

#[test]
fn a_workspaces_open_never_lands_on_desks_desk_nor_desks_on_the_workspaces() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-apart");
    let notes = directory.join("notes.md");
    runtime.dispatch_json(&explorer_event(
        "file_open",
        serde_json::json!({"path": notes.to_string_lossy(), "workspace_id": "workspace:order", "checkout_id": checkout_id, "preview": false}),
    ));
    assert!(
        desk_views(&mut runtime).is_empty(),
        "B15: terminal mode's open"
    );
    let next = directory.join("next.md");
    std::fs::write(&next, "next\n").expect("fixture");
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &next);
    assert_eq!(
        shown(&mut runtime),
        vec![notes.to_string_lossy().into_owned()]
    );
    assert_eq!(desk_views(&mut runtime).len(), 1);
}

#[test]
fn a_workspace_closing_its_last_view_leaves_a_file_desks_desk_shows_and_desks_close_lets_it_go() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-shared");
    let file = directory.join("notes.md");
    runtime.dispatch_json(&explorer_event(
        "file_open",
        serde_json::json!({"path": file.to_string_lossy(), "workspace_id": "workspace:order", "checkout_id": checkout_id, "preview": false}),
    ));
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &file);
    let tab = open_tab(&runtime, &file).expect("one shared document");
    runtime.sync_workspace_view();
    let view = runtime
        .snapshot
        .workspace_view
        .clone()
        .expect("a front Workspace");
    let display = displays(&view.layout.root)[0].id.clone();
    runtime.dispatch_json(&explorer_event(
        "view_layout",
        serde_json::json!({"action": "close", "display_id": display, "workspace": {"device_id": view.device_id, "path": view.path}}),
    ));
    assert_eq!(open_tab(&runtime, &file).as_deref(), Some(tab.as_str()));
    assert!(
        shown(&mut runtime).is_empty(),
        "the View does not take it back"
    );

    let desk = desk_views(&mut runtime)[0].id.clone();
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "close", "display_id": desk}),
    );
    assert_eq!(runtime.snapshot.status.last_error, None);
    assert_eq!(
        open_tab(&runtime, &file),
        None,
        "B32: nothing else shows it"
    );
    assert!(desk_views(&mut runtime).is_empty());
}

#[test]
fn closing_desks_last_view_of_unsaved_work_asks_for_save_or_dont_save() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-unsaved");
    let file = directory.join("notes.md");
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &file);
    let tab = open_tab(&runtime, &file).expect("open");
    runtime.dispatch_json(&explorer_event(
        "file_draft",
        serde_json::json!({"tab_id": tab, "contents_utf8": "changed\n"}),
    ));
    let desk = desk_views(&mut runtime)[0].id.clone();
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "close", "display_id": desk}),
    );
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("view_layout.unsaved")
    );
    assert_eq!(desk_views(&mut runtime).len(), 1, "the tab stays");
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "close", "display_id": desk, "discard": true}),
    );
    assert_eq!(open_tab(&runtime, &file), None);
}

#[test]
fn desks_desk_splits_and_resizes_as_a_workspaces_desk_does() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-split");
    let next = directory.join("next.md");
    std::fs::write(&next, "next\n").expect("fixture");
    open_on_desk(
        &mut runtime,
        "workspace:order",
        &checkout_id,
        &directory.join("notes.md"),
    );
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &next);
    runtime.sync_workspace_view();
    let view = runtime.snapshot.desk_view.clone().expect("Desk's desk");
    let ViewNodeSnapshot::Area(area) = &view.layout.root else {
        panic!("one area");
    };
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "split", "display_id": area.displays[1].id, "area_id": area.id, "edge": "right", "request_id": "s-1"}),
    );
    assert_eq!(runtime.snapshot.status.last_error, None);
    runtime.sync_workspace_view();
    let view = runtime.snapshot.desk_view.clone().expect("Desk's desk");
    let ViewNodeSnapshot::Split(split) = &view.layout.root else {
        panic!("two areas after the split (B5)");
    };
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "resize", "split_id": split.id, "ratio": 0.3}),
    );
    runtime.sync_workspace_view();
    let ViewNodeSnapshot::Split(split) = &runtime.snapshot.desk_view.clone().unwrap().layout.root
    else {
        panic!("still split");
    };
    assert!((split.ratio - 0.3).abs() < 1e-6);
}

#[test]
fn past_thirty_two_views_the_one_looked_at_longest_ago_closes() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-cap");
    let files: Vec<PathBuf> = (0..33)
        .map(|n| {
            let file = directory.join(format!("f{n:02}.md"));
            std::fs::write(&file, "x\n").expect("fixture");
            file
        })
        .collect();
    for file in &files {
        open_on_desk(&mut runtime, "workspace:order", &checkout_id, file);
    }
    let paths: Vec<String> = desk_views(&mut runtime)
        .into_iter()
        .map(|display| display.path)
        .collect();
    assert_eq!(paths.len(), crate::view_layout::MAX_VIEW_DISPLAYS);
    assert!(
        !paths.contains(&files[0].to_string_lossy().into_owned()),
        "B28: the oldest went"
    );
    assert!(paths.contains(&files[32].to_string_lossy().into_owned()));
    assert_eq!(open_tab(&runtime, &files[0]), None, "its document with it");
}

#[test]
fn desk_switched_off_lets_its_documents_go_keeps_its_tabs_and_reads_them_back_on() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-off");
    let file = directory.join("notes.md");
    let edited = directory.join("edited.md");
    std::fs::write(&edited, "edited\n").expect("fixture");
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &file);
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &edited);
    let draft = open_tab(&runtime, &edited).expect("open");
    runtime.dispatch_json(&explorer_event(
        "file_draft",
        serde_json::json!({"tab_id": draft, "contents_utf8": "changed\n"}),
    ));

    runtime.dispatch_json(&explorer_event(
        "desk_settings_set",
        serde_json::json!({"enabled": false}),
    ));
    assert_eq!(open_tab(&runtime, &file), None, "B33: let go");
    assert!(
        shown(&mut runtime).contains(&edited.to_string_lossy().into_owned()),
        "the unsaved one goes to its checkout's View"
    );
    assert!(runtime.snapshot.desk_view.is_none(), "no desk while off");
    assert_eq!(
        runtime.desk_stored_for_test().thread_views[0]
            .views
            .display_count(),
        2,
        "the tabs stay"
    );

    runtime.dispatch_json(&explorer_event(
        "desk_settings_set",
        serde_json::json!({"enabled": true}),
    ));
    assert!(open_tab(&runtime, &file).is_some(), "read back");
    let states: Vec<_> = desk_views(&mut runtime)
        .into_iter()
        .map(|display| display.state)
        .collect();
    assert_eq!(states.len(), 2);
}

#[test]
fn desks_desk_is_refused_while_desk_is_off() {
    let (runtime, checkout_id, directory) = strip_checkout("own-desk-refused-off");
    let mut runtime = with_new_views(runtime, "own-desk-refused-off");
    let file = directory.join("notes.md");
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &file);
    assert_eq!(open_tab(&runtime, &file), None);
    assert!(runtime.snapshot.desk_view.is_none());
}

#[test]
fn desks_desk_survives_a_restart_through_desks_store() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-store");
    open_on_desk(
        &mut runtime,
        "workspace:order",
        &checkout_id,
        &directory.join("notes.md"),
    );
    let stored = runtime.desk_stored_for_test().clone();
    let bytes = crate::desk::encode_for_test(&stored);
    let read = crate::desk::decode_for_test(&bytes).expect("reads");
    assert_eq!(read.views.display_count(), 0);
    assert_eq!(read.thread_views.len(), 1);
    let room = &read.thread_views[0];
    assert_eq!(room.thread, hide_kit::layout::DESK_CONVERSATION_BASE);
    assert_eq!(room.views.display_count(), 1);
    let display = room.views.displays().next().unwrap();
    assert_eq!(
        display.origin.as_ref().map(|origin| origin.path.clone()),
        Some(directory.to_string_lossy().into_owned())
    );
    assert_eq!(display.tab_id, None, "the binding is never stored");
}

// `hide file open` from Desk's agent (D-13): the file is checked inside the
// project Hide shows that holds it, read on that checkout's host as an
// agent's file open is, and goes in front of Desk's desk; it brings no
// checkout forward and shows in no Workspace's View.

fn desk_context() -> crate::workspace_control::Context {
    crate::desk::desk_context(crate::node::TEST_NODE)
}

fn desk_action(runtime: &mut Runtime, id: &str, action: Action) -> Result<ActionResult, Refusal> {
    let expected = desk_context();
    let material = match runtime.workspace_control_prepare_action(
        crate::node::TEST_NODE,
        &crate::runtime::desk::test_desk_caller(),
        &expected,
        id,
        &action,
    )? {
        ActionPreparation::Cached(cached) => return cached,
        ActionPreparation::Ready => Ok(None),
        ActionPreparation::Read(source) => source.read().map(Some),
    };
    runtime.workspace_control_action(
        crate::node::TEST_NODE,
        &crate::runtime::desk::test_desk_caller(),
        &expected,
        id,
        action,
        material,
    )
}

pub(super) fn agent_open(
    runtime: &mut Runtime,
    id: &str,
    path: &Path,
) -> Result<ActionResult, Refusal> {
    desk_action(
        runtime,
        id,
        Action::OpenFile {
            path: path.to_string_lossy().into_owned(),
            source: false,
        },
    )
}

#[test]
fn a_file_desks_agent_opens_goes_in_front_of_desks_desk() {
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-agent");
    let file = other.join("plan.md");
    std::fs::write(&file, "plan\n").expect("fixture");
    let before = front(&runtime);

    let opened = agent_open(&mut runtime, "r-1", &file).expect("Desk opens a file of a project");

    assert_eq!(opened.context, desk_context(), "it answers as Desk");
    assert_eq!(front(&runtime), before, "no checkout comes forward");
    let views = desk_views(&mut runtime);
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].path, file.to_string_lossy());
    assert_eq!(
        runtime.snapshot.desk_view.as_ref().map(|view| view.opened),
        Some(1)
    );
    assert!(!shown(&mut runtime).contains(&file.to_string_lossy().into_owned()));

    // The same command again answers the same open.
    let again = agent_open(&mut runtime, "r-1", &file).unwrap();
    assert_eq!(again.view_id, opened.view_id);
    assert_eq!(desk_views(&mut runtime).len(), 1);
}

/// PRD external-connections B15: a file Hide Bot's agent opens in a turn
/// rides on that turn's reply, once however often it was opened, where it
/// is: its machine, its checkout and its path.
#[test]
fn a_file_desks_agent_opens_in_a_turn_rides_on_its_reply() {
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-carried");
    let file = other.join("plan.md");
    std::fs::write(&file, "plan\n").expect("fixture");
    runtime.test_turn_start();
    agent_open(&mut runtime, "r-1", &file).expect("Desk opens a file of a project");
    agent_open(&mut runtime, "r-2", &file).expect("and again");

    let files = runtime.test_turn_end();

    let path = file.to_string_lossy().into_owned();
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].device, crate::node::TEST_NODE);
    assert_eq!(files[0].path, path);
    assert!(path.starts_with(&files[0].root), "{files:?}");
}

#[test]
fn an_agent_open_desks_desk_has_no_room_for_is_refused_and_opens_when_asked_again_after_room_is_made()
 {
    let (mut runtime, other, checkout) = desk_runtime_with_other("own-desk-agent-full");
    // Thirty-two Views of unsaved work on the seat's thread's desk, none of
    // which may close to make room (B28).
    let seat = serde_json::json!({"thread": runtime.test_thread()});
    for n in 0..crate::view_layout::MAX_VIEW_DISPLAYS {
        let file = other.join(format!("f{n:02}.md"));
        std::fs::write(&file, "x\n").expect("fixture");
        open_on_desk_as(
            &mut runtime,
            "workspace:other",
            &checkout,
            &file,
            seat.clone(),
        );
        let tab = open_tab(&runtime, &file).expect("open");
        runtime.dispatch_json(&explorer_event(
            "file_draft",
            serde_json::json!({"tab_id": tab, "contents_utf8": "changed\n"}),
        ));
    }
    let file = other.join("plan.md");
    std::fs::write(&file, "plan\n").expect("fixture");

    let refused = agent_open(&mut runtime, "r-full", &file).unwrap_err();

    assert_eq!(refused.reason, "desk_open_refused");
    assert_eq!(
        runtime.snapshot.desk_view.as_ref().map(|view| view.opened),
        Some(0),
        "a refused open is no open the window shows the desk for"
    );
    assert!(
        !desk_views(&mut runtime)
            .iter()
            .any(|view| view.path == file.to_string_lossy())
    );

    let first = desk_views(&mut runtime)[0].id.clone();
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "close", "display_id": first, "discard": true}),
    );
    agent_open(&mut runtime, "r-full", &file).expect("the same request opens once there is room");
    assert!(
        desk_views(&mut runtime)
            .iter()
            .any(|view| view.path == file.to_string_lossy())
    );
}

/// What the core refuses of Desk's open: a diff, an action that needs a
/// checkout, a missing file, a path only a machine that is not connected
/// holds, and, as the core's backstop, a path outside every project. hided
/// hands a path outside every machine's projects to the window's grant
/// before it reaches the core (`outside_target`), so the core sees one only
/// when no window took it, and a path never reads as a project's by its
/// first letters.
#[test]
fn the_core_refuses_desks_diff_a_checkout_action_a_missing_file_a_disconnected_machines_path_and_one_no_grant_took()
 {
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-agent-refused");
    let file = other.join("a.rs");
    std::fs::write(&file, "a\n").expect("fixture");
    let reason = |result: Result<ActionResult, Refusal>| result.unwrap_err().reason;

    assert_eq!(
        reason(desk_action(
            &mut runtime,
            "diff",
            Action::OpenDiff {
                path: file.to_string_lossy().into_owned()
            }
        )),
        "desk_diff_unsupported"
    );
    assert_eq!(
        reason(desk_action(
            &mut runtime,
            "select",
            Action::Select {
                view_id: "v".into(),
                expected_browser_area: None
            }
        )),
        "desk_has_no_checkout"
    );
    let outside = other.with_file_name("own-desk-agent-refused-outside");
    std::fs::create_dir_all(&outside).unwrap();
    let stray = outside.join("notes.md");
    std::fs::write(&stray, "x\n").unwrap();
    assert_eq!(
        reason(agent_open(&mut runtime, "outside", &stray)),
        "desk_file_outside_project"
    );
    let sibling = PathBuf::from(format!("{}x/a.rs", other.to_string_lossy()));
    assert_eq!(
        reason(agent_open(&mut runtime, "sibling", &sibling)),
        "desk_file_outside_project"
    );
    assert_eq!(
        reason(agent_open(&mut runtime, "missing", &other.join("gone.md"))),
        "file_missing"
    );
    device_status(&mut runtime, "disconnected");
    assert_eq!(
        reason(agent_open(
            &mut runtime,
            "device",
            Path::new(&format!("{DEVICE_ROOT}/notes.md"))
        )),
        "host_unavailable",
        "a device's project path is that device's, not this machine's outside file"
    );
    assert!(desk_views(&mut runtime).is_empty(), "nothing refused opens");
}

/// Desk's agent's `hide browser open` of `url`, as its `hide` sends it.
pub(super) fn agent_page(
    runtime: &mut Runtime,
    id: &str,
    url: &str,
) -> Result<ActionResult, Refusal> {
    desk_action(
        runtime,
        id,
        Action::OpenBrowser {
            url: url.to_owned(),
            area_id: None,
            new_target: false,
        },
    )
}

/// Desk's agent's `hide browser open` puts a page in front of its thread's desk as
/// its file open puts a file (operator decision 2026-12-04): an HTML file of
/// a project as its page loading from that checkout, a web address as a page
/// of the core's machine, each answered with its display and load, the bot's
/// open for the operator to look at, bringing no checkout forward, and the
/// same request id answering the same open.
#[test]
fn a_page_desks_agent_opens_goes_in_front_of_desks_desk_as_its_open_to_look_at() {
    use crate::view_layout::DisplayKind;
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-agent-page");
    let deck = other.join("덱 1.html");
    std::fs::write(&deck, "<title>덱</title>\n").expect("fixture");
    let url = hide_platform::path::to_file_url(&deck.to_string_lossy(), "");
    // The seat's thread's desk, which the fixture keeps in front.
    let desk = runtime.front_desk_key();
    let before = front(&runtime);
    let page = |runtime: &Runtime, id: &str| {
        runtime
            .desk_views()
            .expect("Desk's desk")
            .display(id)
            .cloned()
            .expect("the page")
    };

    let opened = agent_page(&mut runtime, "p-1", &url).expect("Desk opens a project's HTML file");

    assert_eq!(opened.context, desk_context(), "it answers as Desk");
    let shown = page(&runtime, &opened.view_id);
    assert_eq!(
        (shown.kind, shown.url.as_deref(), opened.load),
        (DisplayKind::Browser, Some(url.as_str()), Some(shown.load)),
        "the answer names the page and its load"
    );
    assert_eq!(
        shown.origin.map(|origin| origin.path),
        Some(other.to_string_lossy().into_owned()),
        "it loads from the file's checkout"
    );
    assert_eq!(desk_front(&runtime), opened.view_id);
    assert_eq!(front(&runtime), before, "no checkout comes forward");
    desk_views(&mut runtime);
    assert_eq!(
        runtime.snapshot.desk_view.as_ref().map(|view| view.opened),
        Some(1),
        "a window showing Desk shows the desk for it"
    );
    assert!(
        shown
            .opener
            .as_ref()
            .is_some_and(|opener| runtime.is_desk_opener(opener)),
        "it is the bot's open"
    );
    assert!(
        unseen(&runtime, &desk, &opened.view_id),
        "and waits to be looked at"
    );

    let again = agent_page(&mut runtime, "p-1", &url).unwrap();
    assert_eq!(again, opened, "the same request answers the same open");
    assert_eq!(
        agent_page(&mut runtime, "p-1", "https://example.com/other")
            .unwrap_err()
            .reason,
        "request_id_reused",
        "and a different open with it is refused, as a pane's is"
    );
    let pages = |runtime: &Runtime| {
        runtime
            .desk_views()
            .unwrap()
            .displays()
            .filter(|display| display.kind == DisplayKind::Browser)
            .count()
    };
    assert_eq!(pages(&runtime), 1);

    let web = agent_page(&mut runtime, "p-2", "https://example.com/report")
        .expect("Desk opens a web address");
    let shown = page(&runtime, &web.view_id);
    assert_eq!(
        (shown.url.as_deref(), shown.origin, web.load),
        (Some("https://example.com/report"), None, Some(shown.load)),
        "a web page loads on the core's machine, where Desk runs"
    );
    assert_eq!(desk_front(&runtime), web.view_id);
    assert!(unseen(&runtime, &desk, &web.view_id));
    assert_eq!(pages(&runtime), 2);

    // A deck opened at a slide lands there: the address keeps its fragment.
    let slide = hide_platform::path::to_file_url(&deck.to_string_lossy(), "#slide3");
    let at = agent_page(&mut runtime, "p-3", &slide).expect("Desk opens the deck at a slide");
    assert_eq!(
        page(&runtime, &at.view_id).url.as_deref(),
        Some(slide.as_str())
    );
}

/// A page is checked as Desk's file is: an HTML file outside every project
/// no window's grant took (the core's backstop), a file that is not HTML, a
/// missing one and an address no page may hold open nothing, and a page's
/// own new target, a window gateway's, is no open of Desk's.
#[test]
fn desks_agent_is_refused_a_page_outside_every_project_a_file_that_is_not_html_and_a_pages_own_target()
 {
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-agent-page-refused");
    let page = |path: &Path| hide_platform::path::to_file_url(&path.to_string_lossy(), "");
    let reason = |result: Result<ActionResult, Refusal>| result.unwrap_err().reason;
    let outside = other.with_file_name("own-desk-agent-page-refused-outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("mock.html"), "<p>x</p>\n").unwrap();
    std::fs::write(other.join("notes.md"), "x\n").unwrap();

    assert_eq!(
        reason(agent_page(
            &mut runtime,
            "outside",
            &page(&outside.join("mock.html"))
        )),
        "desk_file_outside_project"
    );
    assert_eq!(
        reason(agent_page(
            &mut runtime,
            "not-html",
            &page(&other.join("notes.md"))
        )),
        "not_html"
    );
    assert_eq!(
        reason(agent_page(
            &mut runtime,
            "missing",
            &page(&other.join("gone.html"))
        )),
        "html_unavailable"
    );
    assert_eq!(
        reason(agent_page(&mut runtime, "address", "https://exa mple.com/")),
        "invalid_address"
    );
    // A `..` that leaves the project is read where it leads.
    let up = format!(
        "{}/../{}/mock.html",
        other.to_string_lossy(),
        outside.file_name().unwrap().to_string_lossy()
    );
    assert_eq!(
        reason(agent_page(
            &mut runtime,
            "up",
            &hide_platform::path::to_file_url(&up, "")
        )),
        "path_outside_checkout"
    );
    // A file on another host is no file of a project here.
    assert_eq!(
        reason(agent_page(
            &mut runtime,
            "host",
            &format!(
                "file://elsewhere{}",
                other.join("mock.html").to_string_lossy()
            )
        )),
        "invalid_address"
    );
    // A link inside the project to a page outside it is not read through.
    #[cfg(unix)]
    {
        let link = other.join("link.html");
        std::os::unix::fs::symlink(outside.join("mock.html"), &link).unwrap();
        assert_eq!(
            reason(agent_page(&mut runtime, "link", &page(&link))),
            "html_unavailable"
        );
    }
    assert_eq!(
        reason(desk_action(
            &mut runtime,
            "target",
            Action::OpenBrowser {
                url: "https://example.com/".into(),
                area_id: None,
                new_target: true,
            }
        )),
        "desk_has_no_checkout"
    );
    assert!(desk_views(&mut runtime).is_empty(), "nothing refused opens");
    assert_eq!(
        runtime.snapshot.desk_view.as_ref().map(|view| view.opened),
        Some(0)
    );
    assert_eq!(runtime.snapshot.status.last_error, None);
}

/// A file outside every project is the core's machine's, granted by the
/// window there as a pane agent's outside file is: Desk's agent's open puts
/// the grant in front of its thread's desk as the bot's open to look at,
/// answered as a page when it is HTML, and the same request id answers the
/// same open. The window is told to keep the grant, its page is held while
/// hidden, a grant the window lost takes its tab, and Desk's store keeps none.
#[test]
fn an_outside_file_desks_agent_opens_is_its_grant_in_front_of_its_threads_desk() {
    use crate::view_layout::{DisplayKind, ExternalKind};
    const PAGE: &str = "0123456789abcdef0123456789abcdef";
    const IMAGE: &str = "fedcba9876543210fedcba9876543210";
    let (mut runtime, _, _) = desk_runtime_with_other("own-desk-agent-outside");
    let desk = runtime.front_desk_key();
    let outside = |grant: &str, name: &str, kind| Action::OpenExternal {
        grant: grant.to_owned(),
        name: name.to_owned(),
        kind,
    };

    let page = desk_action(
        &mut runtime,
        "o-1",
        outside(PAGE, "mockup.html", ExternalKind::Html),
    )
    .expect("Desk opens an outside HTML file");
    assert_eq!(page.context, desk_context(), "it answers as Desk");
    let shown = runtime
        .desk_views()
        .and_then(|layout| layout.display(&page.view_id))
        .cloned()
        .expect("the tab");
    assert_eq!(
        (
            shown.kind,
            shown.external.as_ref().map(|file| file.grant.as_str()),
            page.load
        ),
        (DisplayKind::External, Some(PAGE), Some(shown.load)),
        "the answer names the page and its load"
    );
    assert_eq!(desk_front(&runtime), page.view_id);
    assert!(
        shown
            .opener
            .as_ref()
            .is_some_and(|opener| runtime.is_desk_opener(opener)),
        "it is the bot's open"
    );
    assert!(
        unseen(&runtime, &desk, &page.view_id),
        "waiting to be looked at"
    );
    assert_eq!(
        desk_action(
            &mut runtime,
            "o-1",
            outside(PAGE, "mockup.html", ExternalKind::Html)
        )
        .expect("answered again"),
        page,
        "the same request answers the same open"
    );

    let image = desk_action(
        &mut runtime,
        "o-2",
        outside(IMAGE, "shot.png", ExternalKind::Image),
    )
    .expect("Desk opens an outside image");
    assert_eq!(image.load, None, "a file's answer names no page");

    desk_views(&mut runtime);
    let mut grants = runtime.snapshot.external_grants.clone();
    grants.sort();
    assert_eq!(grants, [PAGE, IMAGE], "the window keeps both grants");
    let held: Vec<_> = runtime
        .snapshot
        .browser_views
        .iter()
        .filter(|row| {
            (row.device_id.as_str(), row.path.as_str()) == (desk.0.as_str(), desk.1.as_str())
        })
        .map(|row| (row.view_id.as_str(), row.url.as_deref()))
        .collect();
    assert_eq!(
        held,
        [(page.view_id.as_str(), None)],
        "the page is held with no address, and an image is no page"
    );

    let stored = crate::desk::encode_for_test(runtime.desk_stored_for_test());
    let stored = String::from_utf8(stored).expect("JSON");
    assert!(
        !stored.contains(PAGE) && !stored.contains(IMAGE) && !stored.contains("mockup.html"),
        "{stored}"
    );

    let outside_grants = |runtime: &Runtime| -> Vec<String> {
        runtime
            .desk_stored_for_test()
            .thread_views
            .iter()
            .flat_map(|desk| desk.views.displays())
            .filter_map(|display| display.external.as_ref().map(|file| file.grant.clone()))
            .collect()
    };
    assert!(runtime.dispatch_json(&explorer_event(
        "external_grants",
        serde_json::json!({"live": [IMAGE]}),
    )));
    assert_eq!(
        outside_grants(&runtime),
        [IMAGE],
        "a lost grant takes its tab"
    );

    // Desk switched off tells the window of no desk's tab, so they go.
    runtime.dispatch_json(&explorer_event(
        "desk_settings_set",
        serde_json::json!({"enabled": false}),
    ));
    assert!(outside_grants(&runtime).is_empty(), "off lets them go");
    runtime.sync_workspace_view();
    assert!(runtime.snapshot.external_grants.is_empty());
}

/// An outside file pressed in a bot's room, which this window granted, opens
/// on that thread's desk by its grant, as one pressed in a Workspace opens
/// there: its receipt names the tab, and the same grant pressed again brings
/// that tab in front rather than a second.
#[test]
fn an_outside_file_pressed_in_a_bots_room_opens_on_its_threads_desk_by_its_grant() {
    use crate::view_layout::DisplayKind;
    const GRANT: &str = "0123456789abcdef0123456789abcdef";
    let (mut runtime, _, _) = desk_runtime_with_other("own-desk-room-outside");
    let thread = runtime.test_thread();
    let press = |runtime: &mut Runtime, request_id: &str| {
        runtime.dispatch_json(&explorer_event(
            "desk_view_open",
            serde_json::json!({
                "kind": "outside",
                "grant": GRANT,
                "name": "mockup.html",
                "file_kind": "html",
                "request_id": request_id,
                "thread": thread,
            }),
        ));
    };
    let outside_tabs = |runtime: &Runtime| {
        runtime
            .desk_views()
            .expect("Desk's desk")
            .displays()
            .filter(|display| display.kind == DisplayKind::External)
            .count()
    };

    press(&mut runtime, "r-1");
    let receipt = open_receipt(&runtime, "r-1").expect("a receipt");
    assert!(receipt.ok, "{receipt:?}");
    let display = receipt.display_id.expect("the tab");
    let shown = runtime
        .desk_views()
        .and_then(|layout| layout.display(&display))
        .cloned()
        .expect("on the thread's desk");
    assert_eq!(
        shown.external.map(|file| file.grant),
        Some(GRANT.to_owned())
    );
    assert_eq!(desk_front(&runtime), display);

    press(&mut runtime, "r-2");
    assert_eq!(
        open_receipt(&runtime, "r-2").and_then(|receipt| receipt.display_id),
        Some(display)
    );
    assert_eq!(outside_tabs(&runtime), 1, "one tab per grant");
}

#[test]
fn desk_opens_nothing_while_its_process_is_not_running() {
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-agent-stopped");
    let file = other.join("a.md");
    std::fs::write(&file, "a\n").expect("fixture");
    runtime.close_test_desk();
    assert_eq!(
        agent_open(&mut runtime, "stopped", &file)
            .unwrap_err()
            .reason,
        "desk_not_running"
    );
}

/// Desk's Explorer changes its session's checkout whatever is in front, and
/// the core opens the file it creates in no View: the window opens it on
/// Desk's desk as any press does.
#[test]
fn desks_explorer_changes_its_sessions_checkout_and_opens_its_created_file_nowhere() {
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-explorer");
    let before = front(&runtime);
    let root = other.to_string_lossy().into_owned();

    runtime.dispatch_json(&explorer_event(
        "dir_create",
        serde_json::json!({"root": root, "parent": root, "name": "front-only"}),
    ));
    assert!(
        !other.join("front-only").exists(),
        "the Workspace's tree changes only the checkout in front"
    );
    runtime.dispatch_json(&explorer_event(
        "file_create",
        serde_json::json!({"desk": true, "root": root, "parent": root, "name": "made.md"}),
    ));
    let made = other.join("made.md");
    assert!(made.is_file());
    assert_eq!(front(&runtime), before, "the front checkout stays");
    assert_eq!(open_tab(&runtime, &made), None);
    assert!(desk_views(&mut runtime).is_empty());
}

#[test]
fn a_page_of_desks_desk_is_the_core_machines_and_resolves_to_load_there() {
    let (mut runtime, _, _) = desk_runtime("desk-own-desk-page");
    runtime.snapshot.status.engine.state = "connected".into();
    let node = runtime.node.as_str().to_owned();
    runtime.dispatch_json(&explorer_event(
        "browser_open",
        serde_json::json!({"url": "https://example.com/", "workspace": {"device_id": node, "path": "hide:desk"}}),
    ));
    let page = desk_views(&mut runtime)
        .into_iter()
        .find(|display| display.kind == crate::view_layout::DisplayKind::Browser)
        .expect("the page is on Desk's desk");
    assert_eq!(
        runtime
            .snapshot
            .desk_view
            .as_ref()
            .map(|view| view.device_id.clone()),
        Some(node.clone())
    );
    let load = runtime
        .view_display(&runtime.front_desk_key(), &page.id)
        .map(|display| display.load)
        .expect("the page's display");
    let source = runtime
        .browser_route_source(&node, "hide:desk", &page.id, load)
        .expect("a page of Desk's desk resolves");
    assert_eq!(
        (source.device_id, source.url),
        (node, "https://example.com/".to_owned())
    );
    assert!(
        shown(&mut runtime).is_empty(),
        "the page is on no Workspace's desk"
    );
}

// A View a session opened, pressed in its `뷰 N` list or on its card (D-12,
// B25, B34): it opens on Desk's desk from the session's own machine and
// checkout, and is seen only once it opened there.

const DEVICE: &str = "remote:desk-device";
const DEVICE_ROOT: &str = "/srv/remote";

/// A device whose one project is `DEVICE_ROOT`, as its engine session lists
/// it, in `state`.
fn device_status(runtime: &mut Runtime, state: &str) {
    let mut project = workspace(
        "remote-workspace",
        "Remote",
        DEVICE_ROOT,
        vec![checkout(
            "remote-workspace",
            "remote-checkout",
            DEVICE_ROOT,
            Some(pane("remote-pane", DEVICE_ROOT)),
        )],
    );
    project.device_id = DEVICE.to_owned();
    project.remote_target_id = Some(DEVICE.to_owned());
    runtime
        .snapshot
        .status
        .remote
        .retain(|remote| remote.target_id != DEVICE);
    runtime.snapshot.status.remote.push(RemoteStatusSnapshot {
        target_id: DEVICE.to_owned(),
        state: state.to_owned(),
        message: None,
        session: Some(RemoteSessionSnapshot {
            workspaces: vec![project],
            agents: Vec::new(),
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
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        unreachable_since_unix_ms: None,
    });
}

/// A View of `kind` at `at` (an address for a page) the session at `key`
/// opened and the operator has not looked at.
fn session_view(
    runtime: &mut Runtime,
    key: &(String, String),
    kind: crate::view_layout::DisplayKind,
    at: &str,
) -> String {
    let entry = runtime
        .workspace_views
        .as_mut()
        .expect("views")
        .views
        .entry(&key.0, &key.1);
    let layout = &mut entry
        .tray_entry(crate::workspace_views::PENDING_TRAY)
        .layout;
    let display = if kind == crate::view_layout::DisplayKind::Browser {
        layout.new_browser_display(at, 1)
    } else {
        layout.new_display(at, kind, None, false)
    };
    let id = display.id.clone();
    let area = layout.active_area().id.clone();
    layout.append(&area, display).expect("room");
    runtime.mark_view_unseen(key, &id);
    assert!(
        unseen(runtime, key, &id),
        "the fixture's View waits to be looked at"
    );
    id
}

fn open_output(runtime: &mut Runtime, key: &(String, String), id: &str) {
    runtime.dispatch_json(&explorer_event(
        "desk_view_open",
        serde_json::json!({"kind": "output", "device_id": key.0, "checkout": key.1, "id": id}),
    ));
}

/// `open_output` naming itself, as the window does to follow the open with the keyboard.
fn open_output_named(runtime: &mut Runtime, key: &(String, String), id: &str, request_id: &str) {
    runtime.dispatch_json(&explorer_event(
        "desk_view_open",
        serde_json::json!({"kind": "output", "device_id": key.0, "checkout": key.1, "id": id, "request_id": request_id}),
    ));
}

/// The receipt the core wrote for the open named `request_id`, if any.
fn open_receipt(
    runtime: &Runtime,
    request_id: &str,
) -> Option<crate::model::BrowserOpenReceiptSnapshot> {
    runtime
        .snapshot
        .status
        .browser_opens
        .iter()
        .find(|receipt| receipt.request_id == request_id)
        .cloned()
}

/// The display in front of Desk's desk's area in use.
fn desk_front(runtime: &Runtime) -> String {
    let layout = runtime.desk_views().expect("Desk's desk");
    layout
        .active_area()
        .active
        .clone()
        .expect("a display in front")
}

fn unseen(runtime: &Runtime, key: &(String, String), id: &str) -> bool {
    runtime
        .view_display(key, id)
        .is_some_and(|display| display.unseen.is_some())
}

fn error_kind(runtime: &Runtime) -> Option<String> {
    runtime
        .snapshot
        .status
        .last_error
        .as_ref()
        .map(|error| error.kind.clone())
}

#[test]
fn a_device_sessions_page_opens_on_desks_desk_and_loads_through_that_device() {
    use crate::view_layout::DisplayKind;
    let (mut runtime, _, _) = desk_runtime("own-desk-device-page");
    runtime.snapshot.status.engine.state = "connected".into();
    device_status(&mut runtime, "connected");
    let key = (DEVICE.to_owned(), DEVICE_ROOT.to_owned());
    let web = "http://localhost:5173/";
    let local = "file:///srv/remote/site/index.html";
    for url in [web, local] {
        let id = session_view(&mut runtime, &key, DisplayKind::Browser, url);
        open_output(&mut runtime, &key, &id);
        assert!(!unseen(&runtime, &key, &id), "{url} opened, so it is seen");
    }

    let node = runtime.node.as_str().to_owned();
    let pages: Vec<_> = runtime
        .desk_views()
        .expect("Desk's desk")
        .displays()
        .filter(|display| display.kind == DisplayKind::Browser)
        .map(|display| {
            (
                display.id.clone(),
                display.load,
                display.url.clone(),
                display.origin.clone(),
            )
        })
        .collect();
    assert_eq!(pages.len(), 2);
    for (id, load, url, origin) in &pages {
        assert_eq!(
            origin.as_ref().map(|origin| origin.key()),
            Some(key.clone())
        );
        let source = runtime
            .browser_route_source(&node, "hide:desk", id, *load)
            .expect("the page resolves");
        assert_eq!(
            (
                source.device_id.as_str(),
                source.checkout_path.as_str(),
                Some(&source.url)
            ),
            (DEVICE, DEVICE_ROOT, url.as_ref()),
            "it loads on the session's device, from its checkout"
        );
    }

    // The same address of this machine's session is another page.
    let directory = runtime
        .catalog_workspaces()
        .find(|workspace| workspace.device_id == node)
        .map(|workspace| workspace.path.clone())
        .expect("this machine's project");
    let here = (node.clone(), directory);
    let id = session_view(&mut runtime, &here, DisplayKind::Browser, web);
    open_output(&mut runtime, &here, &id);
    let pages = runtime
        .desk_views()
        .unwrap()
        .displays()
        .filter(|display| display.kind == DisplayKind::Browser)
        .count();
    assert_eq!(pages, 3, "a page of another machine at the same address");

    device_status(&mut runtime, "disconnected");
    let (id, load, ..) = &pages_of(&runtime)[0];
    assert!(
        runtime
            .browser_route_source(&node, "hide:desk", id, *load)
            .is_none(),
        "a page of a device that went away loads nowhere else"
    );
}

fn pages_of(runtime: &Runtime) -> Vec<(String, u64)> {
    runtime
        .desk_views()
        .expect("Desk's desk")
        .displays()
        .filter(|display| {
            display.kind == crate::view_layout::DisplayKind::Browser
                && display
                    .origin
                    .as_ref()
                    .is_some_and(|origin| origin.device_id == DEVICE)
        })
        .map(|display| (display.id.clone(), display.load))
        .collect()
}

#[test]
fn an_output_that_does_not_open_on_desks_desk_stays_to_look_at() {
    use crate::view_layout::DisplayKind;
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-output-refused");
    runtime.snapshot.status.engine.state = "connected".into();
    let key = (
        runtime.node.as_str().to_owned(),
        directory.to_string_lossy().into_owned(),
    );

    // An outside file is the desktop window's grant, which Desk's desk never holds.
    let shot = directory
        .with_file_name("own-desk-outside")
        .join("shot.png");
    let outside = session_view(
        &mut runtime,
        &key,
        DisplayKind::External,
        &shot.to_string_lossy(),
    );
    open_output(&mut runtime, &key, &outside);
    assert!(unseen(&runtime, &key, &outside));

    // Thirty-two Views of unsaved work leave no room (B28).
    for n in 0..crate::view_layout::MAX_VIEW_DISPLAYS {
        let file = directory.join(format!("f{n:02}.md"));
        std::fs::write(&file, "x\n").expect("fixture");
        open_on_desk(&mut runtime, "workspace:order", &checkout_id, &file);
        let tab = open_tab(&runtime, &file).expect("open");
        runtime.dispatch_json(&explorer_event(
            "file_draft",
            serde_json::json!({"tab_id": tab, "contents_utf8": "changed\n"}),
        ));
    }
    runtime.snapshot.status.last_error = None;
    let page = session_view(
        &mut runtime,
        &key,
        DisplayKind::Browser,
        "https://example.com/",
    );
    open_output(&mut runtime, &key, &page);
    assert!(
        unseen(&runtime, &key, &page),
        "a refused page stays to look at"
    );
    assert_eq!(
        error_kind(&runtime).as_deref(),
        Some(crate::view_layout::LayoutError::DisplayLimit.kind()),
        "the window says why"
    );
    let plan = directory.join("plan.md");
    std::fs::write(&plan, "plan\n").expect("fixture");
    let file = session_view(
        &mut runtime,
        &key,
        DisplayKind::File,
        &plan.to_string_lossy(),
    );
    open_output(&mut runtime, &key, &file);
    assert!(
        unseen(&runtime, &key, &file),
        "a refused file stays to look at"
    );
}

#[test]
fn a_file_of_a_device_that_is_away_waits_naming_it_and_no_read_begins() {
    let (mut runtime, _, _) = desk_runtime("own-desk-device-wait");
    let views = runtime.room_desk_for_test();
    let area = views.active_area().id.clone();
    let mut file = views.new_display(
        &format!("{DEVICE_ROOT}/plan.md"),
        crate::view_layout::DisplayKind::File,
        None,
        false,
    );
    file.origin = Some(crate::view_layout::ViewOrigin {
        device_id: DEVICE.to_owned(),
        path: DEVICE_ROOT.to_owned(),
    });
    let id = file.id.clone();
    views.append(&area, file).expect("room");

    assert!(
        !runtime.restore_desk_views(),
        "B41: no read while its device is away"
    );
    let shown = desk_views(&mut runtime);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].state, crate::model::ViewDisplayState::Waiting);
    assert!(
        shown[0]
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains(DEVICE)),
        "it names the device: {:?}",
        shown[0].reason
    );
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "retry", "display_id": id}),
    );
    assert_eq!(error_kind(&runtime).as_deref(), Some("view_layout.waiting"));
}

#[test]
fn desks_desk_comes_back_with_its_document_on_a_runtime_started_from_its_saved_store() {
    let (mut runtime, checkout_id, directory) = desk_runtime("own-desk-restart");
    let file = directory.join("notes.md");
    open_on_desk(&mut runtime, "workspace:order", &checkout_id, &file);
    let bytes = crate::desk::encode_for_test(runtime.desk_stored_for_test());

    // B8: a second runtime over the same checkout, Desk's store read from the file.
    let (second, _) = tab_order_runtime(&directory.to_string_lossy());
    let mut second = with_new_views(second, "own-desk-restart-second");
    second.read_desk_store_for_test(
        crate::desk::decode_for_test(&bytes).expect("the saved store reads"),
    );
    second.start_test_desk();
    let views = desk_views(&mut second);

    assert_eq!(views.len(), 1);
    assert_eq!(views[0].path, file.to_string_lossy());
    assert_eq!(views[0].state, crate::model::ViewDisplayState::Open);
    assert!(
        open_tab(&second, &file).is_some(),
        "its document was read back"
    );
}

/// B42: a file of a project with no tab yet that cannot be read opens on
/// Desk's desk as a tab saying why, in front, and Retry reads it once it can.
#[cfg(unix)]
#[test]
fn a_file_desk_cannot_read_opens_as_a_tab_saying_why_and_retry_reads_it_once_it_can() {
    use std::os::unix::fs::PermissionsExt;
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("own-desk-unreadable");
    let file = other.join("locked.md");
    std::fs::write(&file, "unlocked\n").expect("fixture");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).expect("lock");
    // A mode bit locks a file only for an account that is not root.
    if std::fs::read(&file).is_ok() {
        return;
    }

    open_on_desk(&mut runtime, "workspace:other", &other_checkout, &file);

    let views = desk_views(&mut runtime);
    assert_eq!(views.len(), 1, "the open is a View of Desk's desk");
    assert_eq!(views[0].path, file.to_string_lossy());
    let reason = runtime
        .snapshot
        .editor
        .tabs
        .iter()
        .find(|tab| tab.path == file.to_string_lossy())
        .and_then(|tab| tab.unavailable_reason.clone());
    assert!(reason.is_some(), "its tab says why it could not be read");

    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).expect("unlock");
    desk_layout(
        &mut runtime,
        serde_json::json!({"action": "retry", "display_id": views[0].id}),
    );

    let tab = runtime
        .snapshot
        .editor
        .tabs
        .iter()
        .find(|tab| tab.path == file.to_string_lossy())
        .expect("the tab stays");
    assert_eq!(tab.unavailable_reason, None, "Retry read the file");
    assert_eq!(desk_views(&mut runtime).len(), 1);
}

// Operator request 2026-11-27 (mission-109): a session's page or file opened on Desk's desk lands under a display id
// the window cannot know ahead, so an open that names itself gets the receipt a page open gets, naming the display
// placed in front, and the window's keyboard follows it there; a refused open's receipt says so.
#[test]
fn a_named_output_open_gets_a_receipt_naming_the_display_it_placed_in_front_of_desks_desk() {
    use crate::view_layout::DisplayKind;
    let (mut runtime, _, directory) = desk_runtime("own-desk-output-receipt");
    runtime.snapshot.status.engine.state = "connected".into();
    let key = (
        runtime.node.as_str().to_owned(),
        directory.to_string_lossy().into_owned(),
    );
    let desk = (runtime.node.as_str().to_owned(), "hide:desk".to_owned());

    let page = session_view(
        &mut runtime,
        &key,
        DisplayKind::Browser,
        "https://example.com/",
    );
    open_output_named(&mut runtime, &key, &page, "follow:page");
    let receipt = open_receipt(&runtime, "follow:page").expect("the page's receipt");
    assert!(receipt.ok);
    assert_eq!(
        (receipt.device_id, receipt.path, receipt.display_id),
        (
            Some(desk.0.clone()),
            Some(desk.1.clone()),
            Some(desk_front(&runtime))
        ),
        "the page Desk's desk shows in front"
    );

    let plan = directory.join("plan.md");
    std::fs::write(&plan, "plan\n").expect("fixture");
    let file = session_view(
        &mut runtime,
        &key,
        DisplayKind::File,
        &plan.to_string_lossy(),
    );
    open_output_named(&mut runtime, &key, &file, "follow:file");
    let receipt = open_receipt(&runtime, "follow:file").expect("the file's receipt");
    assert!(receipt.ok);
    let front = desk_front(&runtime);
    assert_eq!(receipt.display_id, Some(front.clone()));
    let shown = runtime
        .desk_views()
        .unwrap()
        .display(&front)
        .expect("the front display");
    assert_eq!(
        (shown.kind, shown.path.as_str()),
        (DisplayKind::File, plan.to_string_lossy().as_ref())
    );

    // An open without a name writes no receipt; a refused one says it was refused.
    let before = runtime.snapshot.status.browser_opens.len();
    let other = session_view(
        &mut runtime,
        &key,
        DisplayKind::Browser,
        "https://example.com/other",
    );
    open_output(&mut runtime, &key, &other);
    assert_eq!(runtime.snapshot.status.browser_opens.len(), before);
    let shot = directory
        .with_file_name("own-desk-outside-receipt")
        .join("shot.png");
    let outside = session_view(
        &mut runtime,
        &key,
        DisplayKind::External,
        &shot.to_string_lossy(),
    );
    open_output_named(&mut runtime, &key, &outside, "follow:outside");
    let refused = open_receipt(&runtime, "follow:outside").expect("the refusal's receipt");
    assert_eq!((refused.ok, refused.display_id), (false, None));
}

// A desk per Hide Bot thread (operator decision 2026-12-04): each thread has
// its own desk and the room one of its own; the core keeps one desk in
// front, which the window names (`desk_front`) and an open in a thread
// brings forward, and only that desk is the snapshot's `desk_view`.

fn show_desk(runtime: &mut Runtime, thread: Option<u64>) {
    runtime.dispatch_json(&explorer_event(
        "desk_front",
        serde_json::json!({"bot": "hide", "thread": thread}),
    ));
}

fn desk_paths(runtime: &mut Runtime) -> Vec<String> {
    desk_views(runtime)
        .into_iter()
        .map(|display| display.path)
        .collect()
}

fn desk_in_front(runtime: &Runtime) -> (Option<u64>, String, u64) {
    let view = runtime.snapshot.desk_view.as_ref().expect("Desk's desk");
    (view.thread, view.path.clone(), view.opened)
}

fn write(path: &Path) -> String {
    std::fs::write(path, "text\n").expect("fixture");
    path.to_string_lossy().into_owned()
}

#[test]
fn each_thread_opens_on_its_own_desk_and_only_the_desk_in_front_is_published() {
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("thread-desks-own");
    let first = runtime.test_thread();
    let second = runtime.test_new_thread();
    let plan = other.join("plan.md");
    let notes = other.join("notes.md");
    let (plan_path, notes_path) = (write(&plan), write(&notes));

    let thread = |thread: u64| serde_json::json!({"thread": thread});
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &plan,
        thread(first),
    );
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &notes,
        thread(second),
    );

    assert_eq!(runtime.snapshot.status.last_error, None);
    assert_eq!(
        desk_paths(&mut runtime),
        std::slice::from_ref(&notes_path),
        "the open's thread is in front"
    );
    assert_eq!(
        desk_in_front(&runtime),
        (Some(second), format!("hide:desk/thread/{second}"), 0)
    );
    show_desk(&mut runtime, Some(first));
    assert_eq!(
        desk_paths(&mut runtime),
        std::slice::from_ref(&plan_path),
        "each thread its own tabs"
    );
    show_desk(&mut runtime, None);
    assert!(
        desk_paths(&mut runtime).is_empty(),
        "the room's desk holds neither"
    );
    assert_eq!(desk_in_front(&runtime), (None, "hide:desk".to_owned(), 0));

    // Every desk holds its documents, and the documents section carries the
    // front desk's alone.
    let plan_tab = open_tab(&runtime, &plan).expect("its document");
    let notes_tab = open_tab(&runtime, &notes).expect("its document");
    assert!(runtime.desk_holds_tab(&plan_tab) && runtime.desk_holds_tab(&notes_tab));
    show_desk(&mut runtime, Some(first));
    assert!(runtime.visible_view_documents().contains(&plan_tab));
    assert!(!runtime.visible_view_documents().contains(&notes_tab));

    // A thread that is not there has no desk to bring in front.
    show_desk(&mut runtime, Some(second + 100));
    assert_eq!(desk_in_front(&runtime).0, Some(first));
}

#[test]
fn a_seats_open_lands_on_its_threads_desk_and_shows_only_where_that_thread_is_in_front() {
    let (mut runtime, other, _) = desk_runtime_with_other("thread-desks-seat");
    let seat = runtime.test_thread();
    let elsewhere = runtime.test_new_thread();
    let file = other.join("plan.md");
    let path = write(&file);
    show_desk(&mut runtime, Some(elsewhere));

    agent_open(&mut runtime, "r-1", &file).expect("Desk opens a file of a project");

    assert!(
        desk_paths(&mut runtime).is_empty(),
        "another thread's desk takes nothing"
    );
    assert_eq!(desk_in_front(&runtime).2, 0, "nothing moves there");
    show_desk(&mut runtime, Some(seat));
    assert_eq!(desk_paths(&mut runtime), std::slice::from_ref(&path));
    assert!(
        desk_in_front(&runtime).2 > 0,
        "the seat's thread's desk counts the open"
    );
    let layout = runtime.desk_views().expect("the seat's thread's desk");
    let active = layout.active_area().active.clone().expect("a tab in front");
    assert_eq!(
        layout.display(&active).map(|display| display.path.clone()),
        Some(path.clone()),
        "in front of its desk"
    );

    // With its thread in front, the next open moves the number a window
    // showing that thread unfolds its desk by, in front of that desk
    // (the operator's install 2026-12-04: a folded desk swallowed it).
    let before = desk_in_front(&runtime).2;
    let next = other.join("part3-lessons.md");
    let next_path = write(&next);
    agent_open(&mut runtime, "r-2", &next).expect("a second open");
    assert_eq!(desk_paths(&mut runtime), [path, next_path.clone()]);
    assert!(
        desk_in_front(&runtime).2 > before,
        "the open asks to show it"
    );
    let layout = runtime.desk_views().expect("the seat's thread's desk");
    let active = layout.active_area().active.clone().expect("a tab in front");
    assert_eq!(
        layout.display(&active).map(|display| display.path.clone()),
        Some(next_path)
    );
}

#[test]
fn past_sixteen_thread_desks_the_one_changed_longest_ago_goes_and_lets_its_document_go() {
    use crate::desk::MAX_THREAD_DESKS;
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("thread-desks-cap");
    let threads: Vec<u64> = (0..=MAX_THREAD_DESKS)
        .map(|_| runtime.test_new_thread())
        .collect();
    let files: Vec<PathBuf> = (0..threads.len())
        .map(|n| {
            let file = other.join(format!("t{n}.md"));
            write(&file);
            file
        })
        .collect();
    // The first thread's desk changed again, after the second's.
    for (thread, file) in threads.iter().zip(&files).take(2) {
        open_on_desk_as(
            &mut runtime,
            "workspace:other",
            &other_checkout,
            file,
            serde_json::json!({"thread": thread}),
        );
    }
    let again = other.join("again.md");
    write(&again);
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &again,
        serde_json::json!({"thread": threads[0]}),
    );
    for (thread, file) in threads.iter().zip(&files).skip(2) {
        open_on_desk_as(
            &mut runtime,
            "workspace:other",
            &other_checkout,
            file,
            serde_json::json!({"thread": thread}),
        );
    }

    let kept: Vec<u64> = runtime
        .desk_stored_for_test()
        .thread_views
        .iter()
        .map(|desk| desk.thread)
        .collect();
    assert_eq!(kept.len(), MAX_THREAD_DESKS);
    assert!(
        !kept.contains(&threads[1]),
        "the desk changed longest ago went"
    );
    assert!(kept.contains(&threads[0]), "one changed since stays");
    assert!(
        open_tab(&runtime, &files[1]).is_none(),
        "its document was let go"
    );
    assert!(open_tab(&runtime, &files[0]).is_some());
    show_desk(&mut runtime, Some(threads[1]));
    assert!(
        desk_paths(&mut runtime).is_empty(),
        "its thread comes back to an empty desk"
    );
}

#[test]
fn past_sixteen_thread_desks_the_one_in_front_stays_however_long_ago_it_changed() {
    use crate::desk::MAX_THREAD_DESKS;
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("thread-desks-cap-front");
    let seat = runtime.test_thread();
    let threads: Vec<u64> = (0..MAX_THREAD_DESKS)
        .map(|_| runtime.test_new_thread())
        .collect();
    for (n, thread) in threads.iter().enumerate() {
        let file = other.join(format!("t{n}.md"));
        write(&file);
        open_on_desk_as(
            &mut runtime,
            "workspace:other",
            &other_checkout,
            &file,
            serde_json::json!({"thread": thread}),
        );
    }
    // The operator goes back to the desk changed longest ago, and the seat's
    // thread, behind it, makes a seventeenth desk.
    show_desk(&mut runtime, Some(threads[0]));
    let file = other.join("seat.md");
    write(&file);
    agent_open(&mut runtime, "r-cap", &file).expect("the seat opens on its thread's desk");

    let kept: Vec<u64> = runtime
        .desk_stored_for_test()
        .thread_views
        .iter()
        .map(|desk| desk.thread)
        .collect();
    assert_eq!(kept.len(), MAX_THREAD_DESKS);
    assert!(kept.contains(&threads[0]), "the desk in front stays");
    assert!(kept.contains(&seat), "the new desk stays");
    assert!(
        !kept.contains(&threads[1]),
        "the one changed longest ago behind it goes"
    );
    assert_eq!(desk_in_front(&runtime).0, Some(threads[0]));
}

#[test]
fn a_threads_desk_reads_its_document_back_when_its_thread_comes_in_front_after_a_restart() {
    let (mut runtime, checkout_id, directory) = desk_runtime("thread-desk-restart");
    let thread = runtime.test_new_thread();
    let file = directory.join("notes.md");
    open_on_desk_as(
        &mut runtime,
        "workspace:order",
        &checkout_id,
        &file,
        serde_json::json!({"thread": thread}),
    );
    let bytes = crate::desk::encode_for_test(runtime.desk_stored_for_test());

    // A second runtime over the same checkout, Desk's store read from the
    // file and the same thread line there, as a start reads them.
    let (second, _) = tab_order_runtime(&directory.to_string_lossy());
    let mut second = with_new_views(second, "thread-desk-restart-second");
    second.read_desk_store_for_test(
        crate::desk::decode_for_test(&bytes).expect("the saved store reads"),
    );
    let mut made = 0;
    while made < thread {
        made = second.test_new_thread();
    }
    assert_eq!(made, thread);
    second.start_test_desk();
    assert!(
        desk_views(&mut second).is_empty(),
        "the room's desk is in front at launch"
    );

    show_desk(&mut second, Some(thread));
    let views = desk_views(&mut second);
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].path, file.to_string_lossy());
    assert_eq!(views[0].state, crate::model::ViewDisplayState::Open);
    assert!(
        open_tab(&second, &file).is_some(),
        "its document was read back"
    );
}

/// With no screen attached a bot's open lands behind the tab in front of its
/// thread's desk and asks for nothing to unfold, so the next window finds the
/// desk as it was left with one more tab to look at; an outside file it opens
/// is an agent's own, which hided may read for a phone.
#[test]
fn a_bots_open_with_no_screen_attached_leaves_its_desk_as_it_was() {
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-no-screen");
    let plan = other.join("plan.md");
    write(&plan);
    let front = agent_open(&mut runtime, "r-1", &plan).expect("an open with a window");
    let front_tab = desk_front(&runtime);
    let counted = desk_in_front(&runtime).2;
    assert_eq!(front.context, desk_context());

    runtime.ui_attached = false;
    let next = other.join("next.md");
    write(&next);
    agent_open(&mut runtime, "r-2", &next).expect("an open with none");
    let grant = "0123456789abcdef0123456789abcdef";
    let page = desk_action(
        &mut runtime,
        "r-3",
        Action::OpenExternal {
            grant: grant.to_owned(),
            name: "mockup.html".to_owned(),
            kind: crate::view_layout::ExternalKind::Html,
        },
    )
    .expect("an outside file with none");

    runtime.ui_attached = true;
    assert_eq!(desk_front(&runtime), front_tab, "the tab in front stays");
    assert_eq!(desk_in_front(&runtime).2, counted, "nothing asks to unfold");
    let layout = runtime.desk_views().expect("Desk's desk");
    assert_eq!(layout.display_count(), 3);
    let desk = runtime.front_desk_key();
    assert!(unseen(&runtime, &desk, &page.view_id));
    assert_eq!(runtime.outside_grants().get(grant), Some(&true));
    // The phone's 볼 것 of the thread names it as the bot's own open.
    runtime.compose_desk_jobs();
    runtime.compose_desk_threads();
    let thread = runtime.test_thread();
    let looks = runtime.thread_looks(thread).expect("its thread");
    assert!(
        looks.views.iter().any(|view| view.unseen
            && view
                .external
                .as_ref()
                .is_some_and(|file| file.grant == grant && file.agent_opened)),
        "{looks:?}"
    );
}

/// A window naming a desk starts its count of opens there again
/// (`in_front_since`): an open made after the window came to a thread shows
/// that thread's desk even when the window's first sight of it already
/// holds the open, and an open made before does not.
#[test]
fn a_desk_counts_the_opens_made_since_a_window_last_named_it() {
    let (mut runtime, other, _) = desk_runtime_with_other("thread-desks-since");
    let seat = runtime.test_thread();
    let elsewhere = runtime.test_new_thread();
    let since = |runtime: &mut Runtime| {
        runtime.sync_workspace_view();
        let view = runtime.snapshot.desk_view.as_ref().expect("Desk's desk");
        (view.thread, view.opened, view.in_front_since)
    };
    let behind = other.join("behind.md");
    write(&behind);
    show_desk(&mut runtime, Some(elsewhere));
    agent_open(&mut runtime, "r-behind", &behind).expect("an open behind");

    show_desk(&mut runtime, Some(seat));
    let (_, opened, came) = since(&mut runtime);
    assert!(opened <= came, "an open made behind is not one since");

    let after = other.join("after.md");
    write(&after);
    agent_open(&mut runtime, "r-after", &after).expect("an open in front");
    let (thread, opened, still) = since(&mut runtime);
    assert_eq!(thread, Some(seat));
    assert_eq!(still, came, "an open does not move it");
    assert!(opened > came, "an open made since it came in front");

    // A window naming the desk already in front starts the count again.
    show_desk(&mut runtime, Some(seat));
    assert_eq!(since(&mut runtime).2, opened);
}

/// A View of an HTML file an agent opened as a file, Desk's own agent's on
/// its thread's desk (its `hide file open` is the only open it has) or a session's
/// in its checkout, opens from its row (a `뷰 N` row, a file of 개요) as the
/// page a terminal's click on the file opens (operator decision 2026-12-02):
/// a page of Desk's at the file's `file:` address, loading from the file's
/// checkout, in front and named by the open's receipt. The View pressed stays
/// where it is and is seen, and a second press brings the same page forward.
#[test]
fn a_view_of_an_html_file_opens_from_its_row_as_its_page_whoever_opened_it() {
    use crate::view_layout::DisplayKind;
    let (mut runtime, other, _) = desk_runtime_with_other("own-desk-html-view");
    let deck = other.join("1-4 덱.html");
    std::fs::write(&deck, "<title>덱</title>\n").expect("fixture");
    let url = hide_platform::path::to_file_url(&deck.to_string_lossy(), "");
    let node = runtime.node.as_str().to_owned();
    // The seat's thread's desk, which the fixture keeps in front.
    let desk = runtime.front_desk_key();
    let pages = |runtime: &Runtime| -> Vec<(String, Option<String>, Option<String>)> {
        runtime
            .desk_views()
            .expect("Desk's desk")
            .displays()
            .filter(|display| display.kind == DisplayKind::Browser)
            .map(|display| {
                (
                    display.id.clone(),
                    display.url.clone(),
                    display.origin.as_ref().map(|origin| origin.path.clone()),
                )
            })
            .collect()
    };

    agent_open(&mut runtime, "r-1", &deck).expect("Desk's agent opens the deck");
    let bots = desk_views(&mut runtime)[0].id.clone();
    assert!(
        unseen(&runtime, &desk, &bots),
        "the bot's View waits to be looked at"
    );

    open_output_named(&mut runtime, &desk, &bots, "follow:bot");
    assert_eq!(runtime.snapshot.status.last_error, None);
    let opened = pages(&runtime);
    assert_eq!(
        opened
            .iter()
            .map(|(_, url, origin)| (url.clone(), origin.clone()))
            .collect::<Vec<_>>(),
        [(
            Some(url.clone()),
            Some(other.to_string_lossy().into_owned())
        )],
        "one page at the deck's address, loading from its checkout"
    );
    let page = opened[0].0.clone();
    assert_eq!(desk_front(&runtime), page, "the page is in front");
    let receipt = open_receipt(&runtime, "follow:bot").expect("its receipt");
    assert!(receipt.ok);
    assert_eq!(receipt.display_id.as_deref(), Some(page.as_str()));
    assert!(
        runtime.desk_views().unwrap().display(&bots).is_some(),
        "the bot's View stays where it is"
    );
    assert!(!unseen(&runtime, &desk, &bots), "and is seen");

    // A session's View of the same file, in its checkout, opens the same page.
    let key = (node, other.to_string_lossy().into_owned());
    let session = session_view(
        &mut runtime,
        &key,
        DisplayKind::File,
        &deck.to_string_lossy(),
    );
    open_output_named(&mut runtime, &key, &session, "follow:session");
    assert_eq!(pages(&runtime).len(), 1, "no second page");
    let receipt = open_receipt(&runtime, "follow:session").expect("its receipt");
    assert_eq!(receipt.display_id.as_deref(), Some(page.as_str()));
    assert_eq!(desk_front(&runtime), page);
    assert!(
        !unseen(&runtime, &key, &session),
        "the session's View is seen"
    );
}

/// A View of an HTML file whose last read could not read it opens from its
/// row as any file's View does, its tab saying why, rather than as a page
/// that cannot load.
#[cfg(unix)]
#[test]
fn a_view_of_an_html_file_desk_could_not_read_opens_from_its_row_as_its_tab_saying_why() {
    use crate::view_layout::DisplayKind;
    use std::os::unix::fs::PermissionsExt;
    let (mut runtime, other, other_checkout) = desk_runtime_with_other("own-desk-html-locked");
    let deck = other.join("locked.html");
    std::fs::write(&deck, "<title>덱</title>\n").expect("fixture");
    std::fs::set_permissions(&deck, std::fs::Permissions::from_mode(0o000)).expect("lock");
    // A mode bit locks a file only for an account that is not root.
    if std::fs::read(&deck).is_ok() {
        return;
    }
    // Its source, as the Explorer's Open source opens it: any other open of
    // an HTML file is its page.
    open_on_desk_as(
        &mut runtime,
        "workspace:other",
        &other_checkout,
        &deck,
        serde_json::json!({"source": true}),
    );
    let view = desk_views(&mut runtime)[0].id.clone();
    // The room's desk, which an open outside any thread brings in front.
    let desk = runtime.front_desk_key();

    open_output_named(&mut runtime, &desk, &view, "follow:locked");

    assert!(
        runtime
            .desk_views()
            .unwrap()
            .displays()
            .all(|display| display.kind != DisplayKind::Browser),
        "no page opens"
    );
    assert_eq!(desk_front(&runtime), view, "its tab is in front");
    let receipt = open_receipt(&runtime, "follow:locked").expect("its receipt");
    assert_eq!(receipt.display_id.as_deref(), Some(view.as_str()));
    std::fs::set_permissions(&deck, std::fs::Permissions::from_mode(0o644)).expect("unlock");
}
