use crate::coordination::{AgentRecord, ParentSeat};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::super::parent::tests::Bot as Fixture;
use super::super::tests::{event, opened, opened_in, sent};
use super::super::thread_call::tests::{call, rows, started};
use crate::desk::{AdapterId, DeskSlot};
use crate::model::DeskSelection;
use crate::product_analytics::{ActiveSurface, BotCount, DeskBotKind, Event};
use crate::runtime::Runtime;
use crate::runtime::tests::{RecordedStatistics, wait_for};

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

#[test]
fn a_conversation_places_a_letter_to_the_owner_of_its_bot_thread() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Review"})).unwrap();
    assert_eq!(
        post(&mut runtime, Some("b1"), "review this"),
        Ok(json!({"thread": 1}))
    );
    let node = runtime.node.as_str();
    let mut ledger = crate::delivery::ledger::Ledger::default();
    let bot = crate::delivery::Actor::desk_thread(1, node);
    let id = crate::coordination::started::tests::register(&mut ledger, &bot);
    let parts = std::collections::BTreeMap::from([(
        "call".into(),
        hide_session::thread::HideCall::Letter {
            to: Some(id.clone()),
            body: Some("Done".into()),
            letter_kind: Some("report".into()),
            reply_to: None,
            intent: None,
        },
    )]);
    let mut placed = crate::runtime::page_sessions(&[], &parts, &ledger, node);
    runtime.name_thread_bots(&mut placed);
    assert_eq!(
        serde_json::to_value(&placed[&id]).unwrap(),
        json!({"pane_id": "", "machine": node, "name": "Review"})
    );
    let other = placed.get_mut(&id).unwrap();
    other.name = None;
    other.machine = "other-node".into();
    runtime.name_thread_bots(&mut placed);
    assert_eq!(placed[&id].name, None);
}

fn delete(runtime: &mut Runtime, bot: &str) -> Result<Value, String> {
    call(runtime, json!({"bot_delete": {"id": bot}}))
}

fn state(root: &Path) -> PathBuf {
    root.join("state")
}

fn desk_folder(root: &Path) -> PathBuf {
    hide_kit::layout::desk_dir(&state(root))
}

/// How long a test waits for a write it handed.
const DISK: std::time::Duration = std::time::Duration::from_secs(30);

/// A default bot's own agent with no model or effort.
fn agent_only(agent: Option<AdapterId>) -> DeskSelection {
    DeskSelection {
        agent,
        model: None,
        effort: None,
        profile: None,
    }
}

/// Waits until `desk.json`'s copy of the default bot's agent is `agent`,
/// written and kept as written.
fn copied(runtime: &Arc<Mutex<Runtime>>, agent: Option<AdapterId>) {
    wait_for("the default agent's copy", || {
        let guard = runtime.lock().unwrap();
        guard.desk.stored.settings.default_agent == agent
            && guard.desk.bots.list.copy
                == Some(crate::desk::bots::DefaultCopy {
                    copied: agent,
                    copying: None,
                })
    });
}

/// The runtime stopped and started again on the same state folder, with
/// its writes on disk first, and where its orders go now.
fn restart(
    root: &Path,
    runtime: Arc<Mutex<Runtime>>,
) -> (
    Arc<Mutex<Runtime>>,
    std::sync::mpsc::Receiver<super::super::worker::Order>,
) {
    {
        let guard = runtime.lock().unwrap();
        if let Some(written) = guard.desk.threads.bots_written() {
            written.wait(DISK).unwrap();
        }
        if let Some(written) = guard.save_desk_written() {
            written.wait(DISK).unwrap();
        }
    }
    stop(runtime);
    let (runtime, received) = started(root);
    (shared(runtime), received)
}

/// Stops the runtime as a quit does, before the next start reads its
/// folder: a worker that answered may still hold the core for a moment
/// after its answer applied, so the core is taken once it is the last
/// holder and dropped, which lands every write it handed (issue #3508: a
/// next start that read the folder while a worker still held the first
/// runtime found no bot).
fn stop(runtime: Arc<Mutex<Runtime>>) {
    let mut runtime = runtime;
    let guard = loop {
        wait_for("the core's last holder", || {
            Arc::strong_count(&runtime) == 1
        });
        match Arc::try_unwrap(runtime) {
            Ok(guard) => break guard,
            Err(shared) => runtime = shared,
        }
    };
    drop(guard);
}

/// A runtime the bot files worker reaches, as `install_desk` makes it.
fn shared(runtime: Runtime) -> Arc<Mutex<Runtime>> {
    let runtime = Arc::new(Mutex::new(runtime));
    runtime.lock().unwrap().hand_test_desk(
        Arc::downgrade(&runtime),
        crate::handle::ChangeNotifier::announcing(|| {}),
    );
    runtime
}

/// The Memory projects this machine has on, by id, read as a reader does
/// beside the worker; none while the store is not there or not ready.
fn memory_on(root: &Path) -> Option<Vec<String>> {
    let store =
        hide_memory::MemoryStore::open_read_only(&hide_memory::database_path(&state(root))).ok()?;
    let on = store.enabled_projects(crate::node::TEST_NODE).ok()?;
    Some(on.into_iter().map(|(id, _)| id).collect())
}

/// B4, D-36: a bot is made with the settings its window set and its face
/// from its name; an empty or long name, words or a model past their cap
/// and a 33rd bot are each refused with their code and make nothing; a
/// start reads the bots back.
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
    assert_eq!(
        refused(
            &mut runtime,
            json!({"name": "Long", "answer_style": "x".repeat(8 * 1024 + 1)})
        ),
        "desk_bot_answer_style_long"
    );
    assert_eq!(
        refused(
            &mut runtime,
            json!({"name": "Long", "model": "m".repeat(129)})
        ),
        "desk_bot_value_long"
    );
    assert_eq!(bots(&runtime).len(), 1, "a refusal makes nothing");

    let made = make(
        &mut runtime,
        json!({"name": " Reviewer ", "agent": "codex", "model": "gpt-5",
            "words": "Answer in English.", "answer_style": " Speak casually.\n",
            "memory": false}),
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
    assert_eq!(
        (&read[0]["answer_style"], &read[1]["answer_style"]),
        (&json!(""), &json!("Speak casually."))
    );
}

#[test]
fn a_create_check_validates_settings_and_capacity_without_making_a_bot() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _) = started(root.path());
    for (edit, code) in [
        (json!({"name": " "}), "desk_bot_name_empty"),
        (
            json!({"name": "Writer", "project": "missing"}),
            "desk_bot_project_unknown",
        ),
        (
            json!({"name": "Writer", "effort": "x".repeat(129)}),
            "desk_bot_value_long",
        ),
    ] {
        let mut edit = edit;
        edit["check"] = json!(true);
        edit["intent"] = json!("make");
        assert_eq!(make(&mut runtime, edit), Err(code.into()));
    }

    assert_eq!(
        make(
            &mut runtime,
            json!({"name": "Writer", "check": true, "intent": "writer"})
        ),
        Ok(json!({"bot": ""}))
    );
    assert_eq!(bots(&runtime).len(), 1);
    assert_eq!(
        make(&mut runtime, json!({"name": "Writer", "intent": "writer"})),
        Ok(json!({"bot": "b1"}))
    );
    for _ in 2..32 {
        make(&mut runtime, json!({"name": "Another"})).unwrap();
    }
    assert_eq!(
        make(
            &mut runtime,
            json!({"name": "One more", "check": true, "intent": "extra"})
        ),
        Err("desk_bots_full".into())
    );
    assert_eq!(
        make(
            &mut runtime,
            json!({"name": "Writer", "check": true, "intent": "writer"})
        ),
        Ok(json!({"bot": "b1"})),
        "the original key finds its bot even when the list is full"
    );
}

/// D-36: the bound a change is checked against before it is kept is never
/// below what the list writes, escapes and a delete's thread numbers
/// included.
#[test]
fn the_bound_a_change_is_checked_against_covers_what_the_list_writes() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    let awkward = "\"\\\u{1}\n가😀".repeat(500);
    make(
        &mut runtime,
        json!({"name": "\"quoted\"\\", "words": awkward, "answer_style": awkward,
            "model": "\u{1}".repeat(128)}),
    )
    .unwrap();
    let list = &mut runtime.desk.bots.list;
    list.get_mut("b1").unwrap().threads = (u64::MAX - 999..=u64::MAX).collect();
    let written = crate::desk::bots::encode_for_test(list).len();
    assert!(
        list.encoded_bound() >= written,
        "bound {} below {written}",
        list.encoded_bound()
    );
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
            profile: None,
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

/// B8, B30, mission-135: the first start of many bots keeps the agent, model and effort
/// an older Hide's box last picked as the default bot's own, together, and
/// copies the agent to `desk.json` for an older Hide; a post's one-off pick
/// after it never becomes them, and with no default agent at all the bot
/// has none of its own.
#[test]
fn the_first_start_keeps_the_old_pick_as_the_default_bot_s_own_and_a_post_s_pick_is_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    assert!(event(
        &mut runtime,
        "desk_select",
        json!({"agent": "codex", "model": "gpt-5", "effort": "high"})
    ));
    runtime.desk.stored.settings.default_agent = None;
    runtime.save_desk_written().unwrap().wait(DISK).unwrap();
    drop(runtime);
    // What an older Hide left: no bots, a box pick and no default agent.
    std::fs::remove_file(hide_kit::layout::desk_bots_store(&state(root.path()))).unwrap();

    let (runtime, received) = started(root.path());
    let runtime = shared(runtime);
    let own = DeskSelection {
        agent: Some(AdapterId::CODEX),
        model: Some("gpt-5".into()),
        effort: Some("high".into()),
        profile: None,
    };
    assert_eq!(runtime.lock().unwrap().desk_bot_own("hide"), own);
    copied(&runtime, Some(AdapterId::CODEX));
    {
        let mut guard = runtime.lock().unwrap();
        assert!(event(
            &mut guard,
            "desk_select",
            json!({"agent": "claude", "model": "opus", "effort": "low"})
        ));
        post(&mut guard, None, "once on claude").unwrap();
        let send = sent(&received);
        assert_eq!(
            (send.adapter, send.model.as_deref()),
            (AdapterId::CLAUDE, Some("opus"))
        );
        assert_eq!(guard.desk_selection("hide"), &own, "the box is back");
    }
    let (runtime, received) = restart(root.path(), runtime);
    assert_eq!(
        runtime.lock().unwrap().desk_bot_own("hide"),
        own,
        "and stays so"
    );

    // Settings › 봇 names no agent (mission-135): a `default_agent` there,
    // as an older window sent, moves nothing; the bot's ⚙ moves the three
    // together, and its copy.
    {
        let mut guard = runtime.lock().unwrap();
        event(
            &mut guard,
            "desk_settings_set",
            json!({"default_agent": "claude"}),
        );
        assert_eq!(guard.desk_bot_own("hide"), own);
        call(
            &mut guard,
            json!({"bot_edit": {"id": "hide", "agent": "claude"}}),
        )
        .unwrap();
        assert_eq!(
            guard.desk_bot_own("hide"),
            agent_only(Some(AdapterId::CLAUDE))
        );
    }
    copied(&runtime, Some(AdapterId::CLAUDE));
    // Cleared there, the bot has no agent of its own: a post's pick stays
    // in the box and never becomes its own, across a start too.
    {
        let mut guard = runtime.lock().unwrap();
        call(
            &mut guard,
            json!({"bot_edit": {"id": "hide", "agent": null}}),
        )
        .unwrap();
        assert!(event(
            &mut guard,
            "desk_select",
            json!({"agent": "claude", "model": "opus"})
        ));
        post(&mut guard, None, "on claude").unwrap();
        assert_eq!(sent(&received).adapter, AdapterId::CLAUDE);
        assert_eq!(guard.desk_bot_own("hide"), DeskSelection::default());
        assert_eq!(bots(&guard)[0]["agent"], Value::Null);
    }
    copied(&runtime, None);
    let (runtime, _received) = restart(root.path(), runtime);
    assert_eq!(
        runtime.lock().unwrap().desk_bot_own("hide"),
        DeskSelection::default()
    );
}

