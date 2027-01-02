//! A to-do handed to an agent (`runtime/todos.rs`, `runtime/todo_command.rs`):
//! where its card stands through every way a run ends or stops, and what the
//! commands do and refuse.

use serde_json::{Value, json};

use super::*;
use crate::local_issues::{Ender, Ending};
use crate::model::{PullRequestBadge, RequestPhase};
use crate::runtime::todos::LINE_LIMIT as LINE;
use crate::tasks::{TodoColumn, TodoWhy};
use crate::todos::{TodoCommand, TodoParts, TodoPlace};
use crate::workspace_control::Context;

const PANE: &str = "p1";

fn send(runtime: &mut Runtime, kind: &str, payload: Value) -> bool {
    runtime.dispatch_json(
        &serde_json::to_vec(
            &json!({"schema_version": SCHEMA_VERSION, "kind": kind, "payload": payload}),
        )
        .unwrap(),
    )
}

/// A core with the board on and one folder project `/shop` (workspace `s`,
/// panes `p1` and `p9`), its store read from `file`.
fn board(file: &std::path::Path) -> Runtime {
    let mut runtime = runtime();
    runtime.snapshot.navigator.workspaces = vec![workspace(
        "s",
        "shop",
        "/shop",
        vec![checkout("s", "main", "/shop", Some(pane(PANE, "/shop")))],
    )];
    runtime.snapshot.navigator.workspaces[0].checkouts[0].tabs[0]
        .panes
        .push(pane("p9", "/shop"));
    runtime.local_issues = crate::local_issues::load(file);
    runtime.local_issues_path = Some(file.to_path_buf());
    send(&mut runtime, "task_board_set", json!({"on": true}));
    runtime
}

/// The board with one to-do of `criterion`, which an agent in [`PANE`] was
/// handed and works on.
fn handed(criterion: Option<&str>) -> (Runtime, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let mut runtime = board(&folder.path().join("local-issues.json"));
    add(&mut runtime, "Change the photo", criterion);
    start(&mut runtime);
    (runtime, folder)
}

fn add(runtime: &mut Runtime, title: &str, criterion: Option<&str>) -> Value {
    run(
        runtime,
        "terminal",
        TodoCommand::Add {
            title: title.into(),
            place: Some(TodoPlace::Repo("/shop".into())),
            parts: TodoParts {
                criterion: criterion.map(str::to_owned),
                ..TodoParts::default()
            },
        },
    )
    .unwrap()
}

/// Begins the start that hands the to-do over; the task that carries it.
fn begin_start(runtime: &mut Runtime) -> u64 {
    let node = runtime.node.as_str().to_owned();
    let task = runtime
        .begin_task_operation(
            "agent_start",
            Some("/shop".into()),
            None,
            None,
            Some("claude".into()),
        )
        .unwrap();
    runtime.record_todo_run(
        task,
        Some(&node),
        Some("local:/shop#1"),
        Some("claude"),
        &Default::default(),
    );
    runtime.refresh_todos();
    assert_eq!(
        stands(runtime),
        (TodoColumn::Working, Some(TodoWhy::Starting))
    );
    task
}

/// Its pane is made.
fn make_pane(runtime: &mut Runtime, task: u64) {
    runtime.ingest_task_operation_result(
        task,
        Ok(crate::worktree_control::WorktreeTaskOutcome {
            path: "/shop".into(),
            pane_id: PANE.into(),
            created_tab_id: None,
            purpose_error: None,
            unconfirmed_purpose_token: None,
            issue_error: None,
            shell: crate::agent_start::ShellStart::Plain,
        }),
    );
}

/// Hands the to-do over as a start carries it: its task, its pane and its
/// agent, which begins to work.
fn start(runtime: &mut Runtime) {
    let task = begin_start(runtime);
    make_pane(runtime, task);
    assert_eq!(
        stands(runtime),
        (TodoColumn::Working, Some(TodoWhy::Starting)),
        "its pane is made, its agent not listed yet"
    );
    runtime.ingest_task_agent_result(
        task,
        crate::worktree_control::TaskAgentOutcome::Started(None),
    );
    agent(runtime, PANE, "idle", "one");
    runtime.snapshot.navigator.agents[0].turn.ended = Some(crate::model::TurnEnd::NeverRan);
    runtime.refresh_todos();
    assert_eq!(
        stands(runtime),
        (TodoColumn::Working, Some(TodoWhy::Starting)),
        "it is up and has not taken its first words yet"
    );
    agent(runtime, PANE, "working", "one");
    assert_eq!(stands(runtime), (TodoColumn::Working, None));
}

