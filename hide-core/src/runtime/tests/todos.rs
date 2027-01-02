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

fn rows(tasks: &[crate::tasks::TaskSnapshot]) -> Vec<(&str, Option<TodoColumn>)> {
    tasks
        .iter()
        .map(|task| (task.title.as_str(), task.column))
        .collect()
}

fn notes(runtime: &Runtime) -> Vec<(&str, Option<TodoColumn>)> {
    rows(&runtime.snapshot.navigator.workspaces[0].tasks.tasks)
}

fn own(runtime: &Runtime) -> Vec<(&str, Option<TodoColumn>)> {
    rows(&runtime.snapshot.navigator.own_todos)
}

/// E1, T1: while the board is off no to-do names a column and none of no
/// project is published; turned on, the memos kept before stand in 할 일 as
/// they are, and turning it off again loses nothing.
#[test]
fn the_board_shows_the_memos_kept_before_it_and_nothing_while_it_is_off() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    with_memo(&file);
    let mut runtime = board_runtime(&file);
    send(
        &mut runtime,
        "backlog_add",
        serde_json::json!({"intent": "a", "workspace_id": "", "title": "Book the dentist"}),
    );
    assert_eq!(notes(&runtime), [("Old memo", None)]);
    assert!(own(&runtime).is_empty());

    assert!(send(
        &mut runtime,
        "task_board_set",
        serde_json::json!({"on": true})
    ));
    assert_eq!(notes(&runtime), [("Old memo", Some(TodoColumn::Todo))]);
    assert_eq!(
        own(&runtime),
        [("Book the dentist", Some(TodoColumn::Todo))]
    );
    assert!(
        persistence::load(&runtime.state_path).0.task_board,
        "the switch is kept"
    );
    assert!(!send(
        &mut runtime,
        "task_board_set",
        serde_json::json!({"on": true})
    ));

    send(
        &mut runtime,
        "task_board_set",
        serde_json::json!({"on": false}),
    );
    assert_eq!(notes(&runtime), [("Old memo", None)]);
    assert!(own(&runtime).is_empty());
    let store = crate::local_issues::load(&file).unwrap();
    assert_eq!(store.issue(None, "", 1).unwrap().title, "Book the dentist");
}

/// T3, T4, T5: a to-do of no project is edited part by part, ended and
/// brought back, and a core started again on its file shows it as it was.
#[test]
fn a_to_do_of_no_project_is_edited_ended_and_brought_back_across_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    let mut runtime = board_runtime(&file);
    send(
        &mut runtime,
        "task_board_set",
        serde_json::json!({"on": true}),
    );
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
            ("Second", Some(TodoColumn::Todo)),
            ("First", Some(TodoColumn::Todo))
        ],
        "the newest stands first"
    );
    let key = runtime.snapshot.navigator.own_todos[1].key.clone();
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
        own(&runtime)[1],
        ("First", Some(TodoColumn::EndedToday)),
        "ended, it leaves 할 일"
    );

    let mut runtime = board_runtime(&file);
    send(
        &mut runtime,
        "task_board_set",
        serde_json::json!({"on": true}),
    );
    assert_eq!(own(&runtime)[1], ("First", Some(TodoColumn::EndedToday)));
    send(
        &mut runtime,
        "issue_set_open",
        serde_json::json!({"workspace_id": "", "task_key": key, "open": true}),
    );
    assert_eq!(own(&runtime)[1], ("First", Some(TodoColumn::Todo)));
    send(
        &mut runtime,
        "issue_detail_request",
        serde_json::json!({"workspace_id": "", "task_key": key}),
    );
    assert_eq!(detail(&runtime), written);
}

/// B3: what ended stands in 오늘 끝남 until this machine's midnight, and then
/// among the past, with no press and no restart.
#[test]
fn what_ended_today_is_past_once_the_day_turns() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    with_memo(&file);
    let mut runtime = board_runtime(&file);
    send(
        &mut runtime,
        "task_board_set",
        serde_json::json!({"on": true}),
    );
    send(
        &mut runtime,
        "issue_set_open",
        serde_json::json!({"workspace_id": "n", "task_key": "local:/notes#1", "open": false}),
    );
    assert_eq!(
        notes(&runtime),
        [("Old memo", Some(TodoColumn::EndedToday))]
    );
    let now = unix_milliseconds();
    runtime.tick_work_clock(now + 2 * DAY_MS);
    assert_eq!(notes(&runtime), [("Old memo", Some(TodoColumn::Past))]);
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