/// B8, review round 3: what an older Hide did to `desk.json`'s default
/// agent, changed or cleared, is the default bot's agent at the next start,
/// with no model or effort; what this build was writing when a stop cut it
/// short, at any of its writes, keeps the record and is written again.
#[test]
fn a_start_tells_a_cut_copy_from_an_older_hide_s_change() {
    let root = tempfile::tempdir().unwrap();
    let codex = Some(AdapterId::CODEX);
    let claude = Some(AdapterId::CLAUDE);
    let gemini = Some(AdapterId::ANTIGRAVITY);
    let own = DeskSelection {
        agent: codex,
        model: Some("gpt-5".into()),
        effort: Some("high".into()),
        profile: None,
    };
    // Each case: what the record, the copy, `copied` and `copying` were
    // when a stop came, and what the default bot's own is after a start.
    let cases = [
        // Only the record's write landed.
        ("record only", codex, claude, claude, None, own.clone()),
        // The copy landed but not that it was written.
        (
            "copy unconfirmed",
            codex,
            codex,
            claude,
            Some(codex),
            own.clone(),
        ),
        // Two edits in a row: the first's copy landed, the second's record.
        (
            "two edits",
            codex,
            claude,
            gemini,
            Some(claude),
            own.clone(),
        ),
        // An older Hide changed it.
        (
            "older changed",
            codex,
            gemini,
            codex,
            None,
            agent_only(gemini),
        ),
        // An older Hide cleared it.
        (
            "older cleared",
            codex,
            None,
            codex,
            None,
            DeskSelection::default(),
        ),
    ];
    for (case, record, copy, copied_as, copying, expected) in cases {
        let root = root.path().join(case.replace(' ', "-"));
        let (mut runtime, _received) = started(&root);
        let hide = runtime.desk.bots.list.get_mut("hide").unwrap();
        hide.agent = record;
        hide.model.clone_from(&own.model);
        hide.effort.clone_from(&own.effort);
        runtime.desk.bots.list.copy = Some(crate::desk::bots::DefaultCopy {
            copied: copied_as,
            copying: copying.map(|agent| crate::desk::bots::Copying { agent }),
        });
        runtime.desk_bots_save().unwrap().wait(DISK).unwrap();
        runtime.desk.stored.settings.default_agent = copy;
        runtime.save_desk_written().unwrap().wait(DISK).unwrap();
        drop(runtime);

        let (runtime, _received) = started(&root);
        let runtime = shared(runtime);
        assert_eq!(
            runtime.lock().unwrap().desk_bot_own("hide"),
            expected,
            "{case}"
        );
        copied(&runtime, expected.agent);
        let (runtime, _received) = restart(&root, runtime);
        assert_eq!(
            runtime.lock().unwrap().desk_bot_own("hide"),
            expected,
            "{case} again"
        );
    }
}

#[test]
fn a_late_default_agent_copy_keeps_the_newer_bundle_on_restart() {
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;

    type Gate = (AdapterId, Sender<()>, Receiver<()>);
    static GATES: Mutex<Vec<Gate>> = Mutex::new(Vec::new());
    fn gated_encode(stored: &crate::desk::Stored) -> Result<Vec<u8>, String> {
        let gate = {
            let mut gates = GATES.lock().unwrap();
            gates
                .iter()
                .position(|(agent, _, _)| Some(*agent) == stored.settings.default_agent)
                .map(|index| gates.remove(index))
        };
        if let Some((_, entered, release)) = gate {
            let _ = entered.send(());
            release
                .recv_timeout(DISK)
                .map_err(|error| error.to_string())?;
        }
        Ok(crate::desk::encode_for_test(stored))
    }

    let root = tempfile::tempdir().unwrap();
    let (runtime, _received) = started(root.path());
    let runtime = shared(runtime);
    call(
        &mut runtime.lock().unwrap(),
        json!({"bot_edit": {"id": "hide", "agent": "claude"}}),
    )
    .unwrap();
    copied(&runtime, Some(AdapterId::CLAUDE));
    let desk = hide_kit::layout::desk_store(&state(root.path()));
    let bots = hide_kit::layout::desk_bots_store(&state(root.path()));
    let (entered_b, held_b) = mpsc::channel();
    let (release_b, gate_b) = mpsc::channel();
    let (entered_c, held_c) = mpsc::channel();
    let (release_c, gate_c) = mpsc::channel();
    GATES.lock().unwrap().extend([
        (AdapterId::CODEX, entered_b, gate_b),
        (AdapterId::ANTIGRAVITY, entered_c, gate_c),
    ]);
    {
        let mut guard = runtime.lock().unwrap();
        guard.desk.store = Some(crate::desk::DeskStore::with_encoder(
            desk.clone(),
            gated_encode,
        ));
        make(&mut guard, json!({"name": "Delete separately"})).unwrap();
        call(
            &mut guard,
            json!({"bot_edit": {"id": "hide", "agent": "codex"}}),
        )
        .unwrap();
    }
    held_b.recv_timeout(DISK).unwrap();

    // A blocked compatibility writer must leave edits and other bots' deletes live.
    {
        let mut guard = runtime.lock().unwrap();
        delete(&mut guard, "b1").unwrap();
        call(
            &mut guard,
            json!({"bot_edit": {
                "id": "hide", "agent": AdapterId::ANTIGRAVITY.as_str(),
                "model": "next-model", "effort": "high"
            }}),
        )
        .unwrap();
    }
    wait_for("the unrelated bot's record to go", || {
        runtime.lock().unwrap().desk.bots.list.get("b1").is_none()
    });

    // Hold the first disk write beyond its 10 s reporting deadline and
    // verify that no new compatibility target can replace it meanwhile.
    assert_eq!(
        held_c.recv_timeout(Duration::from_secs(12)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    let before_release = crate::desk::bots::restore(&bots, &crate::desk::Stored::default());
    release_b.send(()).unwrap();
    held_c.recv_timeout(DISK).unwrap();
    assert_eq!(
        crate::desk::DeskStore::new(desk.clone())
            .restore()
            .settings
            .default_agent,
        Some(AdapterId::CODEX),
        "the late first copy has reached disk and the second is held"
    );

    // Open the exact bytes a stop between these writes would leave.
    let cut = root.path().join("cut");
    std::fs::create_dir_all(desk_folder(&cut)).unwrap();
    std::fs::copy(desk, hide_kit::layout::desk_store(&state(&cut))).unwrap();
    std::fs::copy(bots, hide_kit::layout::desk_bots_store(&state(&cut))).unwrap();
    let (resumed, _received) = started(&cut);
    assert_eq!(
        resumed.desk_bot_own("hide"),
        DeskSelection {
            agent: Some(AdapterId::ANTIGRAVITY),
            model: Some("next-model".into()),
            effort: Some("high".into()),
            profile: None,
        }
    );
    assert_eq!(
        before_release.list.copy.unwrap().copying.unwrap().agent,
        Some(AdapterId::CODEX)
    );
    release_c.send(()).unwrap();
    copied(&runtime, Some(AdapterId::ANTIGRAVITY));
}

/// B25, review round 2: a bot's folder that is a link to another folder,
/// or sits under a bots folder that is one, is not its own, so its Memory
/// is never turned on for that folder's project.
#[test]
fn a_bot_folder_that_is_a_link_keeps_its_memory_off() {
    for linked in ["bot", "bots"] {
        let root = tempfile::tempdir().unwrap();
        let other = root.path().join("notes");
        let bots_dir = desk_folder(root.path()).join("bots");
        std::fs::create_dir_all(&other).unwrap();
        if linked == "bots" {
            std::fs::create_dir_all(desk_folder(root.path())).unwrap();
            hide_platform::fs::link::create_link(&other, &bots_dir).unwrap();
        } else {
            std::fs::create_dir_all(&bots_dir).unwrap();
            hide_platform::fs::link::create_link(&other, &bots_dir.join("b1")).unwrap();
        }
        a_borrowed_folder_keeps_its_memory_off(root.path());
    }
}

/// B25, B28, review round 3: with the bots' folder a link to another folder
/// that holds a folder of the bot's id, the bot's Memory stays off, its
/// sessions get no working folder there, and its delete leaves that folder
/// and everything in it.
#[test]
fn a_bot_never_makes_uses_or_removes_a_folder_a_link_lends_it() {
    let root = tempfile::tempdir().unwrap();
    let other = root.path().join("notes");
    std::fs::create_dir_all(other.join("b1")).unwrap();
    std::fs::write(other.join("b1").join("keep.md"), "mine").unwrap();
    std::fs::create_dir_all(desk_folder(root.path())).unwrap();
    hide_platform::fs::link::create_link(&other, &desk_folder(root.path()).join("bots")).unwrap();
    let runtime = a_borrowed_folder_keeps_its_memory_off(root.path());
    assert!(matches!(
        crate::desk::bots::bot_folder(&desk_folder(root.path()), "b1", true),
        Err(crate::desk::bots::FolderRefused::NotOwn(_))
    ));
    // The next start reads the bot from disk once the first runtime has
    // stopped (issue #3508).
    let (runtime, _received) = restart(root.path(), runtime);
    delete(&mut runtime.lock().unwrap(), "b1").unwrap();
    wait_for("the record to go", || {
        runtime.lock().unwrap().desk.bots.list.get("b1").is_none()
    });
    assert_eq!(
        std::fs::read_to_string(other.join("b1").join("keep.md")).unwrap(),
        "mine"
    );
    assert!(
        desk_folder(root.path()).join("bots").exists(),
        "the link stays too"
    );
}

/// A made bot's own folder is made owner-only, name by name, and read back
/// as the machine spells it; without making, one not there is none.
#[test]
fn a_bot_s_own_folder_is_made_under_desk_s_folder() {
    let root = tempfile::tempdir().unwrap();
    let desk = desk_folder(root.path());
    std::fs::create_dir_all(&desk).unwrap();
    assert_eq!(crate::desk::bots::bot_folder(&desk, "b1", false), Ok(None));
    let made = crate::desk::bots::bot_folder(&desk, "b1", true)
        .unwrap()
        .unwrap();
    assert_eq!(
        made,
        hide_platform::fs::identity::canonical(&desk)
            .unwrap()
            .join("bots")
            .join("b1")
    );
    assert!(made.is_dir());
    assert_eq!(
        crate::desk::bots::bot_folder(&desk, "b1", false),
        Ok(Some(made))
    );
    assert!(crate::desk::bots::bot_folder(&desk, "hide", true).is_err());
}

/// The runtime that made bot `b1` on `root`, its Memory refused, for a
/// caller that starts again on the same folder.
fn a_borrowed_folder_keeps_its_memory_off(root: &Path) -> Arc<Mutex<Runtime>> {
    let (runtime, _received) = started(root);
    let runtime = shared(runtime);
    make(
        &mut runtime.lock().unwrap(),
        json!({"name": "Borrower", "memory": true}),
    )
    .unwrap();
    wait_for("the refusal on the bot", || {
        bots(&runtime.lock().unwrap())[1]["memory_problem"] == "desk_bot_memory_not_own"
    });
    assert!(memory_on(root).is_none_or(|on| on.is_empty()));
    assert!(
        runtime
            .lock()
            .unwrap()
            .desk
            .bots
            .list
            .get("b1")
            .unwrap()
            .memory_project
            .is_none()
    );
    runtime
}

/// B25, review round 2: a delete takes a bot's Memory only when the project
/// it kept is the bot's own folder's, so a record that names another
/// folder's project, as a file edited or written by another build may,
/// leaves that Memory on.
#[test]
fn a_delete_leaves_a_memory_its_bot_s_folder_does_not_own() {
    for tamper in ["root", "id"] {
        a_tampered_memory_stays_on_after_its_bot_s_delete(tamper);
    }
}

fn a_tampered_memory_stays_on_after_its_bot_s_delete(tamper: &str) {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _received) = started(root.path());
    let runtime = shared(runtime);
    make(
        &mut runtime.lock().unwrap(),
        json!({"name": "Keeper", "memory": true}),
    )
    .unwrap();
    wait_for("its Memory to be on", || {
        memory_on(root.path()).is_some_and(|on| on.len() == 1)
    });
    wait_for("the Memory turn to end", || {
        let guard = runtime.lock().unwrap();
        let kept = guard.desk.bots.list.get("b1").unwrap();
        kept.memory_project.is_some() && guard.desk.bots.files.idle()
    });
    {
        let mut guard = runtime.lock().unwrap();
        let bot = guard.desk.bots.list.get_mut("b1").unwrap();
        let kept = bot.memory_project.as_mut().unwrap();
        if tamper == "root" {
            kept.root = "/elsewhere/notes".into();
        } else {
            kept.id = "another-project".into();
        }
        delete(&mut guard, "b1").unwrap();
    }
    wait_for("the record to go", || {
        runtime.lock().unwrap().desk.bots.list.get("b1").is_none()
    });
    assert_eq!(memory_on(root.path()).map(|on| on.len()), Some(1));
}

/// B9: a Hide Bot thread's session that names no project starts in the
/// newest registered project the operator's words in the thread name with
/// `@`, else its bot's default project; a Git project starts as any spawn
/// in one does, on the branch the spawn names; another machine and any
/// other caller are left to the spawn's own rule.
#[test]
fn a_thread_s_session_starts_in_the_project_its_words_name_else_its_bot_s() {
    let checkout = |id: &str, path: &str| crate::runtime::tests::checkout(id, id, path, None);
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = Some(8);
    let mut app = crate::runtime::tests::workspace(
        "ws-app",
        "app",
        "/work/app",
        vec![checkout("ws-app", "/work/app")],
    );
    app.is_git = true;
    let api = crate::runtime::tests::workspace(
        "ws-api",
        "api",
        "/work/api",
        vec![checkout("ws-api", "/work/api")],
    );
    runtime.snapshot.navigator.workspaces = vec![app, api];
    // What this machine's node says of the folder project's path.
    let mut facts = hide_node_link::catalog::PathFacts::default();
    facts.paths.insert(
        "/work/api".into(),
        hide_node_link::catalog::PathFact {
            comparison: "/work/api".into(),
            exists: true,
            project: Some(hide_project::ProjectFacts {
                root: "/work/api".into(),
                checkout_root: "/work/api".into(),
                kind: hide_project::ProjectKind::Folder,
                branch: None,
                linked_worktree: false,
            }),
            project_unread: None,
            repository: None,
        },
    );
    runtime.catalog_paths = Arc::new(crate::workspace::PathIndex::new(facts));
    assert_eq!(
        make(&mut runtime, json!({"name": "Ops", "project": "ws-none"})).unwrap_err(),
        "desk_bot_project_unknown"
    );
    make(&mut runtime, json!({"name": "Ops", "project": "ws-app"})).unwrap();
    let node = crate::node::TEST_NODE;
    let place = |runtime: &mut Runtime, thread: u64, branch: Option<&str>| {
        let asked =
            runtime.desk_bot_place(&crate::delivery::Actor::desk_thread(thread, node), None);
        runtime.spawn_place(
            &crate::desk::desk_context(node),
            None,
            None,
            asked,
            branch,
            false,
        )
    };

    post(&mut runtime, Some("b1"), "deploy").unwrap();
    assert_eq!(
        place(&mut runtime, 1, Some("fix/deploy")),
        Ok("/work/app".into()),
        "its bot's Git project, on the branch it names"
    );
    assert_eq!(
        place(&mut runtime, 1, None),
        Err(crate::coordination::refusal(
            "spawn_repo_required",
            "/work/app is a Git project"
        )),
        "a Git project takes a branch, as every spawn in one does"
    );

    // The message being answered names another project: it wins; a folder
    // no project is, or no project named, is the bot's own.
    let named = |path: &str, name: &str| json!({"kind": "project", "id": path, "name": name});
    call(
        &mut runtime,
        json!({"send": {"text": "@project(/work/api api) too", "bot": "b1",
            "mentions": [named("/work/api", "api")]}}),
    )
    .unwrap();
    assert_eq!(place(&mut runtime, 2, None), Ok("/work/api".into()));
    call(
        &mut runtime,
        json!({"send": {"text": "@project(/gone gone) now", "bot": "b1",
            "mentions": [named("/gone", "gone")]}}),
    )
    .unwrap();
    assert_eq!(
        place(&mut runtime, 3, Some("fix/gone")),
        Ok("/work/app".into()),
        "an unregistered folder is passed over for the bot's own"
    );
    // A later message that names none: the earlier one's project was that
    // message's alone.
    let body = runtime.desk.threads.body_mut(2).unwrap();
    let id = body.conversation.next_id();
    body.conversation.push(crate::model::DeskItem::User {
        id,
        text: "and the rest".into(),
        at_ms: 1,
        mentions: Vec::new(),
        attachments: Vec::new(),
        author: Default::default(),
        intent: None,
        spoken: false,
        call: None,
    });
    assert_eq!(
        place(&mut runtime, 2, Some("fix/rest")),
        Ok("/work/app".into())
    );

    // Another machine's spawn, or a caller that is no thread, keeps its own
    // rule.
    let thread = crate::delivery::Actor::desk_thread(1, node);
    assert_eq!(runtime.desk_bot_place(&thread, Some("other-node")), None);
    let pane = crate::delivery::Actor::hide("someone", node);
    assert_eq!(runtime.desk_bot_place(&pane, None), None);

    runtime.snapshot.navigator.workspaces.clear();
    runtime.compose_desk_sections();
    assert_eq!(
        bots(&runtime)[1]["project"],
        json!({"id": "ws-app", "name": "app", "gone": true})
    );
    assert_eq!(runtime.desk_bot_place(&thread, None), None);
}

/// B9 through admission: a thread of a bot whose default project is a Git
/// project asks, from its seat, for a session naming no project; with the
/// branch it names the start is admitted in that project on that branch,
/// and with none it is refused as every spawn in a Git project is, whose
/// next action says to name a branch.
#[test]
fn a_thread_s_session_in_its_bot_s_git_project_is_admitted_on_its_branch() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    let mut app = crate::runtime::tests::workspace(
        "ws-app",
        "app",
        "/work/app",
        vec![crate::runtime::tests::checkout(
            "ws-app",
            "ws-app",
            "/work/app",
            None,
        )],
    );
    app.is_git = true;
    runtime.snapshot.navigator.workspaces = vec![app];
    make(&mut runtime, json!({"name": "Ops", "project": "ws-app"})).unwrap();
    post(&mut runtime, Some("b1"), "deploy").unwrap();
    let (_worker, client) = crate::delivery::worker::Worker::store(
        std::sync::Weak::new(),
        crate::handle::ChangeNotifier::noop(),
        root.path().join("delivery.json"),
    )
    .unwrap();
    runtime.install_delivery_client(client);
    let seat = runtime.desk.test_seat_mut();
    seat.host.open = true;
    seat.grant = Some(super::super::TEST_DESK_GRANT);
    seat.thread = Some(1);
    let node = crate::node::TEST_NODE;
    let spawn = |intent: &str, branch: Option<&str>| crate::delivery::Command::Agents {
        command: crate::coordination::Command::Spawn {
            pick: None,
            mission: None,
            plan_node: None,
            plan: None,
            parent: None,
            machine: None,
            name: "deployer".into(),
            intent: intent.into(),
            kind: "codex".into(),
            repo: None,
            branch: branch.map(str::to_owned),
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            task: None,
            brief: None,
            beside: false,
            group: None,
            profile: None,
        },
    };
    let mut prepare = |intent: &str, branch: Option<&str>| {
        runtime.prepare_delivery(
            node,
            &super::super::test_desk_caller(),
            &crate::desk::desk_context(node),
            None,
            spawn(intent, branch),
        )
    };
    let admitted = prepare("deploy", Some("fix/deploy")).expect("admitted");
    assert_eq!(
        admitted.spawn_place(),
        Some(("/work/app", Some("fix/deploy")))
    );
    assert_eq!(
        prepare("deploy-bare", None).err().as_deref(),
        Some(
            crate::coordination::refusal("spawn_repo_required", "/work/app is a Git project")
                .as_str()
        )
    );
}