/// The engine lists one agent, in `pane`, in `status` on the conversation
/// `session`; its turn is the one it had unless a test gives it another.
fn agent(runtime: &mut Runtime, pane: &str, status: &str, session: &str) {
    let number = runtime
        .snapshot
        .navigator
        .agents
        .first()
        .map_or(0, |row| row.turn.number);
    let mut rows = project_agents(
        serde_json::from_value(json!({
            "agents": [{"pane_id": pane, "agent": "claude", "agent_status": status, "state_change_seq": 1}]
        }))
        .unwrap(),
    )
    .agents;
    rows[0].session_id = Some(session.to_owned());
    rows[0].turn.number = number;
    rows[0].last_activity = status.to_owned();
    runtime.snapshot.navigator.agents = rows;
    runtime.refresh_pane_read_state();
    runtime.refresh_todos();
}

/// The one to-do's column and why it stands there.
fn stands(runtime: &Runtime) -> (TodoColumn, Option<TodoWhy>) {
    let todos = &runtime
        .snapshot
        .navigator
        .task_board
        .as_ref()
        .unwrap()
        .todos;
    (todos[0].column, todos[0].why.clone())
}

fn group(runtime: &Runtime) -> &str {
    &runtime.snapshot.navigator.agents[0].group
}

/// A command from `caller`: a pane's id, or `terminal` for the operator's own.
fn run(runtime: &mut Runtime, caller: &str, command: TodoCommand) -> Result<Value, String> {
    let device = runtime.node.as_str().to_owned();
    let context = Context {
        device_id: device.clone(),
        workspace_id: "s".into(),
        checkout_id: "main".into(),
        checkout_path: "/shop".into(),
    };
    runtime
        .todo_command(&device, caller, &context, "r1".into(), command)
        .map(|(answer, _)| answer)
}

fn done(runtime: &mut Runtime, caller: &str) -> Result<Value, String> {
    run(
        runtime,
        caller,
        TodoCommand::Done {
            id: (caller != PANE).then(|| "shop:L-1".into()),
            because: Some("All three fit".into()),
        },
    )
}

fn edit(runtime: &mut Runtime, caller: &str, memo: &str) -> Result<Value, String> {
    run(
        runtime,
        caller,
        TodoCommand::Edit {
            id: "shop:L-1".into(),
            title: None,
            place: None,
            parts: TodoParts {
                memo: Some(memo.into()),
                ..TodoParts::default()
            },
        },
    )
}

fn ended(by: Ender, text: Option<&str>) -> (TodoColumn, Option<TodoWhy>) {
    (
        TodoColumn::EndedToday,
        Some(TodoWhy::Ended {
            by,
            text: text.map(str::to_owned),
        }),
    )
}

/// R7, R8: at rest the card stays the operator's turn, read or not, in every
/// list its agent's row is in; closed, it is back in 할 일 with its run kept;
/// and it follows the same conversation to whichever pane it goes on in.
#[test]
fn a_card_follows_its_agent_at_rest_closed_and_opened_again() {
    let (mut runtime, folder) = handed(Some("It fits"));
    agent(&mut runtime, PANE, "done", "one");
    assert_eq!(stands(&runtime), (TodoColumn::Turn, None));
    assert_eq!(group(&runtime), "needs_you");
    // With no summary of the turn the row says the agent's own last words.
    let facts = crate::request_view::RowFacts {
        replies: vec![crate::labels::facts::Reply {
            request_offset: 1,
            head: "Which of the three?\nThey differ little.".into(),
            bytes: 40,
            more: false,
            at_unix_ms: 1,
        }],
        ..Default::default()
    };
    runtime.snapshot.navigator.agents[0].row_facts = Some(facts);
    runtime.refresh_todos();
    let row = &runtime.snapshot.navigator.agents[0];
    assert_eq!(row.detail.as_deref(), Some("Which of the three?"));
    assert_eq!(row.state.session.line, row.detail);
    let rings = |runtime: &Runtime| runtime.snapshot.navigator.agents[0].state.ask_keys.clone();
    let rang = rings(&runtime);
    send(&mut runtime, "session_read", json!({"pane_id": PANE}));
    assert!(!runtime.snapshot.navigator.agents[0].unread);
    assert_eq!(rings(&runtime), rang, "read, so it does not ring again");
    assert_eq!(group(&runtime), "needs_you");
    assert_eq!(stands(&runtime), (TodoColumn::Turn, None));

    agent(&mut runtime, PANE, "working", "one");
    assert_eq!(stands(&runtime), (TodoColumn::Working, None));

    runtime.snapshot.navigator.agents.clear();
    runtime.refresh_todos();
    let closed = (TodoColumn::Todo, Some(TodoWhy::AgentClosed));
    assert_eq!(stands(&runtime), closed);

    agent(&mut runtime, PANE, "idle", "another");
    assert_eq!(
        stands(&runtime),
        closed,
        "an agent started by hand where it ended is not it"
    );
    assert_eq!(done(&mut runtime, PANE), Err("todo_none_yours".into()));
    assert_eq!(group(&runtime), "seen");

    agent(&mut runtime, "p9", "idle", "one");
    assert_eq!(stands(&runtime), (TodoColumn::Turn, None));

    // A core started again on the file finds it where it was.
    let mut again = board(&folder.path().join("local-issues.json"));
    assert_eq!(stands(&again), closed, "before its agents are read");
    agent(&mut again, "p9", "idle", "one");
    assert_eq!(stands(&again), (TodoColumn::Turn, None));
    let store = crate::local_issues::load(&folder.path().join("local-issues.json")).unwrap();
    assert_eq!(store.issue(None, "/shop", 1).unwrap().runs.len(), 1);
}

