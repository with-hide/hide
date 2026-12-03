use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::super::parent::tests::Bot as Fixture;
use super::super::tests::{event, opened, sent};
use super::super::thread_call::tests::{call, rows, started};
use super::FolderJob;
use crate::desk::AdapterId;
use crate::model::{DeskSelection, MemoryAction};
use crate::product_analytics::{ActiveSurface, BotCount, DeskBotKind, Event};
use crate::runtime::Runtime;
use crate::runtime::tests::RecordedStatistics;

fn bots(runtime: &Runtime) -> Vec<Value> {
    let desk = runtime.snapshot.desk.as_deref().expect("the desk section");
    serde_json::to_value(&desk.bots)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

fn make(runtime: &mut Runtime, edit: Value) -> Result<Value, String> {
    call(runtime, json!({"bot_create": edit}))
}

fn post(runtime: &mut Runtime, bot: Option<&str>, text: &str) -> Result<Value, String> {
    call(runtime, json!({"send": {"text": text, "bot": bot}}))
}

fn delete(runtime: &mut Runtime, bot: &str) -> Result<Value, String> {
    call(runtime, json!({"bot_delete": {"id": bot}}))
}

fn desk_folder(root: &Path) -> PathBuf {
    hide_kit::layout::desk_dir(&root.join("state"))
}

/// B4, D-36: a bot is made with the settings its window set and its face
/// from its name; an empty or long name, words past their cap and a 33rd
/// bot are each refused with their code and make nothing; a start reads
/// the bots back.
#[test]
fn a_bot_is_made_with_its_settings_and_each_cap_refuses_with_its_code() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    let refused = |runtime: &mut Runtime, edit: Value| make(runtime, edit).unwrap_err();
    assert_eq!(
        refused(&mut runtime, json!({"name": "  "})),
        "desk_bot_name_empty"
    );
    assert_eq!(
        refused(&mut runtime, json!({"name": "가".repeat(25)})),
        "desk_bot_name_long"
    );
    assert_eq!(
        refused(
            &mut runtime,
            json!({"name": "Long", "words": "x".repeat(8 * 1024 + 1)})
        ),
        "desk_bot_words_long"
    );
    assert_eq!(bots(&runtime).len(), 1, "a refusal makes nothing");

    let made = make(
        &mut runtime,
        json!({"name": " Reviewer ", "agent": "codex", "model": "gpt-5",
            "words": "Answer in English.", "memory": false}),
    );
    assert_eq!(made, Ok(json!({"bot": "b1"})));
    let listed = bots(&runtime);
    assert_eq!(listed[0]["id"], "hide");
    assert_eq!(listed[0]["default"], true);
    let bot = &listed[1];
    assert_eq!(
        (&bot["name"], &bot["agent"], &bot["model"], &bot["words"]),
        (
            &json!("Reviewer"),
            &json!("codex"),
            &json!("gpt-5"),
            &json!("Answer in English.")
        )
    );
    assert_eq!(bot["look"], json!({"animal": "cat", "color": "teal"}));
    assert_eq!(
        (&bot["look_picked"], &bot["threads"]),
        (&json!(false), &json!(0))
    );
    assert_eq!(
        bot["selection"]["agent"], "codex",
        "its box starts on its agent"
    );

    assert!(make(&mut runtime, json!({"name": "가".repeat(24)})).is_ok());
    for n in 3..=31 {
        make(&mut runtime, json!({"name": format!("bot {n}")})).unwrap();
    }
    assert_eq!(
        refused(&mut runtime, json!({"name": "one more"})),
        "desk_bots_full"
    );
    drop(runtime);

    let (runtime, _received) = started(root.path());
    let read = bots(&runtime);
    assert_eq!(read.len(), 32);
    assert_eq!(read[1]["words"], "Answer in English.");
}

/// B8, D-10: a post goes on what its bot's box picked, and the box goes
/// back to the bot's own agent and model for the next one; another bot's
/// box, the default bot's among them, does not move.
#[test]
fn a_post_goes_on_the_box_s_pick_and_the_box_returns_to_the_bot_s_own() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    make(
        &mut runtime,
        json!({"name": "Reviewer", "agent": "codex", "model": "gpt-5"}),
    )
    .unwrap();
    assert!(event(
        &mut runtime,
        "desk_select",
        json!({"bot": "b1", "agent": "claude", "model": "opus"})
    ));
    assert_eq!(runtime.desk_selection("b1").agent, Some(AdapterId::CLAUDE));
    assert_eq!(
        post(&mut runtime, Some("b1"), "review this"),
        Ok(json!({"thread": 1}))
    );
    let send = sent(&received);
    assert_eq!(
        (send.adapter, send.model.as_deref()),
        (AdapterId::CLAUDE, Some("opus"))
    );
    assert_eq!(
        runtime.desk_selection("b1"),
        &DeskSelection {
            agent: Some(AdapterId::CODEX),
            model: Some("gpt-5".into()),
            effort: None,
        }
    );
    assert_eq!(rows(&runtime)[0]["bot"], "b1");
    assert_eq!(
        runtime.desk_selection("hide").agent,
        Some(AdapterId::CLAUDE)
    );
    // A post to a bot that is not there makes nothing.
    assert_eq!(
        post(&mut runtime, Some("b9"), "lost").unwrap_err(),
        "desk_bot_unknown"
    );
}