/// B25, B26, D-17: a made bot's session opens in its own folder and is
/// told its name and words, the same for every agent, with its Memory read
/// by the project it was turned on as; off, no Memory goes and what it
/// kept stays; the default bot keeps Desk's folder and tells nothing more.
#[test]
fn a_made_bot_s_session_opens_in_its_folder_with_its_words_and_memory() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, received) = started(root.path());
    let runtime = shared(runtime);
    let folder = desk_folder(root.path()).join("bots").join("b1");
    {
        let mut guard = runtime.lock().unwrap();
        // A thread per agent below, and the two posts after them.
        guard.desk.stored.settings.threads_cap = Some(AdapterId::all().count() as u16 + 2);
        make(
            &mut guard,
            json!({"name": "Writer", "words": "Keep it short.",
                "answer_style": "Speak casually.", "memory": true}),
        )
        .unwrap();
    }
    wait_for("its Memory to be on", || {
        memory_on(root.path()).is_some_and(|on| on.len() == 1)
    });
    let memory = runtime
        .lock()
        .unwrap()
        .desk
        .bots
        .list
        .get("b1")
        .unwrap()
        .memory_project
        .clone()
        .unwrap();
    assert_eq!(
        memory.root,
        hide_platform::path::to_wire_lossy(
            &hide_platform::fs::identity::canonical(&folder).unwrap()
        )
    );
    assert_eq!(memory_on(root.path()), Some(vec![memory.id.clone()]));
    let mut guard = runtime.lock().unwrap();
    for adapter in AdapterId::all() {
        call(
            &mut guard,
            json!({"bot_edit": {"id": "b1", "agent": adapter.as_str()}}),
        )
        .unwrap();
        post(&mut guard, Some("b1"), "a note").unwrap();
        let send = sent(&received);
        assert_eq!(send.adapter, adapter);
        assert_eq!(send.bot.made.as_deref(), Some("b1"));
        assert_eq!(send.bot.brief.name.as_deref(), Some("Writer"));
        assert_eq!(send.bot.brief.words, "Keep it short.");
        assert_eq!(send.bot.brief.answer_style, "Speak casually.");
        let read = send.bot.memory.clone().expect("its Memory is on");
        assert_eq!(read.memory, memory);
    }

    call(
        &mut guard,
        json!({"bot_edit": {"id": "b1", "memory": false}}),
    )
    .unwrap();
    post(&mut guard, Some("b1"), "no memory").unwrap();
    assert!(sent(&received).bot.memory.is_none());
    drop(guard);
    wait_for("its Memory to be off", || {
        memory_on(root.path()).is_some_and(|on| on.is_empty())
    });
    let store =
        hide_memory::MemoryStore::open_read_only(&hide_memory::database_path(&state(root.path())))
            .unwrap();
    assert!(
        store.project_state(&memory.id).is_ok(),
        "what it kept stays"
    );

    let mut guard = runtime.lock().unwrap();
    post(&mut guard, None, "Hide's").unwrap();
    let send = sent(&received);
    assert_eq!(send.bot.made, None);
    // Hide's own brief adds nothing of its own, and names the other bot it
    // can call with its role (PRD bot-to-bot-talk 4), never with how that
    // one answers (mission-181 decision 1).
    assert_eq!(
        send.bot.brief,
        hide_desk::BotBrief {
            others: vec![hide_desk::OtherBot {
                device: None,
                id: "b1".into(),
                name: "Writer".into(),
                role: Some("Keep it short.".into()),
            }],
            ..hide_desk::BotBrief::default()
        }
    );
}

/// B25: the default bot also turns on a Memory project and reads it for
/// new sessions. Its existing working folder determines the project.
#[test]
fn the_default_bot_switches_and_reads_memory_of_its_working_folder() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _) = started(root.path());
    let runtime = shared(runtime);
    let edit = |runtime: &mut Runtime, on| {
        call(runtime, json!({"bot_edit": {"id": "hide", "memory": on}})).unwrap();
    };
    edit(&mut runtime.lock().unwrap(), true);
    wait_for("the default bot's Memory to be on", || {
        memory_on(root.path()).is_some_and(|on| on.len() == 1)
    });
    let (runtime, received) = restart(root.path(), runtime);
    let mut guard = runtime.lock().unwrap();
    guard.desk.stored.settings.threads_cap = Some(2);
    post(&mut guard, None, "first after restart").unwrap();
    let send = sent(&received);
    assert!(send.bot.made.is_none());
    let memory = send
        .bot
        .memory
        .expect("the seat reads the bot's Memory")
        .memory;
    let work = hide_desk::adapter::work_dir(&desk_folder(root.path()));
    let work = hide_platform::fs::identity::canonical(&work).unwrap();
    assert_eq!(memory.root, hide_platform::path::to_wire_lossy(&work));
    assert_eq!(memory_on(root.path()), Some(vec![memory.id.clone()]));

    edit(&mut guard, false);
    post(&mut guard, None, "without Memory").unwrap();
    assert!(sent(&received).bot.memory.is_none());
    drop(guard);
    wait_for("the default bot's Memory to be off", || {
        memory_on(root.path()).is_some_and(|on| on.is_empty())
    });
    let store =
        hide_memory::MemoryStore::open_read_only(&hide_memory::database_path(&state(root.path())))
            .unwrap();
    assert!(
        store.project_state(&memory.id).is_ok(),
        "what it kept stays"
    );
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