/// A core that starts again numbers every turn anew: an ended to-do's agent is
/// still its card alone, a word to look at still stands and does not ring
/// again, and only a turn that began since is other work.
#[test]
fn a_turn_numbered_again_is_no_other_turn() {
    let (mut runtime, _folder) = handed(Some("confirm"));
    let held = |runtime: &Runtime| {
        let board = runtime.snapshot.navigator.task_board.as_ref().unwrap();
        board.todos[0].pane_id.is_some()
    };
    let turn = |runtime: &mut Runtime, began: u64, number: u64| {
        let row = &mut runtime.snapshot.navigator.agents[0];
        row.last_prompt_at_unix_ms = Some(began);
        row.turn.number = number;
        runtime.refresh_todos();
    };
    let now = unix_milliseconds();
    agent(&mut runtime, PANE, "done", "one");
    turn(&mut runtime, now - 9, now - 9);
    done(&mut runtime, PANE).unwrap();
    let said = stands(&runtime);
    assert!(matches!(said.1, Some(TodoWhy::Said { .. })));
    let rang = runtime.snapshot.navigator.agents[0].state.ask_keys.clone();
    turn(&mut runtime, now - 9, now + 60_000);
    assert_eq!(stands(&runtime), said);
    assert_eq!(runtime.snapshot.navigator.agents[0].state.ask_keys, rang);

    done(&mut runtime, "terminal").unwrap();
    assert!(held(&runtime));
    turn(&mut runtime, now - 9, now + 120_000);
    assert!(held(&runtime));
    turn(&mut runtime, now + 120_000, now + 120_000);
    assert!(!held(&runtime), "it was given other work");
}

/// 치우기 on its agent's row puts the work away: the to-do is in 할 일, and the
/// agent's next turn has it again.
#[test]
fn an_agent_put_away_gives_its_to_do_back() {
    let (mut runtime, _folder) = handed(None);
    agent(&mut runtime, PANE, "idle", "one");
    assert!(runtime.resolve_session(PANE, crate::agent_state::sessions::ResolveSource::Operator));
    assert_eq!(stands(&runtime), (TodoColumn::Todo, None));
    agent(&mut runtime, PANE, "working", "one");
    assert_eq!(stands(&runtime), (TodoColumn::Working, None));

    agent(&mut runtime, PANE, "idle", "one");
    assert!(runtime.resolve_session(PANE, crate::agent_state::sessions::ResolveSource::Operator));
    send(
        &mut runtime,
        "todo_start",
        json!({"request_id": "again", "workspace_id": "s", "task_key": "local:/shop#1", "agent_kind": "claude", "worktree": false}),
    );
    let store = runtime.local_issues.as_ref().unwrap();
    assert_eq!(
        store.issue(None, "/shop", 1).unwrap().runs.len(),
        2,
        "nobody holds it, so another start is its own"
    );
}

/// `/clear` and a restart Hide makes keep the run: Hide's record of the agent
/// it started there follows it to another conversation.
#[test]
fn a_cleared_conversation_keeps_its_to_do() {
    let (mut runtime, _folder) = handed(None);
    runtime.record_pane_launch(
        PANE,
        "claude",
        "hide-claude-1",
        &Default::default(),
        None,
        Some("one"),
    );
    agent(&mut runtime, PANE, "idle", "two");
    runtime.snapshot.navigator.agents[0].started_name = Some("hide-claude-1".into());
    runtime.refresh_todos();
    assert_eq!(stands(&runtime), (TodoColumn::Turn, None));
    runtime.snapshot.ui_state.pane_launches.clear();
    runtime.refresh_todos();
    assert_eq!(
        stands(&runtime),
        (TodoColumn::Turn, None),
        "the new conversation is its own now"
    );
}