/// B9: a new session is told its bot's default project while the catalog
/// holds it; once it is gone the bot's settings say so and no session is
/// told it.
#[test]
fn a_bot_s_default_project_is_told_while_it_is_there_and_shown_gone_after() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    runtime.snapshot.navigator.workspaces = vec![crate::runtime::tests::workspace(
        "ws-app",
        "app",
        "/work/app",
        Vec::new(),
    )];
    assert_eq!(
        make(&mut runtime, json!({"name": "Ops", "project": "ws-none"})).unwrap_err(),
        "desk_bot_project_unknown"
    );
    make(&mut runtime, json!({"name": "Ops", "project": "ws-app"})).unwrap();
    post(&mut runtime, Some("b1"), "deploy").unwrap();
    let project = sent(&received)
        .bot
        .brief
        .project
        .expect("the default project");
    assert_eq!(
        (project.name.as_str(), project.path.as_str()),
        ("app", "/work/app")
    );

    runtime.snapshot.navigator.workspaces.clear();
    runtime.compose_desk_sections();
    assert_eq!(
        bots(&runtime)[1]["project"],
        json!({"id": "ws-app", "name": "app", "gone": true})
    );
    // A thread of its own, so a new session opens.
    runtime.desk.stored.settings.threads_cap = 2;
    post(&mut runtime, Some("b1"), "again").unwrap();
    assert_eq!(sent(&received).bot.brief.project, None);
}

/// B25, B26, D-17: a made bot's session opens in its own folder and is
/// told its name and words, the same for every agent, with its Memory read
/// from that folder while it is on; the default bot keeps Desk's folder and
/// tells nothing more.
#[test]
fn a_made_bot_s_session_opens_in_its_folder_with_its_words_and_memory() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = 8;
    let folder = desk_folder(root.path()).join("bots").join("b1");
    make(
        &mut runtime,
        json!({"name": "Writer", "words": "Keep it short.", "memory": true}),
    )
    .unwrap();
    for adapter in AdapterId::all() {
        call(
            &mut runtime,
            json!({"bot_edit": {"id": "b1", "agent": adapter.as_str()}}),
        )
        .unwrap();
        post(&mut runtime, Some("b1"), "a note").unwrap();
        let send = sent(&received);
        assert_eq!(send.adapter, adapter);
        assert_eq!(send.bot.work.as_deref(), Some(folder.as_path()));
        assert_eq!(send.bot.brief.name.as_deref(), Some("Writer"));
        assert_eq!(send.bot.brief.words, "Keep it short.");
        let memory = send.bot.memory.clone().expect("its Memory is on");
        assert_eq!(memory.folder, folder);
    }

    call(
        &mut runtime,
        json!({"bot_edit": {"id": "b1", "memory": false}}),
    )
    .unwrap();
    post(&mut runtime, Some("b1"), "no memory").unwrap();
    assert!(sent(&received).bot.memory.is_none());

    post(&mut runtime, None, "Hide's").unwrap();
    let send = sent(&received);
    assert_eq!(send.bot.work, None);
    assert_eq!(send.bot.brief, hide_desk::BotBrief::default());
}

/// B27, D-36: the seats are every bot's together: with one seat, a made
/// bot's post waits behind the default bot's.
#[test]
fn the_seats_are_shared_by_every_bot() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    make(&mut runtime, json!({"name": "Second"})).unwrap();
    post(&mut runtime, None, "first").unwrap();
    assert_eq!(sent(&received).thread, 1);
    opened(&mut runtime, AdapterId::CLAUDE);
    post(&mut runtime, Some("b1"), "second").unwrap();
    let row = rows(&runtime)
        .into_iter()
        .find(|row| row["number"] == 2)
        .unwrap();
    assert_eq!(
        (&row["bot"], &row["state"]),
        (&json!("b1"), &json!("waiting"))
    );
    let threads = &runtime.snapshot.desk_threads.as_deref().unwrap().bots;
    assert_eq!(
        threads
            .iter()
            .map(|bot| bot.bot.as_str())
            .collect::<Vec<_>>(),
        ["hide", "b1"]
    );
}