/// B28, D-16, D-39: the sessions a bot's threads started count as running
/// for it, one that took a mission as Conductor among them; deleting it
/// takes its threads out of every list and every message at once, and once
/// they are let go the sessions run on as the operator's.
#[test]
fn a_deleted_bot_s_sessions_become_the_operator_s_and_its_threads_go_with_every_chip_naming_one_gone()
 {
    let root = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new(root.path());
    let child = fixture.ledger.agents.last().unwrap().id.clone();
    let runtime = &mut fixture.runtime;
    make(runtime, json!({"name": "Fixer"})).unwrap();
    // Thread 1 is the made bot's, and the session it started is its work.
    runtime.desk.threads.parts_mut(1).unwrap().0.bot = Some("b1".into());
    assert_eq!(runtime.bot_work_kept().len(), 1);
    runtime.compose_desk_sections();
    assert_eq!(bots(runtime)[1]["running"], 1);
    assert_eq!(bots(runtime)[1]["threads"], 1);
    // Conducting a mission changes neither the parent nor its work count.
    let mut mission = crate::missions::tests::mission();
    mission.conductor.agent_id = Some(child);
    runtime.missions.book.missions.push(mission);
    runtime.compose_desk_sections();
    assert_eq!(runtime.bot_work_kept().len(), 1);
    assert_eq!(bots(runtime)[1]["running"], 1);
    runtime.missions.book.missions.clear();
    // Hide's thread names the bot's: its chip reads as gone once the bot is (B15).
    let chip = json!([{"kind": "thread", "id": "1", "name": "fix"}]);
    let naming = call(
        runtime,
        json!({"send": {"text": "@fix 이어서", "mentions": chip}}),
    )
    .unwrap();
    let naming = naming["thread"].as_u64().unwrap();

    // What thread 1 started and opened is the bot's work in its 개요.
    assert_eq!(runtime.desk_thread_bot(1).as_deref(), Some("b1"));

    assert_eq!(delete(runtime, "b1"), Ok(json!({"bot": "b1"})));
    assert_eq!(bots(runtime).len(), 1, "it left every list at once");
    assert_eq!(
        runtime.desk_thread_bot(1),
        None,
        "while the delete lets the thread go, its work is in no room's 개요, Hide's neither (B21, B51)"
    );
    let numbers: Vec<Value> = rows(runtime)
        .iter()
        .map(|row| row["number"].clone())
        .collect();
    assert_eq!(numbers, vec![json!(naming)], "and its threads with it");
    assert_eq!(
        call(runtime, json!({"send": {"thread": 1, "text": "late"}})).unwrap_err(),
        "thread_not_found"
    );
    assert_eq!(delete(runtime, "b1").unwrap_err(), "desk_bot_unknown");

    // The worker's second step, once the mark is on disk.
    let _ = runtime.desk_bot_drop_threads("b1");
    runtime.compose_desk_sections();
    assert!(runtime.desk.threads.line(1).is_none());
    assert!(
        runtime.bot_work_kept().is_empty(),
        "the session is the operator's"
    );
    assert!(runtime.desk.seats.of(1).is_none());
    assert_eq!(
        runtime.desk_thread_bot(1),
        None,
        "nor once its line is gone"
    );
    runtime.desk_bot_deleted("b1");
    assert!(runtime.desk.bots.list.get("b1").is_none());
    let page = call(runtime, json!({"read": {"thread": naming}})).unwrap();
    assert_eq!(
        page["gone_threads"],
        json!([1]),
        "the deleted bot's thread chip"
    );
}

/// An older parentless start has no place in a bot's count.
#[test]
fn a_legacy_handoff_does_not_count_for_the_bot() {
    let root = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new(root.path());
    let thread = fixture
        .ledger
        .agents
        .iter()
        .find(|agent| matches!(ParentSeat::of(agent), ParentSeat::Thread(1)))
        .unwrap()
        .id
        .clone();
    let child = fixture.ledger.agents.last().unwrap().clone();
    let agent = |id: &str, parent: Option<&str>, origin: Option<&str>, pane: &str| AgentRecord {
        id: id.into(),
        parent: parent.map(str::to_owned),
        origin: origin.map(str::to_owned),
        forked: false,
        ended: false,
        actor: crate::delivery::Actor {
            pane_id: pane.into(),
            name: pane.into(),
            ..child.actor.clone()
        },
        ..child.clone()
    };
    fixture
        .ledger
        .agents
        .push(agent("conductor", None, Some(&thread), "c:p1"));
    fixture
        .ledger
        .agents
        .push(agent("worker", Some("conductor"), None, "c:p2"));
    let runtime = &mut fixture.runtime;
    let ledger = std::sync::Arc::new(fixture.ledger.clone());
    runtime.hide_started = crate::coordination::started::hide_started(&ledger);
    make(runtime, json!({"name": "Planner"})).unwrap();
    runtime.desk.threads.parts_mut(1).unwrap().0.bot = Some("b1".into());
    runtime.compose_desk_sections();
    assert_eq!(bots(runtime)[1]["running"], 1, "just its child");
    assert_eq!(
        runtime.bot_work_kept().len(),
        1,
        "the Conductor is the operator's"
    );
    let mut mission = crate::missions::tests::mission();
    mission.conductor.agent_id = Some("conductor".into());
    assert!(runtime.conductor_thread(&mission.conductor.actor).is_none());
}

/// B28, review round 1: a delete is steps that each wait for the disk, and
/// a stop after its mark is finished by the next start from what is on
/// disk: its threads' index line and file, its Memory by the project it was
/// turned on as, its folder and its picture go, and its record last;
/// another bot's thread stays.
#[test]
fn a_delete_a_stop_cut_short_is_finished_from_the_disk_by_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let folder = desk_folder(root.path()).join("bots").join("b1");
    let files = hide_kit::layout::desk_attachments(&state(root.path()));
    let picture = files.join("face.png");
    let threads_dir = hide_kit::layout::desk_threads_dir(&state(root.path()));

    // A first run makes the bot with its Memory, picture and a thread.
    let (runtime, _received) = started(root.path());
    let runtime = shared(runtime);
    {
        let mut guard = runtime.lock().unwrap();
        guard.desk.stored.settings.threads_cap = Some(2);
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(&picture, b"png").unwrap();
        let face = json!({"name": "face.png", "bytes": 3, "path": picture});
        make(
            &mut guard,
            json!({"name": "Gone", "memory": true, "photo_file": face}),
        )
        .unwrap();
        post(&mut guard, Some("b1"), "its").unwrap();
        post(&mut guard, None, "Hide's").unwrap();
    }
    wait_for("its Memory to be on", || {
        memory_on(root.path()).is_some_and(|on| on.len() == 1)
    });
    std::fs::write(folder.join("note.md"), "kept").unwrap();
    stop(runtime);
    assert!(threads_dir.join("1.json").exists());

    // A second run marks the delete, and stops before the worker runs.
    let (mut runtime, _received) = started(root.path());
    delete(&mut runtime, "b1").unwrap();
    runtime
        .desk
        .threads
        .bots_written()
        .unwrap()
        .wait(std::time::Duration::from_secs(30))
        .unwrap();
    drop(runtime);
    assert!(folder.exists() && picture.exists());
    assert_eq!(memory_on(root.path()).map(|on| on.len()), Some(1));

    // The next start finishes it.
    let (runtime, _received) = started(root.path());
    let runtime = shared(runtime);
    wait_for("the record to go", || {
        runtime.lock().unwrap().desk.bots.list.get("b1").is_none()
    });
    assert!(!folder.exists(), "its folder");
    assert!(!picture.exists(), "its picture");
    assert_eq!(memory_on(root.path()), Some(Vec::new()), "its Memory");
    assert!(!threads_dir.join("1.json").exists(), "its thread's file");
    let numbers: Vec<Value> = rows(&runtime.lock().unwrap())
        .iter()
        .map(|row| row["number"].clone())
        .collect();
    assert_eq!(numbers, [json!(2)]);
    stop(runtime);
    let (runtime, _received) = started(root.path());
    assert!(
        runtime.desk.bots.list.get("b1").is_none(),
        "the record left the file"
    );
    assert!(
        runtime.desk.threads.line(1).is_none(),
        "and its line the index"
    );
}

#[test]
fn restored_invalid_bot_ids_never_reach_a_folders_delete() {
    let root = tempfile::tempdir().unwrap();
    let desk = desk_folder(root.path());
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "One"})).unwrap();
    make(&mut runtime, json!({"name": "Two"})).unwrap();
    let mut invalid = runtime.desk.bots.list.get("b1").unwrap().clone();
    invalid.deleting = true;
    for id in [
        ".",
        "b1/.",
        "..",
        "",
        "b1\\b2",
        "b0",
        "b01",
        "b+1",
        "b18446744073709551616",
    ] {
        invalid.id = id.into();
        runtime.desk.bots.list.bots.push(invalid.clone());
    }
    runtime.desk_bots_save().unwrap().wait(DISK).unwrap();
    drop(runtime);
    for id in ["b1", "b2"] {
        let path = desk.join("bots").join(id);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("keep"), id).unwrap();
    }

    let (runtime, _received) = started(root.path());
    let runtime = shared(runtime);
    wait_for("bot files work to drain", || {
        runtime.lock().unwrap().desk.bots.files.idle()
    });
    let guard = runtime.lock().unwrap();
    let ids: Vec<_> = guard
        .desk
        .bots
        .list
        .bots
        .iter()
        .map(|bot| bot.id.as_str())
        .collect();
    assert_eq!(ids, ["hide", "b1", "b2"]);
    for id in ["b1", "b2"] {
        assert_eq!(
            std::fs::read_to_string(desk.join("bots").join(id).join("keep")).unwrap(),
            id
        );
    }
}

#[cfg(unix)]
#[test]
fn a_delete_retries_an_unreadable_child_on_restart() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Retry"})).unwrap();
    let folder = desk_folder(root.path()).join("bots").join("b1");
    let child = folder.join("unreadable");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(child.join("file"), "kept until retry").unwrap();
    std::fs::set_permissions(&child, std::fs::Permissions::from_mode(0o000)).unwrap();
    delete(&mut runtime, "b1").unwrap();
    let runtime = shared(runtime);
    wait_for("the first delete attempt to finish", || {
        runtime.lock().unwrap().desk.bots.files.idle()
    });
    // Restore permissions before asserting, so even a failed test can clean up.
    std::fs::set_permissions(&child, std::fs::Permissions::from_mode(0o700)).unwrap();
    let stored = crate::desk::bots::restore(
        &hide_kit::layout::desk_bots_store(&state(root.path())),
        &crate::desk::Stored::default(),
    );
    assert!(stored.list.get("b1").is_some_and(|bot| bot.deleting));
    assert_eq!(
        std::fs::read_to_string(child.join("file")).unwrap(),
        "kept until retry"
    );

    let (runtime, _received) = restart(root.path(), runtime);
    wait_for("the retried delete to remove its record", || {
        runtime.lock().unwrap().desk.bots.list.get("b1").is_none()
    });
    assert!(!folder.exists());
    let (runtime, _received) = restart(root.path(), runtime);
    assert!(runtime.lock().unwrap().desk.bots.list.get("b1").is_none());
}