/// R5, R6: the agent's word ends a to-do whose criterion is a sentence and
/// brings one the operator checks to them; a merge's is never its to end, a
/// blank one it writes first, and what the operator wrote is never its to
/// change.
#[test]
fn what_an_agents_done_does_is_the_criterions() {
    let claude = || Ender::Agent {
        agent: "claude".into(),
    };
    let (mut runtime, _folder) = handed(Some("It fits"));
    assert_eq!(
        edit(&mut runtime, PANE, "mine"),
        Err("todo_operators_words".into())
    );
    assert_eq!(
        run(
            &mut runtime,
            PANE,
            TodoCommand::Criterion {
                line: "Easier".into()
            }
        ),
        Err("todo_criterion_written".into())
    );
    let nothing = TodoCommand::Done {
        id: None,
        because: None,
    };
    assert_eq!(
        run(&mut runtime, PANE, nothing.clone()),
        Err("todo_because_needed".into())
    );
    done(&mut runtime, PANE).unwrap();
    assert_eq!(stands(&runtime), ended(claude(), Some("All three fit")));
    assert_eq!(
        run(&mut runtime, PANE, nothing),
        Err("todo_none_yours".into())
    );

    let (mut runtime, _folder) = handed(Some("merge"));
    assert_eq!(done(&mut runtime, PANE), Err("todo_waits_for_merge".into()));

    let (mut runtime, _folder) = handed(None);
    assert_eq!(
        done(&mut runtime, PANE),
        Err("todo_criterion_needed".into())
    );
    let answer = run(
        &mut runtime,
        PANE,
        TodoCommand::Criterion {
            line: "It opens".into(),
        },
    )
    .unwrap();
    assert_eq!(answer["todo"]["criterion_by_agent"], true);
    assert_eq!(
        answer["todo"]["spec_changed"], false,
        "its own line is no change"
    );
    done(&mut runtime, PANE).unwrap();
    assert_eq!(stands(&runtime), ended(claude(), Some("All three fit")));

    let (mut runtime, _folder) = handed(Some("confirm"));
    done(&mut runtime, PANE).unwrap();
    let look = (
        TodoColumn::Turn,
        Some(TodoWhy::Said {
            text: "All three fit".into(),
        }),
    );
    assert_eq!(stands(&runtime), look, "while its turn still runs");
    assert_eq!(
        runtime.snapshot.navigator.agents[0].detail.as_deref(),
        Some("All three fit")
    );
    let rang = runtime.snapshot.navigator.agents[0].state.ask_keys.clone();
    agent(&mut runtime, PANE, "done", "one");
    assert_eq!(stands(&runtime), look);
    let row = &runtime.snapshot.navigator.agents[0];
    assert_eq!(
        row.state.ask_keys, rang,
        "one turn's word and its end ring once"
    );
    assert_eq!(row.state.session.line.as_deref(), Some("All three fit"));
    // The operator's words start another turn, which takes the word back.
    agent(&mut runtime, PANE, "working", "one");
    runtime.snapshot.navigator.agents[0].turn.number = unix_milliseconds() + 1;
    runtime.refresh_todos();
    assert_eq!(stands(&runtime), (TodoColumn::Working, None));
    done(&mut runtime, "terminal").unwrap();
    assert_eq!(
        stands(&runtime),
        ended(Ender::Operator, Some("All three fit"))
    );
}

/// C1, R5: an agent the to-do was not handed to ends and edits it when asked,
/// but not one that waits for the operator's own look.
#[test]
fn another_agent_changes_a_to_do_it_was_not_handed() {
    let folder = tempfile::tempdir().unwrap();
    let mut runtime = board(&folder.path().join("local-issues.json"));
    add(&mut runtime, "Change the photo", Some("confirm"));
    agent(&mut runtime, PANE, "working", "one");
    let ends = TodoCommand::Done {
        id: Some("shop:L-1".into()),
        because: Some("Seen".into()),
    };
    assert_eq!(
        run(&mut runtime, PANE, ends.clone()),
        Err("todo_operators_to_end".into())
    );
    edit(&mut runtime, PANE, "Not the dark one").unwrap();
    run(
        &mut runtime,
        PANE,
        TodoCommand::Edit {
            id: "L-1".into(),
            title: None,
            place: None,
            parts: TodoParts {
                criterion: Some("It fits".into()),
                ..TodoParts::default()
            },
        },
    )
    .unwrap();
    run(&mut runtime, PANE, ends).unwrap();
    let claude = Ender::Agent {
        agent: "claude".into(),
    };
    assert_eq!(stands(&runtime), ended(claude, Some("Seen")));
}

