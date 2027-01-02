//! The operator's to-dos on the task board (`runtime/todos.rs`).

use super::*;
use crate::tasks::TodoColumn;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

fn send(runtime: &mut Runtime, kind: &str, payload: serde_json::Value) -> bool {
    runtime.dispatch_json(
        &serde_json::to_vec(
            &serde_json::json!({"schema_version": SCHEMA_VERSION, "kind": kind, "payload": payload}),
        )
        .unwrap(),
    )
}

/// A core with one folder project `/notes` (workspace `n`), which holds one
/// memo from before to-dos, its store read from and written to `file`.
fn board_runtime(file: &std::path::Path) -> Runtime {
    let mut runtime = runtime();
    runtime.snapshot.navigator.workspaces = vec![workspace(
        "n",
        "Notes",
        "/notes",
        vec![checkout("n", "d", "/notes", None)],
    )];
    runtime.local_issues = crate::local_issues::load(file);
    runtime.local_issues_path = Some(file.to_path_buf());
    runtime
}

fn with_memo(file: &std::path::Path) {
    std::fs::write(
        file,
        r#"{"version":1,"projects":{"/notes":{"next_number":2,"issues":[{"number":1,"title":"Old memo","body":"Kept words","open":true,"created_at_unix_ms":1,"updated_at_unix_ms":1}]}}}"#,
    )
    .unwrap();
}

/// The board's to-dos of the project at `path`, as it stands them.
fn of<'a>(runtime: &'a Runtime, path: &str) -> Vec<(&'a str, TodoColumn)> {
    board(runtime)
        .into_iter()
        .filter(|(of, ..)| *of == path)
        .map(|(_, title, column)| (title, column))
        .collect()
}

/// Every to-do on the board: its project's folder, its title and its column.
fn board(runtime: &Runtime) -> Vec<(&str, &str, TodoColumn)> {
    let board = runtime.snapshot.navigator.task_board.as_ref();
    board
        .expect("the board is on")
        .todos
        .iter()
        .map(|todo| (todo.project_path.as_str(), todo.title.as_str(), todo.column))
        .collect()
}

fn notes(runtime: &Runtime) -> Vec<(&str, TodoColumn)> {
    of(runtime, "/notes")
}

fn own(runtime: &Runtime) -> Vec<(&str, TodoColumn)> {
    of(runtime, "")
}

fn switch(runtime: &mut Runtime, on: bool) -> bool {
    send(runtime, "task_board_set", serde_json::json!({ "on": on }))
}

/// E1, T1: while the board is off nothing of it is published and no to-do of
/// no project is made; turned on, the memos kept before stand in 할 일 as
/// they are, and turning it off again loses nothing.
#[test]
fn the_board_shows_the_memos_kept_before_it_and_nothing_while_it_is_off() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    with_memo(&file);
    let mut runtime = board_runtime(&file);
    let add = |runtime: &mut Runtime, intent: &str| {
        send(
            runtime,
            "backlog_add",
            serde_json::json!({"intent": intent, "workspace_id": "", "title": "Book the dentist"}),
        );
        let store = crate::local_issues::load(&file).unwrap();
        store
            .issue(None, "", 1)
            .map(|issue| issue.title.clone())
    };
    assert_eq!(runtime.snapshot.navigator.task_board, None);
    assert_eq!(add(&mut runtime, "a"), None, "the core refuses it");

    assert!(switch(&mut runtime, true));
    assert_eq!(notes(&runtime), [("Old memo", TodoColumn::Todo)]);
    assert!(
        persistence::load(&runtime.state_path).0.task_board,
        "the switch is kept"
    );
    assert!(!switch(&mut runtime, true));
    assert_eq!(add(&mut runtime, "b").as_deref(), Some("Book the dentist"));
    assert_eq!(own(&runtime), [("Book the dentist", TodoColumn::Todo)]);

    switch(&mut runtime, false);
    assert_eq!(runtime.snapshot.navigator.task_board, None);
    switch(&mut runtime, true);
    assert_eq!(
        board(&runtime),
        [
            ("", "Book the dentist", TodoColumn::Todo),
            ("/notes", "Old memo", TodoColumn::Todo)
        ],
        "the newest stands first, whatever project it is of"
    );
}