/// D-36, review round 2: a list at the most a start reads still lets a bot
/// with threads be deleted: its mark then names no thread numbers, and the
/// delete takes the lines that name the bot.
#[test]
fn a_bot_is_deleted_even_when_the_list_is_at_its_bound() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Full"})).unwrap();
    post(&mut runtime, Some("b1"), "its").unwrap();
    let list = &mut runtime.desk.bots.list;
    let mut pad = list.get("b1").unwrap().clone();
    pad.id = "b2".into();
    pad.intent = None;
    pad.words = String::new();
    list.bots.push(pad);
    let room = crate::desk::bots::READ_CAP as usize - list.encoded_bound();
    list.get_mut("b2").unwrap().words = "a".repeat(room);
    assert_eq!(
        list.encoded_bound(),
        crate::desk::bots::READ_CAP as usize,
        "the list is at its bound"
    );
    delete(&mut runtime, "b1").unwrap();
    let marked = runtime.desk.bots.list.get("b1").unwrap();
    assert!(marked.deleting && marked.threads.is_empty());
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
    std::fs::remove_file(hide_kit::layout::desk_bots_store(&state(root.path()))).unwrap();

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
/// added as a project of this machine, by any spelling that reaches it.
#[test]
fn a_bot_s_folder_is_never_a_project() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Notes"})).unwrap();
    let desk = desk_folder(root.path());
    let wire = |path: &Path| hide_platform::path::to_wire_lossy(path);
    let path = wire(&desk.join("bots").join("b1"));
    assert!(runtime.desk_folder_holds(&path));
    assert_eq!(
        runtime.spawn_place(
            &crate::desk::desk_context(crate::node::TEST_NODE),
            None,
            None,
            Some(path.clone()),
            None,
            true,
        ),
        Err("spawn_desk_folder".into())
    );
    assert!(runtime.desk_folder_holds(&format!("{}/bots/../bots/b1/", wire(&desk))));
    assert!(!runtime.desk_folder_holds(&format!("{}-notes", wire(&desk))));
    // The folder with its links followed (`/private/var` for `/var` on
    // macOS) is the same folder, before it is made too.
    assert!(!desk.join("bots").exists());
    let canonical = hide_platform::fs::identity::canonical(root.path())
        .unwrap()
        .join(desk.strip_prefix(root.path()).unwrap());
    assert!(runtime.desk_folder_holds(&wire(&canonical.join("bots"))));
    post(&mut runtime, Some("b1"), "Report").unwrap();
    let actor = crate::delivery::Actor::desk_thread(1, crate::node::TEST_NODE);
    let folder = runtime.desk_work_folder(&actor).unwrap();
    assert_eq!(folder.path().unwrap(), canonical.join("bots").join("b1"));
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

    // Even an innocent spelling is refused if the node follows a link to Desk.
    use crate::node_access::{LinkAnswer, LinkError, NodeLink};
    use std::time::Duration;
    struct Alias(String);
    impl NodeLink for Alias {
        fn call(
            &self,
            call: hide_node_link::protocol::Call,
            _: Duration,
        ) -> Result<LinkAnswer, LinkError> {
            assert!(matches!(
                call,
                hide_node_link::protocol::Call::Registrable { .. }
            ));
            Ok(LinkAnswer::Parsed(json!({"root": self.0, "is_git": false})))
        }
    }
    runtime.own_node = Arc::new(Alias(path));
    let core = Arc::new(Mutex::new(runtime));
    assert_eq!(
        crate::runtime::spawn_folder::prepare(
            &core,
            crate::node::TEST_NODE,
            &wire(&root.path().join("notes")),
            crate::coordination::FolderStart::Open,
            Duration::from_secs(1)
        )
        .err(),
        Some("spawn_desk_folder".into())
    );
}

#[test]
fn conversation_turns_do_not_count_as_work_starts() {
    use super::super::seat::{SeatReport, TurnOutcome};
    use crate::product_analytics::ThreadOpener;

    let room = hide_kit::layout::DESK_CONVERSATION_BASE;
    let root = tempfile::tempdir().unwrap();
    let stats = Arc::new(RecordedStatistics::default());
    let (mut runtime, rx) = started(root.path());
    runtime.install_product_analytics(stats.clone());
    let starts = || {
        stats
            .take()
            .into_iter()
            .filter(|e| matches!(e, Event::DeskThreadStarted { .. }))
            .collect::<Vec<_>>()
    };
    for text in ["first", "second"] {
        call(
            &mut runtime,
            json!({"send":{"text":text,"source":"conversation","intent":text}}),
        )
        .unwrap();
        let talk = sent(&rx);
        assert_eq!(talk.thread, room);
        if text == "first" {
            opened(&mut runtime, talk.adapter);
        }
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: talk.tag,
            outcome: TurnOutcome::Done,
        });
    }
    drop(runtime);
    assert!(
        starts().is_empty(),
        "conversation creation and continued talk count zero"
    );

    let (mut runtime, _rx) = started(root.path());
    runtime.install_product_analytics(stats.clone());
    let job = json!({"send":{"text":"write an outline","start":"new","intent":"outline"}});
    for _ in 0..2 {
        assert_eq!(call(&mut runtime, job.clone()).unwrap()["thread"], 1);
    }
    call(
        &mut runtime,
        json!({"send":{"text":"third","source":"conversation","intent":"third"}}),
    )
    .unwrap();
    drop(runtime);
    assert_eq!(
        starts(),
        [Event::DeskThreadStarted {
            bot: DeskBotKind::Hide,
            opener: ThreadOpener::Operator,
            surface: Some(ActiveSurface::Desktop),
        }]
    );

    let (mut runtime, _rx) = started(root.path());
    runtime.install_product_analytics(stats.clone());
    assert_eq!(call(&mut runtime, job).unwrap()["thread"], 1);
    drop(runtime);
    assert!(
        starts().is_empty(),
        "the restart and replay cannot add a start"
    );
}

/// B52, D-48: making a bot and starting a thread are counted once each,
/// once what they made is on disk, with the closed values alone; a post or
/// a make sent again with its key, before or after a restart, answers what
/// the first made and counts nothing more.
#[test]
fn a_bot_made_and_a_thread_started_count_once_each_across_a_resend_and_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = Some(4);
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    statistics.take();
    let counted = |statistics: &RecordedStatistics, wanted: usize| {
        let seen = std::cell::RefCell::new(Vec::new());
        wait_for("the counts", || {
            seen.borrow_mut().extend(
                statistics
                    .take()
                    .into_iter()
                    .filter(|event| !matches!(event, Event::Active { .. })),
            );
            seen.borrow().len() >= wanted
        });
        seen.into_inner()
    };

    let edit =
        json!({"name": "Secret name", "agent": "codex", "words": "secret", "intent": "make-1"});
    assert_eq!(make(&mut runtime, edit.clone()), Ok(json!({"bot": "b1"})));
    assert_eq!(
        make(&mut runtime, edit.clone()),
        Ok(json!({"bot": "b1"})),
        "sent again"
    );
    assert_eq!(
        counted(&statistics, 1),
        [Event::DeskBotCreated {
            agent: Some(hide_session::Agent::Codex),
            bots: BotCount::Two,
        }]
    );
    let send = |bot: Option<&str>, intent: &str| json!({"send": {"text": "a post", "bot": bot, "intent": intent}});
    assert_eq!(
        call(&mut runtime, send(None, "post-1")),
        Ok(json!({"thread": 1}))
    );
    assert_eq!(
        call(&mut runtime, send(Some("b1"), "post-2")),
        Ok(json!({"thread": 2}))
    );
    assert_eq!(
        call(&mut runtime, send(Some("b1"), "post-2")),
        Ok(json!({"thread": 2}))
    );
    // A refused post counts nothing.
    let _ = post(&mut runtime, Some("b9"), "lost");
    let started_by = |bot| Event::DeskThreadStarted {
        bot,
        opener: crate::product_analytics::ThreadOpener::Operator,
        surface: Some(ActiveSurface::Desktop),
    };
    let events = counted(&statistics, 2);
    assert_eq!(
        events,
        [started_by(DeskBotKind::Hide), started_by(DeskBotKind::Made)]
    );
    for event in events {
        assert!(
            event
                .properties()
                .into_iter()
                .all(|(_, value)| ["hide", "made", "operator", "desktop"].contains(&value))
        );
    }
    drop(runtime);

    let (mut runtime, _received) = started(root.path());
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    assert_eq!(
        call(&mut runtime, send(Some("b1"), "post-2")),
        Ok(json!({"thread": 2}))
    );
    assert_eq!(make(&mut runtime, edit), Ok(json!({"bot": "b1"})));
    assert_eq!(bots(&runtime).len(), 2);
    drop(runtime);
    assert!(
        statistics
            .take()
            .iter()
            .all(|event| matches!(event, Event::Active { .. })),
        "nothing more was counted"
    );
}

/// PRD Hide Bot 2 B12 (M1's `안 읽음으로 표시` and a tile's `모두 읽음으로
/// 표시`), B15: a thread with a reply is made unread again and every thread
/// of a bot read in one event, another bot's left as it was; a thread with
/// no reply has nothing to make unread; the `@` menu names each thread's
/// bot and lists a bot's newest however many threads another bot has.
#[test]
fn a_thread_is_made_unread_a_bot_s_threads_read_and_the_menu_names_their_bot() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Ops"})).unwrap();
    post(&mut runtime, None, "one").unwrap();
    post(&mut runtime, Some("b1"), "two").unwrap();
    post(&mut runtime, Some("b1"), "three").unwrap();
    for thread in [1, 2, 3] {
        let line = runtime.desk.threads.line_mut(thread).unwrap();
        line.last_reply = Some(5);
        line.seen = 5;
    }
    runtime.compose_desk_threads();
    let unread = |runtime: &Runtime| -> Vec<u64> {
        rows(runtime)
            .iter()
            .filter(|row| row["unread"] == true)
            .map(|row| row["number"].as_u64().unwrap())
            .collect()
    };
    assert!(unread(&runtime).is_empty());
    let unseen = |thread: u64| json!({"thread": thread, "unread": true});
    assert!(event(&mut runtime, "desk_thread_seen", unseen(2)));
    assert_eq!(unread(&runtime), [2]);
    assert!(
        !event(&mut runtime, "desk_thread_seen", unseen(2)),
        "already unread"
    );
    runtime.desk.threads.line_mut(1).unwrap().last_reply = None;
    assert!(
        !event(&mut runtime, "desk_thread_seen", unseen(1)),
        "no reply to make unread"
    );

    let line = runtime.desk.threads.line_mut(1).unwrap();
    line.last_reply = Some(5);
    line.seen = 0;
    assert!(event(&mut runtime, "desk_thread_seen", unseen(3)));
    assert_eq!(unread(&runtime), [1, 2, 3]);
    assert!(event(
        &mut runtime,
        "desk_thread_seen",
        json!({"bot": "b1"})
    ));
    assert_eq!(
        unread(&runtime),
        [1],
        "the default bot's thread stays unread"
    );
    assert!(!event(
        &mut runtime,
        "desk_thread_seen",
        json!({"bot": "b9"})
    ));
    assert!(
        !event(
            &mut runtime,
            "desk_thread_seen",
            json!({"thread": 2, "through": 1, "unread": true})
        ),
        "one form at a time"
    );
    // The window's own form is unchanged.
    assert!(event(
        &mut runtime,
        "desk_thread_seen",
        json!({"thread": 1, "through": 5})
    ));
    assert!(unread(&runtime).is_empty());

    // More threads of the default bot than the menu lists of one bot: the
    // made bot's older threads are still listed, each with its bot.
    for _ in 0..crate::model::DESK_MENTION_THREADS {
        runtime.test_new_thread();
    }
    let listed = runtime.desk_mention_threads();
    let of = |bot: &str| listed.iter().filter(|thread| thread.bot == bot).count();
    assert_eq!(of("hide"), crate::model::DESK_MENTION_THREADS);
    assert_eq!(
        listed
            .iter()
            .filter(|thread| thread.bot == "b1")
            .map(|thread| thread.number)
            .collect::<Vec<_>>(),
        [hide_kit::layout::DESK_CONVERSATION_BASE + 1, 3, 2]
    );
}

