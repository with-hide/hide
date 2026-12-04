use super::workspace_view::with_new_views;
use super::*;
use crate::model::{ViewDisplaySnapshot, ViewNodeSnapshot};
use crate::view_layout::DisplayKind;
use crate::workspace_control::Action;

// An HTML file of a checkout has one View, its page or its source (operator
// decision 2026-12-04): every open shows its page, an open that asks for its
// source shows its text, and the View's switch turns the one tab between the
// two in place. Each test reads the tree the snapshot publishes.

fn html_runtime(name: &str) -> (Runtime, String, PathBuf) {
    let (runtime, checkout_id, directory) = strip_checkout(name);
    std::fs::write(directory.join("index.html"), "<title>목업</title>\n").expect("fixture");
    (with_new_views(runtime, name), checkout_id, directory)
}

fn open(runtime: &mut Runtime, checkout_id: &str, path: &Path, source: bool) {
    runtime.dispatch_json(&explorer_event(
        "file_open",
        serde_json::json!({
            "path": path.to_string_lossy(),
            "workspace_id": "workspace:order",
            "checkout_id": checkout_id,
            "source": source,
        }),
    ));
}

fn show_as(runtime: &mut Runtime, display_id: &str, form: &str) {
    runtime.sync_workspace_view();
    let view = runtime
        .snapshot
        .workspace_view
        .clone()
        .expect("a front Workspace");
    runtime.dispatch_json(&explorer_event(
        "view_show_as",
        serde_json::json!({
            "workspace": {"device_id": view.device_id, "path": view.path},
            "display_id": display_id,
            "form": form,
        }),
    ));
}

/// Every display of the front Workspace's tree.
fn shown(runtime: &mut Runtime) -> Vec<ViewDisplaySnapshot> {
    runtime.sync_workspace_view();
    let view = runtime
        .snapshot
        .workspace_view
        .clone()
        .expect("a front Workspace");
    let mut found = Vec::new();
    let mut nodes = vec![view.layout.root];
    while let Some(node) = nodes.pop() {
        match node {
            ViewNodeSnapshot::Area(area) => found.extend(area.displays),
            ViewNodeSnapshot::Split(split) => nodes.extend([*split.second, *split.first]),
        }
    }
    found
}

/// The one View of the tree, as (id, kind, path, url).
fn the_view(runtime: &mut Runtime) -> (String, DisplayKind, String, Option<String>) {
    let displays = shown(runtime);
    assert_eq!(displays.len(), 1, "one tab for the file: {displays:?}");
    let display = &displays[0];
    (
        display.id.clone(),
        display.kind,
        display.path.clone(),
        display.url.clone(),
    )
}

fn document_open(runtime: &Runtime, path: &Path) -> bool {
    let path = path.to_string_lossy();
    runtime
        .snapshot
        .editor
        .tabs
        .iter()
        .any(|tab| tab.path == path)
}

#[test]
fn an_html_file_opens_as_its_page_and_its_switch_turns_the_one_tab_between_page_and_source() {
    let (mut runtime, checkout_id, directory) = html_runtime("html-one-tab");
    let file = directory.join("index.html");
    let page = hide_platform::path::to_file_url(&file.to_string_lossy(), "");

    open(&mut runtime, &checkout_id, &file, false);
    assert_eq!(runtime.snapshot.status.last_error, None);
    let (id, kind, _, url) = the_view(&mut runtime);
    assert_eq!(
        (kind, url.as_deref()),
        (DisplayKind::Browser, Some(page.as_str()))
    );
    assert!(!document_open(&runtime, &file), "a page reads no document");

    show_as(&mut runtime, &id, "source");
    assert_eq!(runtime.snapshot.status.last_error, None);
    let (same, kind, path, url) = the_view(&mut runtime);
    assert_eq!(same, id, "the same tab, in place");
    assert_eq!(
        (kind, path.as_str(), url),
        (DisplayKind::File, &*file.to_string_lossy(), None)
    );
    assert!(document_open(&runtime, &file));

    show_as(&mut runtime, &id, "page");
    assert_eq!(runtime.snapshot.status.last_error, None);
    let (same, kind, _, url) = the_view(&mut runtime);
    assert_eq!(same, id);
    assert_eq!(
        (kind, url.as_deref()),
        (DisplayKind::Browser, Some(page.as_str()))
    );
    assert!(
        !document_open(&runtime, &file),
        "its document left with its source"
    );

    // An open of either form turns the tab the file has, never a second one.
    open(&mut runtime, &checkout_id, &file, true);
    let (same, kind, ..) = the_view(&mut runtime);
    assert_eq!((same.as_str(), kind), (id.as_str(), DisplayKind::File));
    open(&mut runtime, &checkout_id, &file, false);
    let (same, kind, ..) = the_view(&mut runtime);
    assert_eq!((same.as_str(), kind), (id.as_str(), DisplayKind::Browser));
}

#[test]
fn a_source_with_unsaved_work_does_not_turn_into_its_page() {
    let (mut runtime, checkout_id, directory) = html_runtime("html-unsaved");
    let file = directory.join("index.html");
    open(&mut runtime, &checkout_id, &file, true);
    let (id, kind, ..) = the_view(&mut runtime);
    assert_eq!(kind, DisplayKind::File);
    let tab = runtime
        .snapshot
        .editor
        .tabs
        .iter()
        .find(|tab| tab.path == file.to_string_lossy())
        .expect("its document")
        .id
        .clone();
    runtime.dispatch_json(&explorer_event(
        "file_draft",
        serde_json::json!({"tab_id": tab, "contents_utf8": "<title>draft</title>\n"}),
    ));

    show_as(&mut runtime, &id, "page");
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("view.source_unsaved")
    );
    let (same, kind, ..) = the_view(&mut runtime);
    assert_eq!((same.as_str(), kind), (id.as_str(), DisplayKind::File));
    assert!(document_open(&runtime, &file), "the draft stays");
}

#[test]
fn any_other_file_opens_as_its_document_and_the_switch_refuses_it() {
    let (mut runtime, checkout_id, directory) = html_runtime("html-other");
    let notes = directory.join("notes.md");
    open(&mut runtime, &checkout_id, &notes, false);
    let (id, kind, ..) = the_view(&mut runtime);
    assert_eq!(kind, DisplayKind::File);
    show_as(&mut runtime, &id, "page");
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("view.not_html")
    );
    assert_eq!(the_view(&mut runtime).1, DisplayKind::File);
}

#[test]
fn an_agents_file_open_of_an_html_file_is_its_page_unless_it_asks_for_its_source() {
    let open = |path: &str, source: bool| {
        Action::OpenFile {
            path: path.to_owned(),
            source,
        }
        .opened()
    };
    assert_eq!(
        open("/repo/목업 1.HTML", false),
        Action::OpenBrowser {
            url: hide_platform::path::to_file_url("/repo/목업 1.HTML", ""),
            area_id: None,
            new_target: false,
        }
    );
    for (path, source) in [
        ("/repo/a.html", true),
        ("/repo/a.md", false),
        ("/repo/a.htmlx", false),
    ] {
        assert_eq!(
            open(path, source),
            Action::OpenFile {
                path: path.to_owned(),
                source,
            },
            "{path}"
        );
    }
}