/// R9: a spec changed while the agent works is said on the card and its done
/// waits for it to be read; put back as it was, it is no change.
#[test]
fn a_changed_spec_is_read_before_the_done() {
    let (mut runtime, _folder) = handed(Some("It fits"));
    edit(&mut runtime, "terminal", "Not the dark one").unwrap();
    assert_eq!(
        stands(&runtime),
        (TodoColumn::Working, Some(TodoWhy::SpecChanged))
    );
    edit(&mut runtime, "terminal", "").unwrap();
    assert_eq!(stands(&runtime), (TodoColumn::Working, None));
    edit(&mut runtime, "terminal", "Not the dark one").unwrap();
    assert_eq!(done(&mut runtime, PANE), Err("todo_spec_changed".into()));
    run(
        &mut runtime,
        "terminal",
        TodoCommand::Show {
            id: Some("shop:L-1".into()),
        },
    )
    .unwrap();
    assert_eq!(
        stands(&runtime).1,
        Some(TodoWhy::SpecChanged),
        "the operator reading it is not its agent"
    );
    let shown = run(&mut runtime, PANE, TodoCommand::Show { id: None }).unwrap();
    assert_eq!(shown["todo"]["memo"], "Not the dark one");
    runtime.refresh_todos();
    assert_eq!(stands(&runtime), (TodoColumn::Working, None));
    assert_eq!(
        run(
            &mut runtime,
            "terminal",
            TodoCommand::Tell {
                id: "shop:L-1".into()
            }
        ),
        Err("todo_no_change".into())
    );
    done(&mut runtime, PANE).unwrap();
}

/// R6: the run's pull request merging ends it once, also after its agent
/// closed while its folder stands, and brought back it does not end again by
/// the same merge.
#[test]
fn a_merge_ends_a_to_do_once() {
    let (mut runtime, _folder) = handed(Some("merge"));
    agent(&mut runtime, PANE, "idle", "one");
    let mut pull = github_reads::pull_request(12, "L-1", PullRequestBadge::Open);
    let link = |runtime: &mut Runtime, pull: &crate::model::PullRequestSnapshot| {
        let checkout = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0];
        checkout.task_key = Some("local:/shop#1".into());
        checkout.pull_request = Some(pull.clone());
        runtime.refresh_todos();
    };
    link(&mut runtime, &pull);
    assert_eq!(stands(&runtime), (TodoColumn::Turn, None));
    pull.badge = PullRequestBadge::Merged;
    runtime.snapshot.navigator.agents.clear();
    link(&mut runtime, &pull);
    assert_eq!(stands(&runtime), ended(Ender::Merge, Some("#12")));
    send(
        &mut runtime,
        "issue_set_open",
        json!({"workspace_id": "s", "task_key": "local:/shop#1", "open": true}),
    );
    assert_eq!(
        stands(&runtime),
        (TodoColumn::Todo, Some(TodoWhy::AgentClosed))
    );
    let store = runtime.local_issues.as_ref().unwrap();
    let kept = store.issue(None, "/shop", 1).unwrap();
    assert_eq!(kept.ended, None);
    assert_eq!(
        kept.runs[0].ended,
        Some(Ending {
            by: Ender::Merge,
            text: Some("#12".into())
        }),
        "the run keeps how it ended"
    );
}

/// T5, R7: ended by hand and brought back it stands with its agent again, and
/// taken back from the agent it is in 할 일 while the agent goes on alone.
#[test]
fn a_to_do_is_brought_back_to_its_agent_or_taken_from_it() {
    let (mut runtime, _folder) = handed(Some("It fits"));
    agent(&mut runtime, PANE, "idle", "one");
    let open = |runtime: &mut Runtime, open: bool| {
        send(
            runtime,
            "issue_set_open",
            json!({"workspace_id": "s", "task_key": "local:/shop#1", "open": open}),
        );
    };
    open(&mut runtime, false);
    assert_eq!(stands(&runtime), ended(Ender::Operator, None));
    assert_eq!(
        group(&runtime),
        "seen",
        "its agent rests, asked for nothing"
    );
    let todos = &runtime
        .snapshot
        .navigator
        .task_board
        .as_ref()
        .unwrap()
        .todos;
    assert_eq!(todos[0].pane_id.as_deref(), Some(PANE));
    open(&mut runtime, true);
    assert_eq!(stands(&runtime), (TodoColumn::Turn, None));

    let refused = run(
        &mut runtime,
        "terminal",
        TodoCommand::Edit {
            id: "shop:L-1".into(),
            title: None,
            place: Some(TodoPlace::Own),
            parts: TodoParts::default(),
        },
    );
    assert_eq!(refused, Err("todo_at_work".into()));
    send(
        &mut runtime,
        "todo_take_back",
        json!({"workspace_id": "s", "task_key": "local:/shop#1"}),
    );
    assert_eq!(stands(&runtime), (TodoColumn::Todo, None));
    assert_eq!(group(&runtime), "seen");
    assert_eq!(done(&mut runtime, PANE), Err("todo_none_yours".into()));
    let moved = run(
        &mut runtime,
        "terminal",
        TodoCommand::Edit {
            id: "shop:L-1".into(),
            title: None,
            place: Some(TodoPlace::Own),
            parts: TodoParts::default(),
        },
    )
    .unwrap();
    assert_eq!(moved["todo"]["id"], "own:L-1");
}

