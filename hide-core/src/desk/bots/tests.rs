use super::*;
use crate::model::DeskBotAnimal;

fn stored(agent: Option<AdapterId>, model: Option<&str>) -> Stored {
    let mut stored = Stored::default();
    stored.selection.agent = agent;
    stored.selection.model = model.map(str::to_owned);
    stored
}

fn bot(id: &str, name: &str) -> Value {
    serde_json::json!({"id": id, "name": name, "agent": "codex", "memory": false, "at_ms": 1})
}

/// B8, B30: a machine that only ever had Hide Bot gets the default bot from
/// `desk.json`'s choice once, its agent with the model and effort the box
/// picked for it, together, the box kept in `desk.json` for an older Hide
/// and the copy of its agent there as `desk.json` has it, and writes it on
/// the start that made it.
#[test]
fn a_first_start_makes_the_default_bot_from_the_box_desk_json_kept() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bots.json");
    let restored = restore(&path, &stored(Some(AdapterId::CLAUDE), Some("opus")));
    assert!(restored.changed);
    assert_eq!(restored.unreadable, None);
    let [hide] = restored.list.bots.as_slice() else {
        panic!("one bot: {:?}", restored.list.bots);
    };
    assert_eq!((hide.id.as_str(), hide.name.as_str()), ("hide", "Hide"));
    assert_eq!(hide.model.as_deref(), Some("opus"));
    // Its box stays `desk.json`'s, read by an older Hide too.
    assert_eq!(
        (hide.agent, hide.selection.clone()),
        (Some(AdapterId::CLAUDE), DeskSelection::default())
    );
    assert_eq!(
        restored.list.copy,
        Some(DefaultCopy {
            copied: None,
            copying: None
        })
    );

    // A default agent the box did not pick keeps no model of another agent.
    let mut other = stored(Some(AdapterId::CLAUDE), Some("opus"));
    other.settings.default_agent = Some(AdapterId::CODEX);
    assert_eq!(BotList::of(&other).bots[0].model, None);
}

/// D-36: a read keeps the default bot first, one record per id, names and
/// words within their caps and at most 32 bots, each bot read on its own:
/// one that does not read is dropped alone, and one on a kind this build
/// lists no agent for keeps it as written with the rest of its settings
/// (mission-164: a kind is a definition file's id, read after this file).
#[test]
fn a_read_keeps_each_bot_on_its_own_within_the_caps() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bots.json");
    let mut bots = vec![
        bot("b1", "  Reviewer  "),
        serde_json::json!({"id": "b2", "name": 7}),
        serde_json::json!({"id": "b3", "name": "Old", "agent": "opencode",
            "selection": {"agent": "opencode"}, "memory": true}),
        bot("b1", "Twice"),
        bot("b4", &"가".repeat(30)),
    ];
    bots.extend((10..50).map(|n| bot(&format!("b{n}"), "many")));
    let file = serde_json::json!({"schema_version": 1, "next_id": 60, "bots": bots});
    std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();

    let restored = restore(&path, &Stored::default());
    let list = restored.list;
    assert!(restored.changed, "the settled list is written");
    assert_eq!(list.next_id, 60);
    assert_eq!(list.bots[0].id, "hide", "the default bot is made first");
    assert_eq!(list.bots.len(), DESK_BOTS_MAX);
    let named: Vec<(&str, &str)> = list.bots[1..4]
        .iter()
        .map(|bot| (bot.id.as_str(), bot.name.as_str()))
        .collect();
    assert_eq!(named[0], ("b1", "Reviewer"));
    assert_eq!(named[1].0, "b3");
    assert_eq!(named[2], ("b4", "가".repeat(DESK_BOT_NAME_CHARS).as_str()));
    let old = list.get("b3").unwrap();
    let opencode = hide_desk::AdapterId::named("opencode");
    assert!(opencode.is_some_and(|kind| !kind.listed()));
    assert_eq!(
        (old.agent, old.selection.agent, old.memory),
        (opencode, opencode, true)
    );
    assert!(list.get("b2").is_none());
    // The settled list is written naming the kind still.
    let written: serde_json::Value = serde_json::from_slice(&encode(&list).unwrap()).unwrap();
    let kept = written["bots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|bot| bot["id"] == "b3")
        .expect("the bot is written");
    assert_eq!(kept["agent"], "opencode");
    assert_eq!(kept["selection"]["agent"], "opencode");
}

/// mission-181: a bot an older Hide wrote has no answer style and is read
/// and written again as it was; one the operator wrote comes back, cut to
/// its cap as the words are.
#[test]
fn a_bot_file_from_before_answer_styles_is_read_as_it_is() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bots.json");
    let mut older = bot("b1", "Reviewer");
    older["words"] = "Reviews pull requests.".into();
    let mut newer = bot("b2", "Writer");
    newer["answer_style"] = "반말로 편하게 해줘".into();
    let mut long = bot("b3", "Long");
    long["answer_style"] = "x".repeat(DESK_BOT_WORDS_BYTES + 1).into();
    let file = serde_json::json!({"schema_version": 1, "next_id": 4, "bots": [older, newer, long]});
    std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();

    let list = restore(&path, &Stored::default()).list;

    let read = |id: &str| list.get(id).unwrap();
    assert_eq!(
        (
            read("b1").words.as_str(),
            read("b1").answer_style.as_str(),
            read("b2").answer_style.as_str()
        ),
        ("Reviews pull requests.", "", "반말로 편하게 해줘")
    );
    assert_eq!(
        read("b3").answer_style,
        format!("{}…", "x".repeat(DESK_BOT_WORDS_BYTES))
    );
    let written: serde_json::Value = serde_json::from_slice(&encode(&list).unwrap()).unwrap();
    assert!(written["bots"][1].get("answer_style").is_none());
    assert_eq!(written["bots"][2]["answer_style"], "반말로 편하게 해줘");
}