/// B28, D-16: deleting a bot takes its threads at once; the sessions they
/// started keep running and are the operator's from then, out of the
/// thread's hold; the default bot's threads stay.
#[test]
fn a_deleted_bot_s_sessions_become_the_operator_s_and_its_threads_go() {
    let root = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new(root.path());
    let runtime = &mut fixture.runtime;
    make(runtime, json!({"name": "Fixer"})).unwrap();
    // Thread 1 is the made bot's, and the session it started is its work.
    runtime.desk.threads.parts_mut(1).unwrap().0.bot = Some("b1".into());
    assert_eq!(runtime.bot_work_kept().len(), 1);
    runtime.compose_desk_sections();
    assert_eq!(bots(runtime)[1]["running"], 1);
    assert_eq!(bots(runtime)[1]["threads"], 1);

    assert_eq!(delete(runtime, "b1"), Ok(json!({"bot": "b1"})));
    assert!(runtime.desk.threads.line(1).is_none());
    assert!(
        runtime.bot_work_kept().is_empty(),
        "the session is the operator's"
    );
    assert!(runtime.desk.seats.of(1).is_none());
    assert_eq!(bots(runtime).len(), 1);
    assert!(runtime.desk.bots.list.get("b1").is_none());
}

/// B28: a delete a stop cut short is finished by the next start: the
/// bot's threads go and its record with them, and another bot's thread
/// stays.
#[test]
fn a_delete_cut_short_is_finished_by_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = 2;
    make(&mut runtime, json!({"name": "Gone"})).unwrap();
    post(&mut runtime, Some("b1"), "its").unwrap();
    post(&mut runtime, None, "Hide's").unwrap();
    // The stop came right after the record turned `deleting`.
    runtime.desk.bots.list.get_mut("b1").unwrap().deleting = true;
    runtime.desk.bots.save();
    drop(runtime);

    let (runtime, _received) = started(root.path());
    let numbers: Vec<Value> = rows(&runtime)
        .iter()
        .map(|row| row["number"].clone())
        .collect();
    assert_eq!(numbers, [json!(2)]);
    assert!(runtime.desk.bots.list.get("b1").is_none());
    assert_eq!(bots(&runtime).len(), 1);
    drop(runtime);
    let (runtime, _received) = started(root.path());
    assert!(
        runtime.desk.bots.list.get("b1").is_none(),
        "the record left the file"
    );
}

/// B28: off the lock, a delete removes the bot's folder and picture before
/// its record goes.
#[test]
fn a_delete_removes_the_bot_s_folder_and_picture_then_its_record() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _received) = started(root.path());
    let runtime = Arc::new(Mutex::new(runtime));
    let folder = desk_folder(root.path()).join("bots").join("b1");
    let picture = root.path().join("face.png");
    std::fs::write(&picture, b"png").unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.hand_test_desk(
            Arc::downgrade(&runtime),
            crate::handle::ChangeNotifier::announcing(|| {}),
        );
        let face = json!({"name": "face.png", "bytes": 3, "path": picture});
        make(&mut guard, json!({"name": "Painter", "photo_file": face})).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("note.md"), "kept").unwrap();
        delete(&mut guard, "b1").unwrap();
        assert_eq!(bots(&guard).len(), 1, "it left every list at once");
    }
    crate::runtime::tests::wait_for("the delete to finish", || {
        runtime.lock().unwrap().desk.bots.list.get("b1").is_none()
    });
    assert!(!folder.exists() && !picture.exists());
}

/// B29, D-16: the default bot is renamed like any other and never deleted.
#[test]
fn the_default_bot_is_renamed_but_never_deleted() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    assert_eq!(
        delete(&mut runtime, "hide").unwrap_err(),
        "desk_bot_default"
    );
    assert_eq!(delete(&mut runtime, "b7").unwrap_err(), "desk_bot_unknown");
    call(
        &mut runtime,
        json!({"bot_edit": {"id": "hide", "name": "Main"}}),
    )
    .unwrap();
    assert_eq!(bots(&runtime)[0]["name"], "Main");
}

/// B30: an upgrade keeps every thread, setting and choice as the default
/// bot's: threads keep their numbers, and its agent is `desk.json`'s.
#[test]
fn an_upgrade_keeps_every_thread_and_the_choice_as_the_default_bot_s() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    post(&mut runtime, None, "before many bots").unwrap();
    drop(runtime);
    std::fs::remove_file(hide_kit::layout::desk_bots_store(
        &root.path().join("state"),
    ))
    .unwrap();

    let (runtime, _received) = started(root.path());
    let row = &rows(&runtime)[0];
    assert_eq!((&row["number"], &row["bot"]), (&json!(1), &json!("hide")));
    let hide = &bots(&runtime)[0];
    assert_eq!(
        (&hide["name"], &hide["agent"], &hide["threads"]),
        (&json!("Hide"), &json!("claude"), &json!(1))
    );
}