/// A file that cannot be read says so, rather than reading as nothing to do,
/// and turning the board off takes that with it.
#[test]
fn a_store_that_cannot_be_read_is_said_on_the_board() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    std::fs::write(&file, "{not json").unwrap();
    let mut runtime = board_runtime(&file);
    switch(&mut runtime, true);
    let board = runtime.snapshot.navigator.task_board.clone().unwrap();
    assert!(board.unread && board.todos.is_empty());
    switch(&mut runtime, false);
    assert_eq!(runtime.snapshot.navigator.task_board, None);
}

/// T3, T4, T5: a to-do of no project is edited part by part, ended and
/// brought back, and a core started again on its file shows it as it was.
#[test]
fn a_to_do_of_no_project_is_edited_ended_and_brought_back_across_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    let mut runtime = board_runtime(&file);
    switch(&mut runtime, true);
    for (intent, title) in [("a", "First"), ("b", "Second")] {
        send(
            &mut runtime,
            "backlog_add",
            serde_json::json!({"intent": intent, "workspace_id": "", "title": title}),
        );
    }
    assert_eq!(
        own(&runtime),
        [
            ("Second", TodoColumn::Todo),
            ("First", TodoColumn::Todo)
        ],
        "the newest stands first"
    );
    let key = "local:#1".to_owned();
    assert!(send(
        &mut runtime,
        "issue_detail_request",
        serde_json::json!({"workspace_id": "", "task_key": key}),
    ));
    for (request, part) in [
        ("1", serde_json::json!({"work": "Pick three\nCheck two"})),
        ("2", serde_json::json!({"body": "Not the dark one"})),
        (
            "3",
            serde_json::json!({"criterion": {"kind": "said", "text": "All three fit"}}),
        ),
    ] {
        let mut payload =
            serde_json::json!({"request_id": request, "workspace_id": "", "task_key": key});
        payload
            .as_object_mut()
            .unwrap()
            .extend(part.as_object().unwrap().clone());
        assert!(send(&mut runtime, "local_issue_update", payload));
        let update = runtime.snapshot.issue_work.update.as_ref().unwrap();
        assert_eq!(
            (update.request_id.as_str(), update.failure.as_ref()),
            (request, None)
        );
    }
    let detail = |runtime: &Runtime| {
        let detail = runtime.snapshot.issue_work.detail.clone().unwrap();
        (detail.work, detail.body, detail.criterion)
    };
    let written = (
        Some("Pick three\nCheck two".to_owned()),
        Some("Not the dark one".to_owned()),
        Some(crate::local_issues::Criterion::Said {
            text: "All three fit".into(),
        }),
    );
    assert_eq!(
        detail(&runtime),
        written,
        "the open detail follows each edit"
    );

    send(
        &mut runtime,
        "issue_set_open",
        serde_json::json!({"workspace_id": "", "task_key": key, "open": false}),
    );
    assert_eq!(
        own(&runtime),
        [
            ("Second", TodoColumn::Todo),
            ("First", TodoColumn::EndedToday)
        ],
        "ended, it leaves 할 일"
    );

    let mut runtime = board_runtime(&file);
    switch(&mut runtime, true);
    assert_eq!(own(&runtime)[1], ("First", TodoColumn::EndedToday));
    send(
        &mut runtime,
        "issue_set_open",
        serde_json::json!({"workspace_id": "", "task_key": key, "open": true}),
    );
    assert_eq!(own(&runtime)[1], ("First", TodoColumn::Todo));
    send(
        &mut runtime,
        "issue_detail_request",
        serde_json::json!({"workspace_id": "", "task_key": key}),
    );
    assert_eq!(detail(&runtime), written);
}