/// PRD Hide Bot 2 B3, B11: the sidebar's bot section's fold and each
/// room's project filter are the lane's, the same in every window and
/// after a restart; a filter names a live bot and a registered project or one
/// the bot's threads record, a `null` clears it, and a bot's delete takes its
/// filter with it.
#[test]
fn the_bot_section_s_fold_and_each_room_s_filter_are_kept_with_the_lane() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    runtime.snapshot.navigator.workspaces = vec![crate::runtime::tests::workspace(
        "ws-app",
        "app",
        "/work/app",
        vec![crate::runtime::tests::checkout(
            "ws-app",
            "ws-app",
            "/work/app",
            None,
        )],
    )];
    make(&mut runtime, json!({"name": "Ops"})).unwrap();
    let filter = |bot: &str, filter: Value| json!({"bot_filter": {"bot": bot, "filter": filter}});
    let app = json!({"kind": "project", "id": "ws-app"});
    assert!(event(&mut runtime, "desk_lane", filter("b1", app.clone())));
    assert!(event(
        &mut runtime,
        "desk_lane",
        filter("hide", json!({"kind": "no_project"}))
    ));
    assert!(!event(&mut runtime, "desk_lane", filter("b9", app.clone())));
    assert!(!event(
        &mut runtime,
        "desk_lane",
        filter("b1", json!({"kind": "project", "id": "ws-none"}))
    ));
    // A project the catalog no longer lists that one of the bot's threads
    // records is still its threads' filter; another bot's room refuses it.
    let thread = post(&mut runtime, Some("b1"), "옛 일").unwrap()["thread"]
        .as_u64()
        .unwrap();
    let gone = crate::desk::thread_store::ThreadProject {
        id: "ws-gone".into(),
        label: "gone".into(),
    };
    assert!(
        runtime
            .desk
            .threads
            .record_project(thread, gone, &runtime.desk.projects)
    );
    let removed = json!({"kind": "project", "id": "ws-gone"});
    assert!(!event(
        &mut runtime,
        "desk_lane",
        filter("hide", removed.clone())
    ));
    assert!(event(&mut runtime, "desk_lane", filter("b1", removed)));
    assert_eq!(
        runtime.desk.stored.lane.bot_filters.get("b1"),
        Some(&crate::model::DeskBotFilter::Project {
            id: "ws-gone".into()
        })
    );
    assert!(event(&mut runtime, "desk_lane", filter("b1", app.clone())));
    let lane = |runtime: &Runtime| {
        serde_json::to_value(&runtime.snapshot.desk.as_deref().unwrap().lane).unwrap()
    };
    assert_eq!(
        lane(&runtime)["bot_filters"],
        json!({"b1": app, "hide": {"kind": "no_project"}})
    );
    let saved = crate::desk::encode_for_test(&runtime.desk.stored);
    let restored = crate::desk::decode_for_test(&saved).unwrap();
    assert_eq!(
        restored.lane, runtime.desk.stored.lane,
        "a restart keeps both"
    );

    // Mission-168 T1: where the 스레드 tab takes its threads from is kept
    // beside the project filter, which stays in the shape an older Hide
    // reads, and leaves with its bot too.
    let opened = |bot: &str, opened: Value| json!({"bot_opened": {"bot": bot, "opened": opened}});
    let hermes = json!({"kind": "place", "place": "connection", "id": "c1"});
    assert!(event(
        &mut runtime,
        "desk_lane",
        opened("b1", hermes.clone())
    ));
    assert!(event(
        &mut runtime,
        "desk_lane",
        opened("hide", json!({"kind": "automation"}))
    ));
    assert!(!event(
        &mut runtime,
        "desk_lane",
        opened("b9", hermes.clone())
    ));
    // Never the room's own conversation, and no name longer than a place's.
    let room = json!({"kind": "place", "place": "conversation"});
    assert!(!event(&mut runtime, "desk_lane", opened("b1", room)));
    let long = "x".repeat(crate::model::DESK_OPENED_NAME_CHARS + 1);
    let long = json!({"kind": "place", "place": "program", "name": long});
    assert!(!event(&mut runtime, "desk_lane", opened("b1", long)));
    // Both picks in one event, as 개요's source row sends them.
    let both = json!({
        "bot_filter": {"bot": "b1", "filter": null},
        "bot_opened": {"bot": "b1", "opened": hermes.clone()},
    });
    assert!(event(&mut runtime, "desk_lane", both));
    assert!(lane(&runtime)["bot_filters"].get("b1").is_none());
    assert!(event(&mut runtime, "desk_lane", filter("b1", app.clone())));
    assert_eq!(
        lane(&runtime)["bot_filters"],
        json!({"b1": app, "hide": {"kind": "no_project"}}),
        "the project filter keeps its shape"
    );
    assert_eq!(
        lane(&runtime)["bot_opened"],
        json!({"b1": hermes, "hide": {"kind": "automation"}})
    );
    let saved = crate::desk::encode_for_test(&runtime.desk.stored);
    let restored = crate::desk::decode_for_test(&saved).unwrap();
    assert_eq!(restored.lane, runtime.desk.stored.lane);
    assert!(event(
        &mut runtime,
        "desk_lane",
        opened("hide", Value::Null)
    ));
    assert!(lane(&runtime)["bot_opened"].get("hide").is_none());

    delete(&mut runtime, "b1").unwrap();
    assert_eq!(
        lane(&runtime)["bot_filters"],
        json!({"hide": {"kind": "no_project"}})
    );
    assert!(lane(&runtime).get("bot_opened").is_none());
    assert!(event(
        &mut runtime,
        "desk_lane",
        filter("hide", Value::Null)
    ));
    assert!(lane(&runtime).get("bot_filters").is_none());
}

/// Each bot room's right side (operator 2026-12-04: a room comes back as it
/// was left) comes with the room the window names in front (`desk_front`),
/// whose thread's desk comes forward; it is kept per bot and survives a
/// restart, and a deleted thread or bot takes its part with it.
#[test]
fn each_bot_room_s_right_side_is_kept_per_bot_until_its_thread_or_bot_is_deleted() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Ops"})).unwrap();
    post(&mut runtime, None, "first").unwrap();
    post(&mut runtime, Some("b1"), "second").unwrap();
    post(&mut runtime, Some("b1"), "third").unwrap();
    let front = |runtime: &mut Runtime, room: Value| event(runtime, "desk_front", room);
    let sides = |runtime: &Runtime| {
        serde_json::to_value(&runtime.snapshot.desk.as_deref().unwrap().lane).unwrap()["bot_sides"]
            .clone()
    };

    assert!(front(
        &mut runtime,
        json!({"bot": "hide", "thread": 1, "session": "w1:p1", "from": null})
    ));
    assert_eq!(runtime.desk.front, DeskSlot::Thread(1));
    let b1 = json!({"bot": "b1", "thread": 2, "session": null, "from": null});
    assert!(front(&mut runtime, b1.clone()));
    assert_eq!(runtime.desk.front, DeskSlot::Thread(2));
    assert!(
        !front(&mut runtime, b1),
        "the same room again moves nothing"
    );
    assert!(event(
        &mut runtime,
        "desk_lane",
        json!({"glance_fold": {"bot": "b1", "folded": true}})
    ));
    // A thread that left and a pane id past its bound are refused whole.
    assert!(!front(&mut runtime, json!({"bot": "hide", "thread": 9})));
    assert!(!front(
        &mut runtime,
        json!({"bot": "hide", "session": "p".repeat(1025)})
    ));
    assert_eq!(runtime.desk.front, DeskSlot::Thread(2));
    // A room that shows another bot's thread, drawn by a window that could
    // not tell that thread's bot yet, keeps it in the room it opens in.
    assert!(front(
        &mut runtime,
        json!({"bot": "hide", "thread": 3, "session": null, "from": null})
    ));
    let kept = json!({
        "b1": {"thread": 3, "glance_folded": true},
        "hide": {"thread": 1, "session": "w1:p1"},
    });
    assert_eq!(sides(&runtime), kept);
    let saved = crate::desk::encode_for_test(&runtime.desk.stored);
    let restored = crate::desk::decode_for_test(&saved).unwrap();
    assert_eq!(
        restored.lane, runtime.desk.stored.lane,
        "a restart keeps them"
    );

    // The open thread is deleted: its replies and session tab go, the fold stays.
    call(&mut runtime, json!({"delete": {"thread": 3}})).unwrap();
    assert_eq!(
        sides(&runtime),
        json!({"b1": {"glance_folded": true}, "hide": {"thread": 1, "session": "w1:p1"}})
    );
    // Each bot's room is a place of the recent order of its own.
    for bot in ["b1", "hide"] {
        assert!(runtime.record_place_visit(crate::model::RecentPlace::Desk {
            bot: bot.to_owned(),
            thread: None,
        }));
    }
    let places =
        |runtime: &Runtime| serde_json::to_value(&runtime.snapshot.ui_state.recent_places).unwrap();
    assert_eq!(
        places(&runtime),
        json!([{"kind": "desk", "bot": "hide"}, {"kind": "desk", "bot": "b1"}])
    );
    // A quick view out of a thread; the bot is deleted, and its side goes.
    assert!(front(
        &mut runtime,
        json!({"bot": "b1", "thread": null, "session": "w1:p3", "from": 2})
    ));
    delete(&mut runtime, "b1").unwrap();
    assert_eq!(
        sides(&runtime),
        json!({"hide": {"thread": 1, "session": "w1:p1"}})
    );
    assert_eq!(places(&runtime), json!([{"kind": "desk", "bot": "hide"}]));
    // A deleted bot has no desk to bring forward.
    assert!(!front(&mut runtime, json!({"bot": "b1"})));
    assert_eq!(runtime.desk.front, DeskSlot::Thread(2));
    // 개요 unfolded with nothing open keeps no entry.
    assert!(front(&mut runtime, json!({"bot": "hide"})));
    assert!(sides(&runtime).is_null());
}

/// mission-168 (frame 20; inventory B12, B13): the panel's tab is kept with
/// the room's side, written only where the thread does not say it, so a
/// room comes back on it after a restart and an older Hide reads the side as
/// before; a tab this Hide does not know, written by a newer one, reads as
/// 개요, and a window naming one is refused.
#[test]
fn each_bot_room_s_panel_tab_is_kept_with_its_side_and_written_only_when_it_is_not_overview() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Ops"})).unwrap();
    post(&mut runtime, Some("b1"), "first").unwrap();
    let front = |runtime: &mut Runtime, room: Value| event(runtime, "desk_front", room);
    let sides = |runtime: &Runtime| {
        serde_json::to_value(&runtime.snapshot.desk.as_deref().unwrap().lane).unwrap()["bot_sides"]
            .clone()
    };
    let room = |bot: &str, thread: Value, tab: Option<&str>| {
        let mut room = json!({"bot": bot, "thread": thread, "session": null, "from": null});
        if let Some(tab) = tab {
            room["tab"] = json!(tab);
        }
        room
    };

    assert!(front(
        &mut runtime,
        room("hide", Value::Null, Some("files"))
    ));
    assert!(front(&mut runtime, room("b1", json!(1), None)));
    assert_eq!(
        sides(&runtime),
        json!({"hide": {"tab": "files"}, "b1": {"thread": 1}})
    );
    assert!(front(
        &mut runtime,
        room("b1", Value::Null, Some("automations"))
    ));
    assert!(front(&mut runtime, room("hide", Value::Null, None)));
    assert_eq!(
        sides(&runtime),
        json!({"b1": {"tab": "automations"}}),
        "개요 is written as no side at all"
    );
    assert!(
        super::super::DeskEvent::decode("desk_front", room("hide", Value::Null, Some("views")))
            .is_none(),
        "a tab this Hide does not know is refused"
    );

    let saved = crate::desk::encode_for_test(&runtime.desk.stored);
    let restored = crate::desk::decode_for_test(&saved).unwrap();
    assert_eq!(
        restored.lane, runtime.desk.stored.lane,
        "a restart keeps it"
    );
    let mut file: Value = serde_json::from_slice(&saved).unwrap();
    file["panel_widths"]["bot_sides"]["b1"] = json!({"thread": 1, "tab": "views"});
    let newer = crate::desk::decode_for_test(&serde_json::to_vec(&file).unwrap()).unwrap();
    assert_eq!(
        newer.lane.bot_sides["b1"],
        crate::model::DeskBotSide {
            thread: Some(1),
            ..Default::default()
        },
        "a newer Hide's tab reads as 개요, its thread kept"
    );
}

/// A thread at a room's right is a place of the recent order of its own,
/// beside its bot's room (operator 2026-12-18): only a thread of that bot
/// that is still there is recorded, a room left for one of its threads gives
/// the thread its spot, and a deleted thread, or its bot deleted, takes its
/// place with it.
#[test]
fn a_bot_thread_is_a_recent_place_until_it_or_its_bot_is_deleted() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Ops"})).unwrap();
    post(&mut runtime, None, "first").unwrap();
    post(&mut runtime, Some("b1"), "second").unwrap();
    post(&mut runtime, Some("b1"), "third").unwrap();
    let visit = |runtime: &mut Runtime, place: Value| {
        runtime.record_place_visit(serde_json::from_value(place).unwrap())
    };
    let thread = |bot: &str, thread: u64| json!({"kind": "desk", "bot": bot, "thread": thread});
    let places =
        |runtime: &Runtime| serde_json::to_value(&runtime.snapshot.ui_state.recent_places).unwrap();

    assert!(
        !visit(&mut runtime, thread("hide", 9)),
        "a thread never made"
    );
    assert!(
        !visit(&mut runtime, thread("hide", 2)),
        "another bot's thread"
    );
    assert!(visit(&mut runtime, json!({"kind": "desk", "bot": "hide"})));
    assert!(visit(&mut runtime, thread("b1", 2)));
    assert!(visit(&mut runtime, thread("hide", 1)));
    assert!(visit(&mut runtime, json!({"kind": "desk", "bot": "b1"})));
    assert!(visit(&mut runtime, thread("b1", 3)));
    assert_eq!(
        places(&runtime),
        json!([thread("b1", 3), thread("hide", 1), thread("b1", 2), {"kind": "desk", "bot": "hide"}]),
        "b1's room, left for its thread 3, gave it its spot; Hide's, left for another bot's thread, kept its own"
    );

    call(&mut runtime, json!({"delete": {"thread": 3}})).unwrap();
    assert_eq!(
        places(&runtime),
        json!([thread("hide", 1), thread("b1", 2), {"kind": "desk", "bot": "hide"}])
    );
    delete(&mut runtime, "b1").unwrap();
    assert_eq!(
        places(&runtime),
        json!([thread("hide", 1), {"kind": "desk", "bot": "hide"}])
    );
}