/// Review round 1 of mission-164: a text that is no kind at all (a later
/// build's rule for an id, a hand edit) costs a bot only its agent, where
/// read as a kind it dropped the whole bot.
#[test]
fn a_bot_naming_a_text_that_is_no_kind_keeps_everything_but_its_agent() {
    assert!(hide_desk::AdapterId::named("Open Code!").is_none());
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bots.json");
    let file = serde_json::json!({"schema_version": 1, "next_id": 3, "bots": [
        {"id": "b1", "name": "Old", "agent": "Open Code!",
            "selection": {"agent": "Open Code!"}, "memory": true},
    ]});
    std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();

    let list = restore(&path, &Stored::default()).list;

    let old = list.get("b1").expect("the bot is kept");
    assert_eq!(
        (
            old.name.as_str(),
            old.agent,
            old.selection.agent,
            old.memory
        ),
        ("Old", None, None, true)
    );
}

/// A file this build cannot read stays for the build that can: the bots
/// are the default one in memory and nothing is written over it.
#[test]
fn an_unreadable_file_is_left_for_the_build_that_reads_it() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bots.json");
    std::fs::write(&path, br#"{"schema_version": 2, "bots": []}"#).unwrap();
    let restored = restore(&path, &Stored::default());
    assert!(restored.unreadable.is_some());
    assert!(!restored.changed);
    assert_eq!(restored.list.bots.len(), 1);
}

/// A delete a stop cut short is kept as it was, for the start to finish;
/// the default bot is never being deleted.
#[test]
fn a_bot_being_deleted_reads_back_as_it_was_written() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bots.json");
    let mut list = BotList::of(&Stored::default());
    list.bots[0].deleting = true;
    let mut made = list.bots[0].clone();
    made.id = "b1".into();
    made.name = "Writer".into();
    made.deleting = true;
    list.bots.push(made);
    list.first_thread = Some(4);
    std::fs::write(&path, encode_for_test(&list)).unwrap();
    let read = restore(&path, &Stored::default()).list;
    assert!(!read.bots[0].deleting);
    assert!(read.get("b1").unwrap().deleting);
    assert_eq!(read.live().count(), 1);
    assert_eq!(read.first_thread, Some(4));
    // A thread naming a bot no live list has is the default bot's.
    assert_eq!(read.owner(Some("b1")), "b1");
    assert_eq!(read.owner(Some("b9")), DEFAULT_BOT);
    assert_eq!(read.owner(None), DEFAULT_BOT);
}

/// B6: a face from the name is the one every screen reads from the same
/// hash `web/src/bots.ts` reads an outside bot's face with (expected values
/// from that function in node), and the one picked wins.
#[test]
fn a_bot_s_face_is_its_name_s_until_one_is_picked() {
    use crate::model::DeskBotColor;
    let face = |name: &str| {
        let look = DeskBotLook::of_name(name);
        (look.animal, look.color)
    };
    // Every animal and every colour once at least, as web/src/bots.test.ts
    // reads them from the same names.
    assert_eq!(face("Reviewer"), (DeskBotAnimal::Cat, DeskBotColor::Teal));
    assert_eq!(face("리뷰어"), (DeskBotAnimal::Rabbit, DeskBotColor::Coral));
    assert_eq!(
        face("크리에이터"),
        (DeskBotAnimal::Cat, DeskBotColor::Slate)
    );
    assert_eq!(face("빌드"), (DeskBotAnimal::Penguin, DeskBotColor::Sage));
    assert_eq!(
        face("Guide"),
        (DeskBotAnimal::Penguin, DeskBotColor::Lavender)
    );
    assert_eq!(
        face("Music"),
        (DeskBotAnimal::Koala, DeskBotColor::Charcoal)
    );
    assert_eq!(face("요리"), (DeskBotAnimal::Fox, DeskBotColor::Mustard));
    assert_eq!(face("QA"), (DeskBotAnimal::Otter, DeskBotColor::Coral));
    assert_eq!(face("Travel"), (DeskBotAnimal::Frog, DeskBotColor::Coral));
    let mut made = BotList::of(&Stored::default()).bots.remove(0);
    made.id = "b1".into();
    made.name = "Reviewer".into();
    assert_eq!(made.face().animal, DeskBotAnimal::Cat);
    made.look = Some(DeskBotLook {
        animal: DeskBotAnimal::Otter,
        color: DeskBotColor::Teal,
    });
    assert_eq!(made.face().animal, DeskBotAnimal::Otter);
}