/// R2: a start that is refused or fails leaves the card in 할 일 with why, the
/// same press starts nothing twice, and a to-do of no project waits for one.
#[test]
fn a_start_that_fails_says_why_and_leaves_no_half_state() {
    let folder = tempfile::tempdir().unwrap();
    let mut runtime = board(&folder.path().join("local-issues.json"));
    add(&mut runtime, "Change the photo", None);
    let press = |runtime: &mut Runtime, request: &str, workspace: &str, key: &str, kind: &str| {
        send(
            runtime,
            "todo_start",
            json!({"request_id": request, "workspace_id": workspace, "task_key": key, "agent_kind": kind, "words": "Only one", "worktree": true}),
        );
        let answer = runtime.snapshot.issue_work.start.clone().unwrap();
        assert_eq!(answer.request_id, request);
        (answer.phase, answer.failure.map(|failure| failure.code))
    };
    let runs = |runtime: &Runtime| {
        let store = runtime.local_issues.as_ref().unwrap();
        store.issue(None, "/shop", 1).unwrap().runs.clone()
    };
    let key = "local:/shop#1";
    assert_eq!(
        press(&mut runtime, "1", "s", key, "nobody"),
        (
            RequestPhase::Failed,
            Some("agent_start.unknown_provider".into())
        )
    );
    assert!(runs(&runtime).is_empty(), "refused, so nothing was begun");
    assert!(runtime.snapshot.status.last_error.is_none());

    // No engine is connected, so the start ends as soon as it begins.
    let unavailable = "workspace.control_unavailable".to_owned();
    assert_eq!(
        press(&mut runtime, "2", "s", key, "claude"),
        (RequestPhase::Failed, Some(unavailable.clone()))
    );
    assert_eq!(
        stands(&runtime),
        (
            TodoColumn::Todo,
            Some(TodoWhy::StartFailed {
                code: Some(unavailable)
            })
        )
    );
    assert_eq!(runs(&runtime)[0].words, "Only one");
    assert_eq!(runs(&runtime).len(), 1);

    run(
        &mut runtime,
        "terminal",
        TodoCommand::Add {
            title: "Book the dentist".into(),
            place: Some(TodoPlace::Own),
            parts: TodoParts::default(),
        },
    )
    .unwrap();
    assert_eq!(
        press(&mut runtime, "3", "", "local:#1", "claude"),
        (RequestPhase::Failed, Some("todo_project_needed".into()))
    );

    let (mut runtime, _folder) = handed(None);
    assert_eq!(
        press(&mut runtime, "4", "s", key, "claude"),
        (RequestPhase::Failed, Some("todo_at_work".into()))
    );
    assert_eq!(runs(&runtime).len(), 1);
}