/// The sides kept for bots this machine no longer keeps (an older Hide
/// deleted them, or the read of the bots dropped them) go at the next start,
/// however many there are, and a live bot's stays whatever its id sorts as
/// (review O3): a start holds no more sides than live bots.
#[test]
fn a_start_lets_go_of_the_sides_of_bots_no_longer_kept_and_keeps_every_live_ones() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    make(&mut runtime, json!({"name": "Ops"})).unwrap();
    make(&mut runtime, json!({"name": "Docs"})).unwrap();
    let folded = crate::model::DeskBotSide {
        glance_folded: true,
        ..Default::default()
    };
    // Forty gone bots' ids, every one sorting before the live `b2`.
    let gone = (10..20).chain(100..130).map(|number| format!("b{number}"));
    let lane = &mut runtime.desk.stored.lane;
    for bot in gone.chain(["b1", "b2", "hide"].map(String::from)) {
        lane.bot_sides.insert(bot, folded.clone());
    }
    assert!(lane.bot_sides.len() > crate::model::DESK_BOTS_MAX);
    runtime.save_desk_written().unwrap().wait(DISK).unwrap();
    drop(runtime);

    let (runtime, _received) = started(root.path());
    let kept: Vec<&str> = runtime
        .desk
        .stored
        .lane
        .bot_sides
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(kept, ["b1", "b2", "hide"]);
}

/// B4: a new bot's window sends the agent it starts on, the default bot's;
/// one that is off there still makes the bot, while a move to an agent that
/// is off is refused with nothing changed.
#[test]
fn a_bot_keeps_an_agent_that_is_off_and_is_never_moved_to_one() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    for agent in &mut kit.agents {
        agent.enabled = agent.id != "claude-code";
    }
    runtime.kit_states.insert(node, kit);

    assert_eq!(
        make(&mut runtime, json!({"name": "Release", "agent": "claude"})),
        Ok(json!({"bot": "b1"}))
    );
    assert_eq!(bots(&runtime)[1]["agent"], "claude");
    assert_eq!(
        make(&mut runtime, json!({"name": "Review", "agent": "codex"})),
        Ok(json!({"bot": "b2"}))
    );
    assert_eq!(
        call(
            &mut runtime,
            json!({"bot_edit": {"id": "b2", "agent": "claude"}})
        ),
        Err("agent_not_offered".to_owned())
    );
    assert_eq!(
        bots(&runtime)[2]["agent"],
        "codex",
        "a refusal changes nothing"
    );
}

/// Verify round 1 of mission-164: a kind is any well-formed text now, so a
/// new bot, an edit or a box's pick could name one no agent is listed for,
/// also while this machine's agent check is still out, when every agent
/// reads as being checked. None sets it, and a bot that names one already
/// (its definition file went) keeps it through an edit of anything else.
#[test]
fn a_bot_is_never_moved_to_a_kind_no_agent_is_listed_for() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    assert_eq!(
        make(&mut runtime, json!({"name": "Release", "agent": "codex"})),
        Ok(json!({"bot": "b1"}))
    );
    let refused = |runtime: &mut Runtime| {
        assert_eq!(
            call(
                runtime,
                json!({"bot_edit": {"id": "b1", "agent": "no-such-agent"}})
            ),
            Err("agent_not_offered".to_owned())
        );
        assert_eq!(
            make(runtime, json!({"name": "Other", "agent": "no-such-agent"})),
            Err("agent_not_offered".to_owned())
        );
        assert_eq!(bots(runtime).len(), 2, "no bot is made");
        assert_eq!(bots(runtime)[1]["agent"], "codex");
        let picked = runtime.desk.stored.selection.agent;
        assert!(!event(
            runtime,
            "desk_select",
            json!({"agent": "no-such-agent"})
        ));
        assert_eq!(runtime.desk.stored.selection.agent, picked);
    };
    refused(&mut runtime);
    let node = runtime.node.to_string();
    let found = runtime.kit_state(&node);
    let mut checking = found.clone();
    checking.busy = true;
    checking.agents.clear();
    runtime.kit_states.insert(node.clone(), checking);
    refused(&mut runtime);
    runtime.kit_states.insert(node, found);

    let gone = AdapterId::named("gone-agent");
    runtime.desk.bots.list.get_mut("b1").unwrap().agent = gone;
    assert_eq!(
        call(
            &mut runtime,
            json!({"bot_edit": {"id": "b1", "agent": "gone-agent", "name": "Shipping"}})
        ),
        Ok(json!({"bot": "b1"}))
    );
    let kept = &bots(&runtime)[1];
    assert_eq!(
        (&kept["name"], &kept["agent"]),
        (&json!("Shipping"), &json!("gone-agent"))
    );
}

/// The projects each of bot `bot`'s threads records, by number.
fn thread_projects(runtime: &Runtime) -> Vec<(u64, Vec<String>)> {
    runtime
        .desk
        .threads
        .lines()
        .filter(|line| !line.is_conversation())
        .map(|line| {
            (
                line.number,
                line.projects
                    .iter()
                    .map(|project| project.id.clone())
                    .collect(),
            )
        })
        .collect()
}

/// Operator decision 2026-12-04 (drawing ⑫): a thread records its bot's
/// working project as it is posted and keeps it: a later change of the
/// bot's project leaves the threads before it, which a new thread does
/// not, a project removed from Hide stays recorded, a working project gone
/// from Hide starts a new thread in none, and the record outlives a start.
#[test]
fn a_thread_records_its_bot_s_working_project_as_it_starts_and_keeps_it() {
    let checkout = |id: &str, path: &str| crate::runtime::tests::checkout(id, id, path, None);
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = Some(8);
    let creator = crate::runtime::tests::workspace(
        "ws-creator",
        "creator",
        "/work/creator",
        vec![checkout("ws-creator", "/work/creator")],
    );
    let app = crate::runtime::tests::workspace(
        "ws-hide-app",
        "hide-app",
        "/work/hide-app",
        vec![checkout("ws-hide-app", "/work/hide-app")],
    );
    runtime.snapshot.navigator.workspaces = vec![creator.clone(), app];
    make(
        &mut runtime,
        json!({"name": "Creator", "project": "ws-creator"}),
    )
    .unwrap();
    post(&mut runtime, Some("b1"), "one").unwrap();
    post(&mut runtime, None, "Hide's, with no working project").unwrap();

    call(
        &mut runtime,
        json!({"bot_edit": {"id": "b1", "project": "ws-hide-app"}}),
    )
    .unwrap();
    post(&mut runtime, Some("b1"), "two").unwrap();
    assert_eq!(
        thread_projects(&runtime),
        [
            (1, vec!["ws-creator".to_owned()]),
            (2, vec![]),
            (3, vec!["ws-hide-app".to_owned()]),
        ],
        "the change leaves the thread before it"
    );
    let row = rows(&runtime)
        .into_iter()
        .find(|row| row["number"] == 1)
        .unwrap();
    assert_eq!(
        row["projects"],
        json!([{"id": "ws-creator", "label": "creator", "gone": false}])
    );

    // `creator` is the working project again, then removed from Hide: the
    // threads keep it, and a new one starts in none.
    call(
        &mut runtime,
        json!({"bot_edit": {"id": "b1", "project": "ws-creator"}}),
    )
    .unwrap();
    runtime
        .snapshot
        .navigator
        .workspaces
        .retain(|workspace| workspace.id != "ws-creator");
    runtime.compose_desk_sections();
    post(&mut runtime, Some("b1"), "three").unwrap();
    let recorded = thread_projects(&runtime);
    assert_eq!(recorded[0], (1, vec!["ws-creator".to_owned()]));
    assert_eq!(recorded[3], (4, vec![]));

    let runtime = shared(runtime);
    {
        let mut guard = runtime.lock().unwrap();
        guard
            .desk
            .threads
            .changed_written(4)
            .expect("a store keeps the threads")
            .wait(DISK)
            .unwrap();
    }
    let (runtime, _received) = restart(root.path(), runtime);
    assert_eq!(thread_projects(&runtime.lock().unwrap()), recorded);
}

/// ADR 0068: a seat's hooks are answered for its bot's default project, a
/// registered project of this machine, while its process holds the grant;
/// the default bot with no project, and a grant no seat holds, get none.
#[test]
fn a_seat_s_hooks_are_answered_for_its_bot_s_default_project() {
    let checkout = |id: &str, path: &str| crate::runtime::tests::checkout(id, id, path, None);
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = Some(8);
    runtime.snapshot.navigator.workspaces = vec![crate::runtime::tests::workspace(
        "ws-app",
        "app",
        "/work/app",
        vec![checkout("ws-app", "/work/app")],
    )];
    make(&mut runtime, json!({"name": "Ops", "project": "ws-app"})).unwrap();

    post(&mut runtime, Some("b1"), "deploy").unwrap();
    sent(&received);
    let grant = opened_in(&mut runtime, 0, AdapterId::CLAUDE);
    let context = runtime.desk_seat_context(grant).expect("its bot's project");
    assert_eq!(
        (
            context.workspace_id.as_str(),
            context.checkout_path.as_str()
        ),
        ("ws-app", "/work/app")
    );

    runtime
        .snapshot
        .navigator
        .workspaces
        .push(crate::runtime::tests::workspace(
            "other",
            "other",
            "/work/other",
            vec![checkout("other", "/work/other")],
        ));
    runtime.snapshot.navigator.workspaces[0].device_id = "another-device".into();
    assert_eq!(runtime.desk_seat_context(grant), None);
    runtime.snapshot.navigator.workspaces.remove(0);
    assert_eq!(runtime.desk_seat_context(grant), None);

    post(&mut runtime, None, "hi").unwrap();
    sent(&received);
    let grant = opened_in(&mut runtime, 1, AdapterId::CLAUDE);
    assert_eq!(runtime.desk_seat_context(grant), None);
    assert_eq!(runtime.desk_seat_context(u64::MAX), None);
}