/// An edit answers with its item's parts as they are kept, also when a window
/// read another item since, so the words just typed never leave their field.
#[test]
fn an_edit_answers_with_its_own_parts_when_another_item_was_read_since() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    with_memo(&file);
    let mut runtime = board_runtime(&file);
    switch(&mut runtime, true);
    send(
        &mut runtime,
        "backlog_add",
        serde_json::json!({"intent": "a", "workspace_id": "", "title": "First"}),
    );
    send(
        &mut runtime,
        "issue_detail_request",
        serde_json::json!({"workspace_id": "n", "task_key": "local:/notes#1"}),
    );
    send(
        &mut runtime,
        "local_issue_update",
        serde_json::json!({"request_id": "1", "workspace_id": "", "task_key": "local:#1", "work": "Call"}),
    );
    let detail = runtime.snapshot.issue_work.detail.as_ref().unwrap();
    assert_eq!(
        (
            detail.workspace_id.as_str(),
            detail.task_key.as_str(),
            detail.work.as_deref()
        ),
        ("", "local:#1", Some("Call"))
    );
    assert_eq!(detail.device_id, runtime.node.as_str());
}

/// A to-do its project has no room for says so in the store's own words.
#[test]
fn a_to_do_past_the_projects_cap_is_refused_with_why() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    let mut store = crate::local_issues::LocalIssueStore::default();
    let cap = crate::local_issues::ISSUES_PER_PROJECT;
    for at in 0..cap {
        store
            .create(None, "/notes", "Kept", "", at as u64)
            .unwrap();
    }
    crate::local_issues::save(&file, &store).unwrap();
    let mut runtime = board_runtime(&file);
    switch(&mut runtime, true);
    send(
        &mut runtime,
        "backlog_add",
        serde_json::json!({"intent": "a", "workspace_id": "n", "title": "One more"}),
    );
    let row = runtime.snapshot.issue_work.backlog.last().unwrap();
    assert_eq!(row.failure, Some(crate::model::BacklogFailure::Refused));
    assert_eq!(
        row.reason,
        Some(crate::model::CodedFailure {
            code: "local_issue.issues_full".into(),
            limit: Some(cap as u64)
        })
    );
    assert_eq!(notes(&runtime).len(), cap);
}

/// B3: what ended stands in 오늘 끝남 until this machine's midnight, and then
/// among the past, with no press and no restart.
#[test]
fn what_ended_today_is_past_once_the_day_turns() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    with_memo(&file);
    let mut runtime = board_runtime(&file);
    switch(&mut runtime, true);
    send(
        &mut runtime,
        "issue_set_open",
        serde_json::json!({"workspace_id": "n", "task_key": "local:/notes#1", "open": false}),
    );
    assert_eq!(
        notes(&runtime),
        [("Old memo", TodoColumn::EndedToday)]
    );
    let now = unix_milliseconds();
    runtime.tick_work_clock(now + 2 * DAY_MS);
    assert_eq!(notes(&runtime), [("Old memo", TodoColumn::Past)]);
}

/// A to-do of no project is only named by no project: a project's memo is
/// neither read, edited nor ended through it.
#[test]
fn a_project_s_memo_is_not_reached_as_one_of_no_project() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    with_memo(&file);
    let mut runtime = board_runtime(&file);
    assert!(!send(
        &mut runtime,
        "issue_detail_request",
        serde_json::json!({"workspace_id": "", "task_key": "local:/notes#1"}),
    ));
    send(
        &mut runtime,
        "local_issue_update",
        serde_json::json!({"request_id": "1", "workspace_id": "", "task_key": "local:/notes#1", "title": "Taken"}),
    );
    assert!(
        runtime
            .snapshot
            .issue_work
            .update
            .as_ref()
            .unwrap()
            .failure
            .is_some()
    );
    send(
        &mut runtime,
        "issue_set_open",
        serde_json::json!({"workspace_id": "", "task_key": "local:/notes#1", "open": false}),
    );
    let store = crate::local_issues::load(&file).unwrap();
    let memo = store.issue(None, "/notes", 1).unwrap();
    assert_eq!((memo.title.as_str(), memo.open), ("Old memo", true));
}