/// R9: `지금 알리기` is one letter of the operator's the agent takes while it
/// works, however often it is pressed; one that could not be kept is offered
/// again.
#[test]
fn an_agent_at_work_is_told_of_the_change_by_one_letter() {
    let (mut runtime, folder) = handed(Some("It fits"));
    edit(&mut runtime, "terminal", "Not the dark one").unwrap();
    let node = runtime.node.as_str().to_owned();
    let seen = serde_json::from_value(json!({"agents": [{
        "id": PANE, "pane_id": PANE, "agent": "claude", "agent_status": "working",
        "state_change_seq": 1, "lineage_session": "one"
    }]}))
    .unwrap();
    runtime.observe_delivery_laid(&node, &seen, None, None);
    let tell = |runtime: &mut Runtime| {
        let id = "shop:L-1".into();
        run(runtime, "terminal", TodoCommand::Tell { id }).map(|answer| answer["todo"].clone())
    };
    let told = |runtime: &Runtime| {
        let store = runtime.local_issues.as_ref().unwrap();
        let run = store.issue(None, "/shop", 1).unwrap().run().cloned();
        run.unwrap().told.is_some()
    };
    assert_eq!(tell(&mut runtime), Err("todo_unavailable".into()));
    assert!(!told(&runtime), "nothing keeps letters yet");

    let path = folder.path().join("letters.json");
    crate::delivery::store::save(&path, &Default::default()).unwrap();
    let runtime = Arc::new(Mutex::new(runtime));
    let noop = crate::handle::ChangeNotifier::noop;
    let (_worker, client) =
        crate::delivery::worker::Worker::store(Arc::downgrade(&runtime), noop(), path).unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        guard.install_worker_context(Arc::downgrade(&runtime), noop());
        guard.publish_delivery(Arc::default(), true);
        tell(&mut guard).unwrap();
        tell(&mut guard).unwrap();
        assert!(told(&guard));
    }
    let letters = || {
        let guard = runtime.lock().unwrap();
        let ledger = guard.delivery_state().ok();
        ledger.map_or_else(Vec::new, |ledger| ledger.letters.clone())
    };
    wait_for("the letter kept", || !letters().is_empty());
    let [letter] = letters().try_into().unwrap();
    assert!(letter.sender.operator_owned() && letter.immediate && !letter.waiting_answer);
    assert_eq!(letter.recipient.pane_id, PANE);
    assert!(letter.body.contains("hide todo show"));
    // Its agent read the to-do before the letter came, so it is taken back.
    run(
        &mut runtime.lock().unwrap(),
        PANE,
        TodoCommand::Show { id: None },
    )
    .unwrap();
    wait_for("the letter taken back", || {
        letters()[0].state == crate::delivery::ledger::State::Cancelled
    });
}

/// R2: to-dos pressed while another start holds the task slot wait in the
/// order they were pressed, each card standing as one being started, and the
/// next goes whether the one before it came through or not.
#[test]
fn starts_pressed_in_a_row_wait_and_go_in_order() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("local-issues.json");
    let mut runtime = board(&file);
    let count = LINE + 2;
    for number in 1..=count {
        add(&mut runtime, &format!("To-do {number}"), None);
    }
    let press = |runtime: &mut Runtime, number: usize| {
        send(
            runtime,
            "todo_start",
            json!({"request_id": number.to_string(), "workspace_id": "s", "task_key": format!("local:/shop#{number}"), "agent_kind": "claude", "words": "Only one", "worktree": false}),
        );
        let answer = runtime.snapshot.issue_work.start.clone().unwrap();
        (answer.phase, answer.failure.map(|failure| failure.code))
    };
    let stands = |runtime: &Runtime, number: usize| {
        let todos = &runtime
            .snapshot
            .navigator
            .task_board
            .as_ref()
            .unwrap()
            .todos;
        let key = format!("local:/shop#{number}");
        let todo = todos.iter().find(|todo| todo.key == key).unwrap();
        (todo.column, todo.why.clone())
    };
    let runs = |runtime: &Runtime, number: u32| {
        let store = runtime.local_issues.as_ref().unwrap();
        store.issue(None, "/shop", number).unwrap().runs.clone()
    };
    let take_slot = |runtime: &mut Runtime| {
        runtime.snapshot.task_operation = None;
        runtime
            .begin_task_operation("branch_migrate", None, None, None, None)
            .unwrap();
    };
    let starting = (TodoColumn::Working, Some(TodoWhy::Starting));
    take_slot(&mut runtime);
    for number in 1..=LINE {
        assert_eq!(press(&mut runtime, number), (RequestPhase::Working, None));
        assert_eq!(stands(&runtime, number), starting);
    }
    assert_eq!(runs(&runtime, 1)[0].words, "Only one");
    assert_eq!(
        press(&mut runtime, LINE + 1),
        (RequestPhase::Failed, Some("todo_line_full".into()))
    );
    assert!(runs(&runtime, LINE as u32 + 1).is_empty());
    assert!(!runtime.start_next_todo(), "the slot is another's");

    // A core that ended meanwhile started none of them, and says so.
    assert_eq!(
        stands(&board(&file), 1),
        (TodoColumn::Todo, Some(TodoWhy::StartFailed { code: None }))
    );

    // Taken back or ended while it waits, nothing of the start stays.
    let back = TodoCommand::Reopen {
        id: "shop:L-2".into(),
    };
    run(&mut runtime, "terminal", back).unwrap();
    assert_eq!(stands(&runtime, 2), (TodoColumn::Todo, None));
    let end = TodoCommand::Done {
        id: Some("shop:L-3".into()),
        because: None,
    };
    run(&mut runtime, "terminal", end).unwrap();
    assert_eq!(stands(&runtime, 3).0, TodoColumn::EndedToday);
    assert!(runs(&runtime, 2).is_empty() && runs(&runtime, 3).is_empty());

    // No engine is connected, so each start fails as it goes, and the next
    // one goes all the same: the fourth follows the first.
    runtime.snapshot.task_operation = None;
    let failed = (
        TodoColumn::Todo,
        Some(TodoWhy::StartFailed {
            code: Some("workspace.control_unavailable".into()),
        }),
    );
    for (number, next) in [(1, 4), (4, 5)] {
        assert!(runtime.start_next_todo());
        assert_eq!(stands(&runtime, number), failed);
        assert_eq!(stands(&runtime, next), starting);
        assert_eq!(runs(&runtime, number as u32).len(), 1);
    }

    // Off in Labs, nobody is started behind the operator's back.
    send(&mut runtime, "task_board_set", json!({"on": false}));
    assert!(!runtime.start_next_todo());
    assert!(runs(&runtime, 5).is_empty());
}