/// ADR 0068: a seat reads its bot's own Memory, whose cards it is shown as
/// `<bot>:m<n>`, and the Memory of its bot's default project, the one its
/// hooks are answered for, whose cards keep their bare `m<n>`; the same
/// number never reads as the other Memory's card. A search lists both, the
/// bot's first, and only the bot's where it has no default project. A seat
/// changes no card, and a card of another bot, a bare card with no project
/// and a grant no seat holds are refused.
#[test]
fn a_seat_reads_its_bot_s_own_memory_and_its_project_s_by_the_card_s_name_and_changes_none() {
    use crate::memory_command::{MemoryCommand, PreparedMemory};
    use hide_memory::MemoryStore;
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = Some(8);
    // Each Memory holds one card, m1 in all three.
    let seed = |runtime: &Runtime, name: &str, text: &str, title: &str| {
        seed_memory(runtime, root.path(), name, text, title)
    };
    let (project, project_memory) = seed(
        &runtime,
        "app",
        "Run tests with nextest before a merge",
        "Tests run with nextest",
    );
    let (_, ops_memory) = seed(
        &runtime,
        "ops",
        "Deploy only after a merge to the release branch",
        "Deploys go from release",
    );
    let (_, hide_memory) = seed(
        &runtime,
        "hide",
        "Answer in Korean after a merge",
        "Answers in Korean",
    );
    runtime.snapshot.navigator.workspaces = vec![crate::runtime::tests::workspace(
        "ws-app",
        "app",
        &project,
        vec![crate::runtime::tests::checkout(
            "ws-app", "ws-app", &project, None,
        )],
    )];
    make(&mut runtime, json!({"name": "Ops", "project": "ws-app"})).unwrap();
    for (bot, memory) in [("b1", ops_memory), ("hide", hide_memory)] {
        let bot = runtime.desk.bots.list.get_mut(bot).unwrap();
        bot.memory = true;
        bot.memory_project = Some(memory);
    }
    post(&mut runtime, Some("b1"), "deploy").unwrap();
    sent(&received);
    let ops = opened_in(&mut runtime, 0, AdapterId::CLAUDE);
    post(&mut runtime, None, "hi").unwrap();
    sent(&received);
    let plain = opened_in(&mut runtime, 1, AdapterId::CLAUDE);
    let desk = crate::desk::desk_context(runtime.node.as_str());
    let node = runtime.node.to_string();
    let run = |runtime: &Runtime, grant: u64, command: MemoryCommand| {
        runtime
            .prepare_memory(
                &node,
                &crate::workspace_control::desk_caller_id(grant),
                &desk,
                command,
            )
            .and_then(PreparedMemory::run)
    };
    let show = |runtime: &Runtime, grant: u64, card: &str| {
        let card = crate::memory_command::CardId::parse(card).unwrap();
        run(
            runtime,
            grant,
            MemoryCommand::Show {
                number: card.number,
                bot: card.bot,
            },
        )
        .map(|shown| (shown["card"].clone(), shown["body"].clone()))
    };
    let search = |runtime: &Runtime, grant: u64, words: &str| {
        run(
            runtime,
            grant,
            MemoryCommand::Search {
                words: words.into(),
            },
        )
        .map(|found| {
            found["cards"]
                .as_array()
                .unwrap()
                .iter()
                .map(|card| card["card"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        })
    };

    // A bare card is the project's, and the bot's own card is named by the
    // bot, though both are m1 in their store.
    assert_eq!(
        show(&runtime, ops, "m1"),
        Ok((json!("m1"), json!("Run tests with nextest before a merge")))
    );
    assert_eq!(
        show(&runtime, ops, "b1:m1"),
        Ok((
            json!("b1:m1"),
            json!("Deploy only after a merge to the release branch")
        ))
    );
    assert_eq!(
        show(&runtime, ops, "hide:m1"),
        Err("memory_bot_card_not_own".to_owned())
    );
    assert_eq!(
        show(&runtime, ops, "b1:m2"),
        Err("memory_card_not_found".to_owned())
    );
    assert_eq!(
        search(&runtime, ops, "merge"),
        Ok(vec!["b1:m1".to_owned(), "m1".to_owned()])
    );
    assert_eq!(search(&runtime, ops, "nextest"), Ok(vec!["m1".to_owned()]));
    let found = run(
        &runtime,
        ops,
        MemoryCommand::Search {
            words: "nextest".into(),
        },
    )
    .unwrap();
    assert_eq!(
        found["cards"],
        json!([{"card": "m1", "title": "Tests run with nextest", "kind": "rule"}])
    );
    // With no default project, only the bot's own Memory answers, and a bare
    // card names none rather than another Memory's.
    assert_eq!(
        show(&runtime, plain, "hide:m1"),
        Ok((json!("hide:m1"), json!("Answer in Korean after a merge")))
    );
    assert_eq!(
        search(&runtime, plain, "merge"),
        Ok(vec!["hide:m1".to_owned()])
    );
    assert_eq!(
        show(&runtime, plain, "m1"),
        Err("desk_project_unresolved".to_owned())
    );
    // A bot whose Memory is off reads none of its own.
    runtime.desk.bots.list.get_mut("hide").unwrap().memory = false;
    assert_eq!(
        show(&runtime, plain, "hide:m1"),
        Err("desk_bot_memory_off".to_owned())
    );
    assert_eq!(
        search(&runtime, plain, "merge"),
        Err("desk_bot_memory_off".to_owned())
    );
    // Both switches are local to their source, even for the same number.
    runtime.desk.bots.list.get_mut("b1").unwrap().memory = false;
    assert_eq!(search(&runtime, ops, "merge"), Ok(vec!["m1".to_owned()]));
    runtime.desk.bots.list.get_mut("b1").unwrap().memory = true;
    MemoryStore::open(&runtime.memory_database_path())
        .unwrap()
        .set_enabled(&project_memory.id, false, true)
        .unwrap();
    assert_eq!(search(&runtime, ops, "merge"), Ok(vec!["b1:m1".to_owned()]));
    MemoryStore::open(&runtime.memory_database_path())
        .unwrap()
        .set_enabled(&project_memory.id, true, true)
        .unwrap();
    // A seat changes no card, its own bot's or its project's.
    assert_eq!(
        run(
            &runtime,
            ops,
            MemoryCommand::Add {
                text: "Deploy on Fridays".into()
            }
        ),
        Err(crate::access::NEEDS_AGENT.to_owned())
    );
    assert_eq!(
        run(&runtime, ops, MemoryCommand::Forget { number: 1 }),
        Err(crate::access::NEEDS_AGENT.to_owned())
    );
    assert_eq!(
        run(
            &runtime,
            ops,
            MemoryCommand::Stale {
                number: 1,
                reason: "moved".into()
            }
        ),
        Err(crate::access::NEEDS_AGENT.to_owned())
    );
    assert_eq!(
        show(&runtime, u64::MAX, "m1"),
        Err("desk_not_running".to_owned())
    );
}

/// ADR 0068: a seat's hooks give its bot's own Memory beside its project's,
/// in the same answer and by the same reading, so a session start, a
/// compaction's start and a prompt each carry both indexes or both cards;
/// the bot's are named by the bot. Off, the bot's is not given and the
/// project's still is; with no default project, the bot's alone.
#[test]
fn a_seat_s_hooks_give_its_bot_s_memory_beside_its_project_s() {
    use crate::memory_hook::{Ask, Scope, seat_within};
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    runtime.desk.stored.settings.threads_cap = Some(8);
    let (project, project_memory) = seed_memory(
        &runtime,
        root.path(),
        "app",
        "Run tests with nextest before a merge",
        "Tests run with nextest",
    );
    let (_, ops_memory) = seed_memory(
        &runtime,
        root.path(),
        "ops",
        "Deploy only after a merge to the release branch",
        "Deploys go from release",
    );
    let (_, hide_memory) = seed_memory(
        &runtime,
        root.path(),
        "hide",
        "Answer in Korean after a merge",
        "Answers in Korean",
    );
    runtime.snapshot.navigator.workspaces = vec![crate::runtime::tests::workspace(
        "ws-app",
        "app",
        &project,
        vec![crate::runtime::tests::checkout(
            "ws-app", "ws-app", &project, None,
        )],
    )];
    make(&mut runtime, json!({"name": "Ops", "project": "ws-app"})).unwrap();
    for (bot, memory) in [("b1", ops_memory), ("hide", hide_memory)] {
        let bot = runtime.desk.bots.list.get_mut(bot).unwrap();
        bot.memory = true;
        bot.memory_project = Some(memory);
    }
    post(&mut runtime, Some("b1"), "deploy").unwrap();
    sent(&received);
    let ops = opened_in(&mut runtime, 0, AdapterId::CLAUDE);
    post(&mut runtime, None, "hi").unwrap();
    sent(&received);
    let plain = opened_in(&mut runtime, 1, AdapterId::CLAUDE);
    // The project's Memory as a pane of the seat's project reads it.
    let (store, identity) = (
        runtime.memory_database_path(),
        project_memory.identity(&runtime.node).unwrap(),
    );
    let in_project = || Scope {
        store: store.clone(),
        project: identity.clone(),
        task_context: None,
        briefs: Vec::new(),
        owner: None,
    };
    let start = Ask::from_wire(&json!({
        "event": "SessionStart", "runtime": "claude", "session": "seat-session",
    }))
    .unwrap();
    let prompt = Ask::from_wire(&json!({
        "event": "UserPromptSubmit", "runtime": "claude", "session": "seat-session",
        "prompt": "Tests run with nextest and deploys go from release after a merge?",
    }))
    .unwrap();
    // What the seat's hook answers: its project's Memory, when it has one,
    // and its bot's own beside it; with its bot's Memory off, the project's
    // as a pane of it gets.
    let hook = |project: Option<Scope>, bot: Option<Scope>, ask: &Ask| {
        let answer = match &bot {
            Some(bot) => seat_within(project.as_ref(), bot, ask, || || false),
            None => crate::memory_hook::answer_joined(
                project.as_ref(),
                None,
                ask,
                std::time::Instant::now() + std::time::Duration::from_secs(60),
            )
            .unwrap(),
        };
        answer.context.unwrap_or_default()
    };

    let both = hook(Some(in_project()), runtime.desk_seat_memory(ops), &start);
    let (project_index, bot_index) = (
        both.find("Project Memory index").expect(&both),
        both.find("Bot Memory index (source: bot `b1`'s own Memory")
            .expect(&both),
    );
    assert!(project_index < bot_index, "{both}");
    assert!(both.contains("\nm1 Tests run with nextest\n"), "{both}");
    assert!(both.contains("\nb1:m1 Deploys go from release\n"), "{both}");
    // Another bot's Memory is never this seat's.
    assert!(!both.contains("hide:m1"), "{both}");
    let cards = hook(Some(in_project()), runtime.desk_seat_memory(ops), &prompt);
    assert!(cards.contains("\"id\":\"m1\""), "{cards}");
    assert!(cards.contains("\"id\":\"b1:m1\""), "{cards}");
    assert!(
        cards.contains("Bot Memory entries below (source: bot `b1`'s own Memory"),
        "{cards}"
    );

    // The bot's Memory off: the project's alone.
    runtime.desk.bots.list.get_mut("b1").unwrap().memory = false;
    assert!(runtime.desk_seat_memory(ops).is_none());
    let project_only = hook(Some(in_project()), runtime.desk_seat_memory(ops), &start);
    assert!(
        project_only.contains("\nm1 Tests run with nextest\n"),
        "{project_only}"
    );
    assert!(!project_only.contains("Bot Memory"), "{project_only}");
    runtime.desk.bots.list.get_mut("b1").unwrap().memory = true;

    // A default project on another device: no project Memory here, the
    // bot's own still.
    runtime.snapshot.navigator.workspaces[0].device_id = "another-device".into();
    assert_eq!(runtime.desk_seat_context(ops), None);
    let elsewhere = hook(None, runtime.desk_seat_memory(ops), &start);
    assert!(
        elsewhere.contains("\nb1:m1 Deploys go from release\n"),
        "{elsewhere}"
    );
    assert!(!elsewhere.contains("Project Memory index"), "{elsewhere}");

    // No default project: no project Memory, the bot's own alone.
    assert_eq!(runtime.desk_seat_context(plain), None);
    let bot_only = hook(None, runtime.desk_seat_memory(plain), &start);
    assert!(
        bot_only.contains("\nhide:m1 Answers in Korean\n"),
        "{bot_only}"
    );
    assert!(!bot_only.contains("Project Memory index"), "{bot_only}");

    // A grant no seat holds is given no bot's Memory.
    assert!(runtime.desk_seat_memory(u64::MAX).is_none());
}

/// A Memory of its own in folder `name` under `root`, turned on, holding one
/// card, m1: the folder and the Memory as a bot's switch names it.
fn seed_memory(
    runtime: &Runtime,
    root: &std::path::Path,
    name: &str,
    text: &str,
    title: &str,
) -> (String, crate::desk::bots::BotMemory) {
    use hide_memory::{AnalysisBatch, Candidate, CandidateKind, CandidateRelation, MemoryStore};
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let folder = hide_platform::fs::identity::canonical(folder)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let identity = crate::runtime::memory::project_identity(
        runtime.own_node().as_ref(),
        &runtime.node,
        &folder,
    )
    .unwrap();
    let mut store = MemoryStore::open(&runtime.memory_database_path()).unwrap();
    store
        .ensure_project(&identity.id, &identity.root, runtime.node.as_str())
        .unwrap();
    store.set_enabled(&identity.id, true, true).unwrap();
    store
        .apply_candidates(
            &AnalysisBatch {
                id: format!("seed-{name}"),
                project_id: identity.id.clone(),
                provider: "codex".to_owned(),
                analysis_provider: "codex".to_owned(),
                session_id: "seed".to_owned(),
                content_hash: format!("seed-{name}"),
                created_at_unix_ms: 1,
            },
            &[Candidate {
                text: text.to_owned(),
                title: title.to_owned(),
                aliases: Vec::new(),
                kind: CandidateKind::Rule,
                confidence: 0.9,
                salience: 0.9,
                source_offsets: vec![1],
                human_offsets: vec![1],
                source_times: Default::default(),
                source_words: Default::default(),
                cited_paths: Vec::new(),
                relation: CandidateRelation::New,
            }],
        )
        .unwrap();
    (
        folder,
        crate::desk::bots::BotMemory {
            id: identity.id,
            root: hide_platform::path::to_wire_lossy(&identity.root),
        },
    )
}