/// B31, D-31: Hide Bot's folder, where every bot's folder is, is never
/// added as a project.
#[test]
fn a_bot_s_folder_is_never_a_project() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Notes"})).unwrap();
    let folder = desk_folder(root.path()).join("bots").join("b1");
    let path = hide_platform::path::to_wire_lossy(&folder);
    assert!(runtime.desk_folder_holds(&path));
    let desk = hide_platform::path::to_wire_lossy(&desk_folder(root.path()));
    assert!(!runtime.desk_folder_holds(&format!("{desk}-notes")));
    let added = runtime.dispatch_json(
        &serde_json::to_vec(&json!({
            "schema_version": crate::model::SCHEMA_VERSION,
            "kind": "create_workspace",
            "payload": {"path": path, "label": "Notes", "initialize_git": false},
        }))
        .unwrap(),
    );
    assert!(added, "the refusal is shown");
    assert!(runtime.snapshot.ui_state.workspace_registrations.is_empty());
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("workspace.create_bot_folder")
    );
}

/// B25: a bot's Memory switch is a Memory project of its folder: on makes
/// the folder and keeps what its conversations teach, off keeps what is
/// there and adds nothing, and the bot's delete removes it.
#[test]
fn a_bot_s_memory_switch_turns_its_folder_s_memory_on_off_and_away() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("desk").join("bots").join("b1");
    let database = temp.path().join("memory.sqlite3");
    let link: Arc<dyn crate::node_access::NodeLink> =
        Arc::new(hide_node::Local::new(Some(temp.path().join("home"))));
    let job = FolderJob {
        folder: folder.clone(),
        database: database.clone(),
        node: crate::node::test_node(),
        link: Arc::clone(&link),
        gate: Arc::default(),
    };
    // Off or away before it was ever on makes nothing.
    job.run(MemoryAction::Disable).unwrap();
    assert!(!folder.exists() && !database.exists());

    job.run(MemoryAction::Enable).unwrap();
    assert!(folder.is_dir());
    let identity = crate::runtime::memory::project_identity(
        link.as_ref(),
        &crate::node::test_node(),
        &hide_platform::path::to_wire_lossy(&folder),
    )
    .unwrap();
    let enabled = || {
        hide_memory::MemoryStore::open(&database)
            .unwrap()
            .enabled_projects(crate::node::TEST_NODE)
            .unwrap()
            .into_iter()
            .any(|(id, _)| id == identity.id)
    };
    assert!(enabled());
    job.run(MemoryAction::Disable).unwrap();
    assert!(!enabled());
    let store = hide_memory::MemoryStore::open(&database).unwrap();
    assert!(
        store.project_state(&identity.id).is_ok(),
        "what was there stays"
    );
    drop(store);
    job.run(MemoryAction::Delete).unwrap();
    let store = hide_memory::MemoryStore::open(&database).unwrap();
    assert!(store.project_state(&identity.id).is_err());
}

/// B52, D-48: making a bot and starting a thread are counted once each,
/// with the closed values alone: no name, words, project or number.
#[test]
fn a_bot_made_and_each_thread_started_are_counted_once_with_closed_values() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = 4;
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    statistics.take();

    make(
        &mut runtime,
        json!({"name": "Secret name", "agent": "codex", "words": "secret"}),
    )
    .unwrap();
    assert_eq!(
        statistics.take(),
        [Event::DeskBotCreated {
            agent: Some(hide_session::Agent::Codex),
            bots: BotCount::Two,
        }]
    );
    post(&mut runtime, None, "Hide's").unwrap();
    post(&mut runtime, Some("b1"), "the made bot's").unwrap();
    // A refused post counts nothing.
    let _ = post(&mut runtime, Some("b9"), "lost");
    let started = |bot| Event::DeskThreadStarted {
        bot,
        surface: ActiveSurface::Desktop,
    };
    let events: Vec<Event> = statistics
        .take()
        .into_iter()
        .filter(|event| !matches!(event, Event::Active { .. }))
        .collect();
    assert_eq!(
        events,
        [started(DeskBotKind::Hide), started(DeskBotKind::Made)]
    );
    for event in events {
        let values: Vec<&str> = event
            .properties()
            .into_iter()
            .map(|(_, value)| value)
            .collect();
        assert!(
            values
                .iter()
                .all(|value| ["hide", "made", "desktop"].contains(value))
        );
    }
}