/// 할 일로 while its start is under way: the card is back at once, and the
/// agent that comes up is one of its own.
#[test]
fn a_start_taken_back_on_its_way_leaves_the_to_do() {
    let folder = tempfile::tempdir().unwrap();
    let mut runtime = board(&folder.path().join("local-issues.json"));
    add(&mut runtime, "Change the photo", None);
    let task = begin_start(&mut runtime);
    send(
        &mut runtime,
        "todo_take_back",
        json!({"workspace_id": "s", "task_key": "local:/shop#1"}),
    );
    assert_eq!(stands(&runtime), (TodoColumn::Todo, None));
    make_pane(&mut runtime, task);
    runtime.ingest_task_agent_result(
        task,
        crate::worktree_control::TaskAgentOutcome::Started(None),
    );
    agent(&mut runtime, PANE, "working", "one");
    assert_eq!(stands(&runtime), (TodoColumn::Todo, None));
    assert_eq!(group(&runtime), "working");
    assert_eq!(done(&mut runtime, PANE), Err("todo_none_yours".into()));
}

/// C1: off in Labs every command says so and changes nothing, and `list` is
/// the board's own order and columns.
#[test]
fn the_commands_answer_from_the_board_and_change_nothing_while_it_is_off() {
    let folder = tempfile::tempdir().unwrap();
    let mut runtime = board(&folder.path().join("local-issues.json"));
    add(&mut runtime, "First", None);
    add(&mut runtime, "Second", Some("merge"));
    done(&mut runtime, "terminal").unwrap();
    let list = |runtime: &mut Runtime, place| {
        let answer = run(runtime, PANE, TodoCommand::List { place }).unwrap();
        answer["todos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|todo| {
                format!(
                    "{} {}",
                    todo["id"].as_str().unwrap(),
                    todo["column"].as_str().unwrap()
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        list(&mut runtime, None),
        ["shop:L-2 todo", "shop:L-1 ended_today"]
    );
    assert!(list(&mut runtime, Some(TodoPlace::Own)).is_empty());
    send(&mut runtime, "task_board_set", json!({"on": false}));
    assert_eq!(
        run(
            &mut runtime,
            PANE,
            TodoCommand::Reopen {
                id: "shop:L-1".into()
            }
        ),
        Err("todo_board_off".into())
    );
    send(&mut runtime, "task_board_set", json!({"on": true}));
    assert_eq!(
        list(&mut runtime, None),
        ["shop:L-2 todo", "shop:L-1 ended_today"]
    );
}

/// The agent's row has the to-do's title wherever it is listed, and its own
/// again once the to-do is taken back.
#[test]
fn a_to_dos_title_names_its_agent() {
    let (mut runtime, _folder) = handed(None);
    let node = runtime.node.as_str().to_owned();
    let named = |runtime: &Runtime| {
        let mut payload: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"pane_id": PANE, "agent": "claude", "agent_status": "working", "state_change_seq": 1}]
        }))
        .unwrap();
        runtime.lay_todo_titles(&node, &mut payload);
        project_agents(payload).agents[0].identity_label.clone()
    };
    assert_eq!(named(&runtime), "Change the photo");
    send(
        &mut runtime,
        "todo_take_back",
        json!({"workspace_id": "s", "task_key": "local:/shop#1"}),
    );
    assert_ne!(named(&runtime), "Change the photo");
}
