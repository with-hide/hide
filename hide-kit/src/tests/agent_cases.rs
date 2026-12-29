//! The per-agent layer of the kit (issue #517): the adapter table, detection,
//! the skill stub and the guidance hooks, against a private HOME.

use super::*;
use crate::agents::{ADAPTERS, GUIDE_SKILL, ISSUE_SKILL, MISSION_SKILL, RETIRED_SKILLS, SKILLS};

// Frozen output of the previous build, independent of the retirement table.
const TASK_V1_TEXT: &str = "---\nname: hide-task\ndescription: \"Carry a task yourself in Hide and keep its steps: what each delivers, what it waits on, which one you are on, and the operator's review when they ask for one. Use when a task in a Hide pane takes more than a few steps, or the operator asks you to plan first or have the steps reviewed. To conduct several agents carrying PRs as a group, use hide-mission instead.\"\n---\n\n<!-- hide-skill@1: written by Hide; remove it from Settings, Agents -->\n\nFirst check that this session runs in a pane Hide manages: Hide's session guidance names this checkout, or `hide workspace info` answers `\"ok\":true`. If neither, stop here; this skill does not apply. Inside Hide, run `hide task help` and follow what it prints: it is the task's contract, with the commands, the steps' shape, when to put the steps up for review with `--ask`, how to approve or drop them on the operator's words, and how to keep them current.\n";
const MISSION_V1_TEXT: &str = "---\nname: hide-mission\ndescription: \"Conduct a mission of agents in Hide: plan it with the operator, start the workers, replan, report. Use when the operator asks for a mission or for several PRs carried as a group.\"\n---\n\n<!-- hide-skill@1: written by Hide; remove it from Settings, Agents -->\n\nFirst check that this session runs in a pane Hide manages: Hide's session guidance names this checkout, or `hide workspace info` answers `\"ok\":true`. If neither, stop here; this skill does not apply. Inside Hide, run `hide mission help` and follow what it prints: it is the Conductor's contract, with the commands, how to cut the mission into nodes and brief each worker, the cap and the candidates, replanning on the operator's words, asking the operator a decision with choices they can answer from the map, whose answer arrives in your conversation as their own message, recording a direct change's commit and a verify node's verdict, merging, the report and taking a mission over.\n";

fn agent<'a>(report: &'a KitReport, id: &str) -> &'a AgentReport {
    report
        .agents
        .iter()
        .find(|agent| agent.id == id)
        .unwrap_or_else(|| panic!("no agent {id} in {report:?}"))
}

fn shared_skill(fixture: &Fixture) -> PathBuf {
    fixture
        .home()
        .join(".agents/skills")
        .join(GUIDE_SKILL.name)
        .join("SKILL.md")
}

/// A folder the agent makes under the home, such as its settings folder.
fn set_up(fixture: &Fixture, folder: &str) {
    std::fs::create_dir_all(fixture.home().join(folder)).unwrap();
}

/// An agent installed the way its installer leaves it: its program in the
/// fixture's `~/.local/bin` (the only folder a test searches) and its own
/// folder under the home.
fn install(fixture: &Fixture, program: &str, folder: &str) {
    installed(&fixture.programs(), program);
    set_up(fixture, folder);
}

fn record(fixture: &Fixture) -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(fixture.home().join(".hide/kit/installed.json")).unwrap(),
    )
    .unwrap()
}

#[test]
fn every_adapter_names_an_official_page_and_a_unique_id() {
    let mut seen = std::collections::BTreeSet::new();
    for adapter in ADAPTERS {
        assert!(seen.insert(adapter.id), "{} is listed twice", adapter.id);
        assert!(
            adapter.doc_url.starts_with("https://") && adapter.doc_url.len() > "https://".len(),
            "{} has no official page: {:?}",
            adapter.id,
            adapter.doc_url
        );
        assert!(!adapter.label.is_empty());
        assert!(
            !adapter.executables.is_empty(),
            "{} names no program, so it could never be installed",
            adapter.id
        );
        if let HookSupport::Guidance(guidance) = adapter.hook {
            assert_eq!(guidance.id(), adapter.id);
        }
    }
    let defaults: Vec<_> = ADAPTERS
        .iter()
        .filter(|adapter| adapter.default_on)
        .map(|adapter| adapter.id)
        .collect();
    assert_eq!(defaults, ["claude-code", "codex", "antigravity"]);
}

#[test]
fn an_agent_that_is_not_on_gets_nothing_until_the_operator_switches_it_on() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");

    let report = apply(&fixture.target, &Scope::automatic());

    let grok = agent(&report, "grok");
    assert!(!grok.enabled);
    assert_eq!(grok.skill.state, ComponentState::Off);
    assert_eq!(grok.hook.as_ref().unwrap().state, ComponentState::Off);
    assert!(!grok_hooks(&fixture).exists());
    assert!(!shared_skill(&fixture).exists());

    let report = apply(&fixture.target, &Scope::agents(["grok"], []));

    let grok = agent(&report, "grok");
    assert!(grok.enabled);
    assert_eq!(grok.skill.state, ComponentState::Installed, "{grok:?}");
    assert_eq!(
        grok.hook.as_ref().unwrap().state,
        ComponentState::Installed,
        "{grok:?}"
    );
    assert!(shared_skill(&fixture).is_file());
    assert!(
        std::fs::read_to_string(grok_hooks(&fixture))
            .unwrap()
            .contains(&format!(
                "hide-guidance@{}",
                hide_agent_hooks::guidance::GuidanceAgent::Grok.version()
            ))
    );
    assert_eq!(record(&fixture)["agents"]["grok"], true);
}

#[test]
fn switching_on_an_agent_that_is_not_installed_here_records_nothing() {
    let fixture = Fixture::new();

    let report = apply(&fixture.target, &Scope::agents(["grok"], []));

    let grok = agent(&report, "grok");
    assert_eq!(grok.availability, Availability::NotInstalled);
    assert!(
        record(&fixture).get("agents").is_none(),
        "{}",
        record(&fixture)
    );
    assert!(!grok_hooks(&fixture).exists());
}

#[test]
fn a_program_on_the_home_bin_folder_is_the_agent_being_installed() {
    let fixture = Fixture::new();
    installed(&fixture.programs(), "grok");

    let report = status(&fixture.target);

    assert_eq!(agent(&report, "grok").availability, Availability::Available);
    assert_eq!(
        agent(&report, "pi").availability,
        Availability::NotInstalled
    );
}

#[test]
fn a_second_apply_of_an_agent_that_is_on_changes_nothing() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    let tree = home_tree(fixture.home());

    let report = apply(&fixture.target, &Scope::automatic());

    assert_eq!(home_tree(fixture.home()), tree);
    assert!(agent(&report, "grok").enabled);
}

#[test]
fn removed_by_hand_stays_removed_until_the_operator_reinstalls() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    std::fs::remove_file(grok_hooks(&fixture)).unwrap();
    std::fs::remove_dir_all(fixture.home().join(".agents")).unwrap();

    let report = apply(&fixture.target, &Scope::automatic());

    let grok = agent(&report, "grok");
    assert_eq!(grok.hook.as_ref().unwrap().state, ComponentState::Removed);
    assert_eq!(grok.skill.state, ComponentState::Removed);
    assert!(!grok_hooks(&fixture).exists());
    assert!(!shared_skill(&fixture).exists());

    let report = apply(&fixture.target, &Scope::agents(["grok"], []));

    let grok = agent(&report, "grok");
    assert_eq!(grok.hook.as_ref().unwrap().state, ComponentState::Installed);
    assert_eq!(grok.skill.state, ComponentState::Installed);
}

#[test]
fn an_older_stub_is_replaced_without_the_operator_asking() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    let path = shared_skill(&fixture);
    let current = std::fs::read_to_string(&path).unwrap();
    // B8: the released v7 stub must advance to the mission-routing guide.
    let older = "hide-skill@7";
    let marker = format!("hide-skill@{}", GUIDE_SKILL.version);
    std::fs::write(&path, current.replace(&marker, older)).unwrap();

    let before = status(&fixture.target);
    assert_eq!(agent(&before, "grok").skill.state, ComponentState::Outdated);
    let report = apply(&fixture.target, &Scope::automatic());

    assert_eq!(
        agent(&report, "grok").skill.state,
        ComponentState::Installed
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), current);
}

/// The skills folder an earlier build filled with `hide-browser` and
/// `hide-conductor` version 1 and the retired plan/task stubs, recorded as Hide's.
fn earlier_build_folder(fixture: &Fixture) -> PathBuf {
    let root = written_folder(fixture);
    // That build wrote none of the current stubs.
    for skill in SKILLS {
        std::fs::remove_dir_all(root.join(skill.name)).unwrap();
    }
    // The files exactly as that build wrote them.
    std::fs::create_dir_all(root.join("hide-browser")).unwrap();
    std::fs::write(root.join("hide-browser/SKILL.md"), "---\nname: hide-browser\ndescription: Read and drive a browser display inside Hide. Use when a task involves a web page, a local app in a browser tab, or checking what a page shows.\n---\n\n<!-- hide-skill@1: written by Hide; remove it from Settings, Agents -->\n\nRun `hide browser help` and follow what it prints. It explains how to open a page, read it by refs, check a change with `--diff`, and what to do when a command fails.\n").unwrap();
    std::fs::create_dir_all(root.join("hide-conductor")).unwrap();
    std::fs::write(root.join("hide-conductor/SKILL.md"), "---\nname: hide-conductor\ndescription: Run a mission in Hide as its Conductor: plan the work with the operator, start the agents that do it, follow their pull requests, and report. Use when the operator gives you a goal to carry out with several agents, or asks you to take over a mission.\n---\n\n<!-- hide-skill@1: written by Hide; remove it from Settings, Agents -->\n\nRun `hide mission help` and follow what it prints. It explains how to plan a mission with the operator, start and follow its workers, change the plan when told, merge, report, and take over a mission whose Conductor is gone.\n").unwrap();
    std::fs::create_dir_all(root.join("hide-plan")).unwrap();
    std::fs::write(root.join("hide-plan/SKILL.md"), "---\nname: hide-plan\ndescription: \"Keep your own plan of the task in Hide: its steps, what each waits on, which one you are on, and the operator's review when they ask for one. Use when a task in a Hide pane takes more than a few steps, or the operator asks you to plan first or have the plan reviewed.\"\n---\n\n<!-- hide-skill@1: written by Hide; remove it from Settings, Agents -->\n\nFirst check that this session runs in a pane Hide manages: Hide's session guidance names this checkout, or `hide workspace info` answers `\"ok\":true`. If neither, stop here; this skill does not apply. Inside Hide, run `hide task help` and follow what it prints: it is the plan's contract, with the commands, the steps' shape, when to put the plan up for review with `--ask`, how to approve or drop it on the operator's words, and how to keep its steps current.\n").unwrap();
    std::fs::create_dir_all(root.join("hide-task")).unwrap();
    std::fs::write(root.join("hide-task/SKILL.md"), TASK_V1_TEXT).unwrap();
    root
}

/// The shared skills folder after Grok's stubs went in, recorded as Hide's.
fn written_folder(fixture: &Fixture) -> PathBuf {
    install(fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    fixture.home().join(".agents/skills")
}

/// Earlier builds' browser, conductor, plan and task stubs go,
/// and the current stubs are written in their place.
#[test]
fn earlier_builds_retired_stubs_give_way_to_the_current_ones() {
    let fixture = Fixture::new();
    let root = earlier_build_folder(&fixture);
    assert_eq!(
        agent(&status(&fixture.target), "grok").skill.state,
        ComponentState::Outdated
    );

    let report = apply(&fixture.target, &Scope::automatic());

    assert_eq!(
        agent(&report, "grok").skill.state,
        ComponentState::Installed
    );
    assert!(!root.join("hide-browser").exists());
    assert!(!root.join("hide-conductor").exists());
    assert!(!root.join("hide-plan").exists());
    assert!(!root.join("hide-task").exists());
    for skill in SKILLS {
        assert_eq!(
            std::fs::read_to_string(skill.file_in(&root)).unwrap(),
            skill.text(),
            "{}",
            skill.name
        );
    }
    assert!(
        GUIDE_SKILL
            .text()
            .contains("description: \"Only for a session in a pane Hide manages")
    );
    // The guide's stub carries the session-start note's intent table.
    assert!(
        GUIDE_SKILL
            .text()
            .contains(hide_agent_hooks::intent_table!())
    );
    assert!(GUIDE_SKILL.text().contains("<!-- hide-skill@17:"));
    assert!(!GUIDE_SKILL.text().contains("hide task help"));
    // The mission's stub names missions and the Conductor for the agent
    // choosing it, and sends it to the help that owns the commands.
    assert!(
        MISSION_SKILL
            .text()
            .starts_with("---\nname: hide-mission\n")
    );
    assert!(
        MISSION_SKILL
            .text()
            .contains("description: \"Conduct a mission of agents in Hide")
    );
    assert!(MISSION_SKILL.text().contains("Run `hide mission help`"));
    for rule in [
        "explicitly asks for a mission or invokes `/hide-mission`",
        "do not ask which way to work again",
        "The operator asks for planning first or review",
        "two or more PRs or work in parallel",
        "Another agent needs to review or check",
        "long enough to fill the conversation context",
        "first ask the operator in one line: Shall I run this as a mission, or do it directly?",
        "Wait for their answer and follow it",
        "If none applies, do the work directly without asking",
    ] {
        assert!(MISSION_SKILL.text().contains(rule), "{rule}");
    }
    assert!(!MISSION_SKILL.text().contains("hide task help"));
    assert!(MISSION_SKILL.text().contains("<!-- hide-skill@4:"));
    // The issue stub names the bug and sends the agent to the help that owns
    // the procedure and the template.
    assert!(ISSUE_SKILL.text().starts_with("---\nname: hide-issue\n"));
    assert!(
        ISSUE_SKILL
            .text()
            .contains("description: \"Report a bug in Hide itself")
    );
    assert!(ISSUE_SKILL.text().contains("run `hide issue help`"));
    assert!(ISSUE_SKILL.text().contains("<!-- hide-skill@2:"));
    // The session-start table sends the agent to it.
    assert!(
        GUIDE_SKILL
            .text()
            .contains("`hide issue help`, which the `hide-issue` skill")
    );
}

/// The retired entry must match the file shipped before the merge exactly.
#[test]
fn the_retired_task_text_is_the_previous_builds_output() {
    let retired = RETIRED_SKILLS
        .iter()
        .find(|skill| skill.name == "hide-task")
        .unwrap();
    assert_eq!(retired.texts, &[TASK_V1_TEXT]);
}

fn three_stub_folder(fixture: &Fixture) -> PathBuf {
    let root = written_folder(fixture);
    std::fs::write(root.join("hide-mission/SKILL.md"), MISSION_V1_TEXT).unwrap();
    std::fs::create_dir_all(root.join("hide-task")).unwrap();
    std::fs::write(root.join("hide-task/SKILL.md"), TASK_V1_TEXT).unwrap();
    root
}

#[test]
fn three_installed_stubs_converge_to_two_in_one_update() {
    let fixture = Fixture::new();
    let root = three_stub_folder(&fixture);
    assert_eq!(
        agent(&status(&fixture.target), "grok").skill.state,
        ComponentState::Outdated
    );

    for _ in 0..2 {
        let report = apply(&fixture.target, &Scope::automatic());
        assert_eq!(
            agent(&report, "grok").skill.state,
            ComponentState::Installed
        );
        let mut names: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["hide", "hide-issue", "hide-mission"]);
        assert_eq!(
            std::fs::read_to_string(root.join("hide-mission/SKILL.md")).unwrap(),
            MISSION_SKILL.text()
        );
    }
}

#[test]
fn an_edited_task_stub_survives_updates_reinstall_and_uninstall() {
    let fixture = Fixture::new();
    let root = three_stub_folder(&fixture);
    let file = root.join("hide-task/SKILL.md");
    let edited = format!("{TASK_V1_TEXT}Always ask me first.\n");
    std::fs::write(&file, &edited).unwrap();

    for scope in [
        Scope::automatic(),
        Scope::automatic(),
        Scope::agents(["grok"], []),
    ] {
        let report = apply(&fixture.target, &scope);
        assert_eq!(
            agent(&report, "grok").skill.state,
            ComponentState::Installed
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);
    }
    apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);
    assert!(!root.join("hide").exists());
    assert!(!root.join("hide-mission").exists());
}

#[test]
fn uninstall_removes_an_unedited_task_stub_and_keeps_other_files() {
    let fixture = Fixture::new();
    let root = three_stub_folder(&fixture);
    let note = root.join("hide-task/notes.md");
    std::fs::write(&note, "My task notes").unwrap();

    apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));

    assert!(!root.join("hide-task/SKILL.md").exists());
    assert!(!root.join("hide").exists());
    assert!(!root.join("hide-mission").exists());
    assert_eq!(std::fs::read_to_string(note).unwrap(), "My task notes");
}

/// Every `hide-conductor` a build wrote under that name gives way to
/// `hide-mission`; one the operator edited, and a `hide-conductor` folder of
/// their own, stay as they are.
#[test]
fn the_renamed_conductor_stub_goes_and_the_operators_own_stays() {
    let conductor = RETIRED_SKILLS
        .iter()
        .find(|skill| skill.name == "hide-conductor")
        .unwrap();
    // The last conductor version was renamed to mission v1 without changes.
    assert_eq!(
        conductor.texts.last().unwrap().to_string(),
        MISSION_V1_TEXT
            .replace("name: hide-mission", "name: hide-conductor")
            .replace("hide-skill@1:", "hide-skill@3:")
    );
    for (index, text) in conductor.texts.iter().enumerate() {
        let fixture = Fixture::new();
        let root = written_folder(&fixture);
        let file = root.join("hide-conductor/SKILL.md");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        assert_eq!(
            agent(&status(&fixture.target), "grok").skill.state,
            ComponentState::Outdated,
            "version {}",
            index + 1
        );

        apply(&fixture.target, &Scope::automatic());

        assert!(
            !root.join("hide-conductor").exists(),
            "version {}",
            index + 1
        );
        assert_eq!(
            std::fs::read_to_string(MISSION_SKILL.file_in(&root)).unwrap(),
            MISSION_SKILL.text()
        );
    }

    let edited = format!("{}Always ask me first.\n", conductor.texts.last().unwrap());
    let own = "---\nname: hide-conductor\ndescription: my own conductor\n---\n\nDo it my way.\n";
    for kept in [edited.as_str(), own] {
        let fixture = Fixture::new();
        let root = written_folder(&fixture);
        let file = root.join("hide-conductor/SKILL.md");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, kept).unwrap();

        let report = apply(&fixture.target, &Scope::automatic());
        apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));

        assert_eq!(
            agent(&report, "grok").skill.state,
            ComponentState::Installed
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), kept);
    }
}

#[test]
fn an_old_stub_the_operator_edited_stays_and_the_rest_go() {
    let fixture = Fixture::new();
    let root = earlier_build_folder(&fixture);
    let browser = root.join("hide-browser/SKILL.md");
    let edited = std::fs::read_to_string(&browser).unwrap() + "Always ask me first.\n";
    std::fs::write(&browser, &edited).unwrap();

    let report = apply(&fixture.target, &Scope::automatic());

    assert_eq!(
        agent(&report, "grok").skill.state,
        ComponentState::Installed
    );
    assert_eq!(std::fs::read_to_string(&browser).unwrap(), edited);
    for skill in SKILLS {
        assert_eq!(
            std::fs::read_to_string(skill.file_in(&root)).unwrap(),
            skill.text(),
            "{}",
            skill.name
        );
    }
    // The kept file settles the folder: a second pass finds it current.
    assert_eq!(
        agent(&status(&fixture.target), "grok").skill.state,
        ComponentState::Installed
    );

    // Switching every reader off takes Hide's stubs out and keeps the edit.
    apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));
    for skill in SKILLS {
        assert!(!root.join(skill.name).exists(), "{}", skill.name);
    }
    assert_eq!(std::fs::read_to_string(&browser).unwrap(), edited);
}

#[test]
fn a_recorded_folder_with_only_edited_old_stubs_waits_for_reinstall() {
    let fixture = Fixture::new();
    let root = earlier_build_folder(&fixture);
    // The folder holds only what the operator edited: the retired stubs
    // with their words, and none of Hide's current stubs.
    for name in RETIRED_SKILLS.map(|skill| skill.name) {
        let path = root.join(name).join("SKILL.md");
        let edited = std::fs::read_to_string(&path).unwrap() + "Mine now.\n";
        std::fs::write(&path, edited).unwrap();
    }

    // The operator's edits decide nothing, and a recorded folder without
    // Hide's stubs reads as their removal: no pass writes them back.
    let report = apply(&fixture.target, &Scope::automatic());
    assert_eq!(agent(&report, "grok").skill.state, ComponentState::Removed);
    for skill in SKILLS {
        assert!(!root.join(skill.name).exists(), "{}", skill.name);
    }

    // Reinstall does, and the edited file stays.
    let report = apply(&fixture.target, &Scope::agents(["grok"], []));
    assert_eq!(
        agent(&report, "grok").skill.state,
        ComponentState::Installed
    );
    for skill in SKILLS {
        assert!(skill.file_in(&root).is_file(), "{}", skill.name);
    }
    for name in RETIRED_SKILLS.map(|skill| skill.name) {
        assert!(root.join(name).join("SKILL.md").is_file(), "{name}");
    }
}

#[test]
fn switching_every_reader_off_takes_an_old_stub_out_too() {
    let fixture = Fixture::new();
    let root = earlier_build_folder(&fixture);

    apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));

    for name in RETIRED_SKILLS.map(|skill| skill.name) {
        assert!(!root.join(name).exists(), "{name}");
    }
}

#[test]
fn switching_an_agent_off_takes_only_hides_pieces_and_keeps_a_folder_another_agent_reads() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    install(&fixture, "codex", ".codex");
    let settings = r#"{"version":1,"hooks":{"SessionStart":[{"command":"/opt/other/start.sh"}]}}"#;
    std::fs::create_dir_all(grok_hooks(&fixture).parent().unwrap()).unwrap();
    std::fs::write(grok_hooks(&fixture), settings).unwrap();
    apply(&fixture.target, &Scope::agents(["grok"], []));
    assert!(shared_skill(&fixture).is_file());

    let report = apply(&fixture.target, &Scope::agents([], ["grok"]));

    let grok = agent(&report, "grok");
    assert!(!grok.enabled);
    assert_eq!(grok.hook.as_ref().unwrap().state, ComponentState::Off);
    let left: Value =
        serde_json::from_str(&std::fs::read_to_string(grok_hooks(&fixture)).unwrap()).unwrap();
    assert_eq!(left["version"], 1);
    assert_eq!(left["hooks"]["SessionStart"].as_array().unwrap().len(), 1);
    assert!(left.to_string().contains("/opt/other/start.sh"));
    assert!(!left.to_string().contains("hide-guidance"));
    // Codex reads the shared folder and is still on.
    assert!(shared_skill(&fixture).is_file());
    assert_eq!(record(&fixture)["agents"]["grok"], false);

    // No later pass puts it back.
    apply(&fixture.target, &Scope::automatic());
    assert!(
        !std::fs::read_to_string(grok_hooks(&fixture))
            .unwrap()
            .contains("hide-guidance")
    );

    // Once no agent that reads the folder is on, the stub goes.
    apply(&fixture.target, &Scope::agents([], ["codex"]));
    assert!(!shared_skill(&fixture).exists());
}

#[test]
fn every_skill_folder_gets_the_stub() {
    let fixture = Fixture::new();
    install(&fixture, "claude", ".claude");
    install(&fixture, "grok", ".grok");
    install(&fixture, "agy", ".gemini/config");
    let report = apply(
        &fixture.target,
        &Scope::agents(["claude-code", "grok", "antigravity"], []),
    );
    for id in ["claude-code", "grok", "antigravity"] {
        assert_eq!(
            agent(&report, id).skill.state,
            ComponentState::Installed,
            "{id}"
        );
    }
    for folder in [".claude/skills", ".agents/skills", ".gemini/config/skills"] {
        for skill in SKILLS {
            let path = fixture
                .home()
                .join(folder)
                .join(skill.name)
                .join("SKILL.md");
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                skill.text(),
                "{path:?}"
            );
        }
    }
    assert!(GUIDE_SKILL.text().contains("run `hide guide`"));
}

#[test]
fn a_skill_that_hide_did_not_write_is_left_alone_and_reported() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    let own = shared_skill(&fixture);
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "---\nname: hide\n---\nmine\n").unwrap();

    let report = apply(&fixture.target, &Scope::agents(["grok"], []));

    assert_eq!(agent(&report, "grok").skill.state, ComponentState::Absent);
    assert!(!agent(&report, "grok").needs_attention());
    assert_eq!(
        std::fs::read_to_string(&own).unwrap(),
        "---\nname: hide\n---\nmine\n"
    );
    apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));
    assert_eq!(
        std::fs::read_to_string(&own).unwrap(),
        "---\nname: hide\n---\nmine\n"
    );
}

#[test]
fn an_operators_own_hide_skill_is_left_alone() {
    let fixture = Fixture::new();
    install(&fixture, "claude", ".claude");
    let mine = "---\nname: hide\n---\nmy notes on hiding files\n";
    let own = fixture
        .home()
        .join(".claude/skills")
        .join(GUIDE_SKILL.name)
        .join("SKILL.md");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, mine).unwrap();

    let report = apply(&fixture.target, &Scope::automatic());

    let skill = &agent(&report, "claude-code").skill;
    assert_eq!(skill.state, ComponentState::Absent);
    assert_eq!(
        skill.reason.as_deref(),
        Some("a skill named hide that Hide did not write is already there; Hide left it alone")
    );
    assert_eq!(
        skill.why,
        Some(crate::PartWhy {
            cause: crate::PartCause::Foreign,
            value: Some("hide".to_owned()),
        })
    );
    assert_eq!(std::fs::read_to_string(&own).unwrap(), mine);

    // Switching Claude Code off leaves the operator's file.
    apply(&fixture.target, &Scope::agents([], ["claude-code"]));
    assert_eq!(std::fs::read_to_string(&own).unwrap(), mine);
}

#[test]
fn an_agents_own_folder_is_not_created_for_its_skill() {
    let fixture = Fixture::new();
    std::fs::remove_dir_all(fixture.home().join(".claude")).unwrap();
    installed(&fixture.programs(), "claude");

    apply(&fixture.target, &Scope::automatic());

    assert!(!fixture.home().join(".claude").exists());
}

#[test]
fn claude_code_and_codex_are_on_without_a_choice_and_off_removes_the_hook_part() {
    let fixture = Fixture::new();

    let report = apply(&fixture.target, &Scope::automatic());

    let claude = agent(&report, "claude-code");
    assert!(claude.enabled);
    assert_eq!(
        claude.hook.as_ref().unwrap().state,
        ComponentState::Installed
    );
    assert_eq!(claude.skill.state, ComponentState::Installed);
    assert!(
        fixture
            .home()
            .join(".claude/skills")
            .join(GUIDE_SKILL.name)
            .join("SKILL.md")
            .is_file()
    );

    let report = apply(&fixture.target, &Scope::agents([], ["claude-code"]));

    let claude = agent(&report, "claude-code");
    assert!(!claude.enabled);
    assert_eq!(claude.hook.as_ref().unwrap().state, ComponentState::Off);
    assert_eq!(
        state(&report, ComponentId::ClaudeCodeHook),
        ComponentState::Off
    );
    assert!(!fixture.settings().contains("hide-subagents@"));
    assert!(fixture.settings().contains("/opt/other/notify.sh start"));
    assert!(
        !fixture
            .home()
            .join(".claude/skills")
            .join(GUIDE_SKILL.name)
            .exists()
    );

    apply(&fixture.target, &Scope::automatic());
    assert!(!fixture.settings().contains("hide-subagents@"));

    let report = apply(&fixture.target, &Scope::agents(["claude-code"], []));
    assert_eq!(
        state(&report, ComponentId::ClaudeCodeHook),
        ComponentState::Installed
    );
    assert!(fixture.settings().contains("hide-subagents@"));
}

#[test]
fn removing_a_machine_takes_every_marked_piece_and_nothing_else() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));

    let removed = remove(&fixture.target);

    assert!(removed.agents.iter().any(|(code, _)| code == "hook:grok"));
    assert!(!shared_skill(&fixture).exists());
    assert!(
        !std::fs::read_to_string(grok_hooks(&fixture))
            .map(|text| text.contains("hide-guidance"))
            .unwrap_or(false)
    );
}

#[test]
fn the_shared_stub_goes_when_the_last_agent_reading_it_is_switched_off_even_with_codex_not_installed()
 {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    assert!(shared_skill(&fixture).is_file());

    // Codex is on by default but not installed here, so it reads nothing.
    apply(&fixture.target, &Scope::agents([], ["grok"]));

    assert!(!shared_skill(&fixture).exists());
}

#[test]
fn a_switch_off_that_left_hides_stub_behind_does_not_read_as_off() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    // The choice is off and Hide's stub is still there, as a removal that
    // failed would leave it.
    let mut text = record(&fixture);
    text["agents"]["grok"] = serde_json::json!(false);
    std::fs::write(
        fixture.home().join(".hide/kit/installed.json"),
        text.to_string(),
    )
    .unwrap();

    let report = status(&fixture.target);

    let grok = agent(&report, "grok");
    assert_eq!(grok.skill.state, ComponentState::Failed, "{grok:?}");
    assert!(
        grok.skill
            .reason
            .as_deref()
            .unwrap()
            .contains("switch the agent on and off again")
    );
}

#[test]
fn an_agent_found_only_by_its_program_reports_its_folder_as_not_made_yet() {
    let fixture = Fixture::new();
    std::fs::remove_dir_all(fixture.home().join(".claude")).unwrap();
    installed(&fixture.programs(), "claude");

    let report = apply(&fixture.target, &Scope::automatic());

    let claude = agent(&report, "claude-code");
    assert_eq!(claude.skill.state, ComponentState::Absent);
    assert!(!claude.needs_attention());
}

#[test]
fn a_claude_folder_made_after_a_pass_gets_its_hook_and_skill_on_the_next_pass() {
    // with-hide/hide-private#662: a device joined before Claude Code was
    // first started there.
    let fixture = Fixture::new();
    std::fs::remove_dir_all(fixture.home().join(".claude")).unwrap();
    installed(&fixture.programs(), "claude");

    let report = apply(&fixture.target, &Scope::automatic());
    let claude = agent(&report, "claude-code");
    let hook = claude.hook.as_ref().unwrap();
    assert_eq!(hook.state, ComponentState::Absent, "{report:?}");
    assert_eq!(hook.why.as_ref().unwrap().cause, PartCause::AgentAbsent);

    // Claude Code's first start makes its folder; a read sees the hook
    // waiting to go in, and the next pass puts it in.
    std::fs::create_dir_all(fixture.home().join(".claude")).unwrap();
    let read = status(&fixture.target);
    let claude = agent(&read, "claude-code");
    assert_eq!(
        claude.hook.as_ref().unwrap().state,
        ComponentState::NotInstalled
    );
    assert!(claude.needs_attention());

    let report = apply(&fixture.target, &Scope::automatic());
    let claude = agent(&report, "claude-code");
    assert_eq!(
        claude.hook.as_ref().unwrap().state,
        ComponentState::Installed,
        "{report:?}"
    );
    assert_eq!(claude.skill.state, ComponentState::Installed);
    assert_eq!(
        state(&report, ComponentId::ClaudeCodeHook),
        ComponentState::Installed
    );
    assert!(fixture.settings().contains("hide-agent-hooks"));
}

#[test]
fn a_file_that_only_mentions_the_marker_is_not_hides_stub() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    let own = shared_skill(&fixture);
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    // The marker's words sit in the body, not in the line Hide writes.
    let mine = "---\nname: hide\n---\nsee hide-skill@1 in the docs\n";
    std::fs::write(&own, mine).unwrap();

    let report = apply(&fixture.target, &Scope::agents(["grok"], []));
    assert_eq!(agent(&report, "grok").skill.state, ComponentState::Absent);
    apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));

    assert_eq!(std::fs::read_to_string(&own).unwrap(), mine);
}

#[test]
fn an_edited_stub_is_reported_and_only_reinstall_puts_hides_text_back() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    let path = shared_skill(&fixture);
    let hide_text = std::fs::read_to_string(&path).unwrap();
    let edited = format!("{hide_text}\nMy own note for this agent.\n");
    std::fs::write(&path, &edited).unwrap();

    // No automatic pass overwrites the operator's change.
    let report = apply(&fixture.target, &Scope::automatic());
    let grok = agent(&report, "grok");
    assert_eq!(grok.skill.state, ComponentState::Outdated);
    assert!(grok.skill.reason.as_deref().unwrap().contains("edited"));
    assert!(grok.needs_attention());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);

    // Switching the agent off keeps what they wrote as well.
    let off = apply(&fixture.target, &Scope::agents([], ["grok", "codex"]));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
    assert_eq!(
        agent(&off, "grok").skill.state,
        ComponentState::Off,
        "an edited stub is the operator's file, so the switch is Off"
    );

    // Reinstall (switching on again) restores Hide's text.
    apply(&fixture.target, &Scope::agents(["grok"], []));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), hide_text);
}

#[test]
fn a_folder_the_agent_makes_is_not_the_agent_being_installed() {
    // Each agent's folder alone: an editor makes `~/.grok` without the
    // `grok` CLI, and Pi's installer keeps `~/.pi/agent` around.
    for (program, id, folder) in [
        ("pi", "pi", ".pi/agent"),
        ("grok", "grok", ".grok"),
        ("omp", "omp", ".omp/agent"),
    ] {
        let fixture = Fixture::new();
        set_up(&fixture, folder);
        let report = apply(&fixture.target, &Scope::agents([id], []));
        let row = agent(&report, id);
        assert_eq!(row.availability, Availability::NotInstalled, "{id}");
        assert!(record(&fixture).get("agents").is_none(), "{id}");

        // Its program is what makes it installed.
        installed(&fixture.programs(), program);
        assert_eq!(
            agent(&status(&fixture.target), id).availability,
            Availability::Available,
            "{id}"
        );
    }
}

#[test]
fn an_agent_whose_program_is_gone_keeps_what_hide_put_down_until_it_is_switched_off() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    apply(&fixture.target, &Scope::agents(["grok"], []));
    assert!(shared_skill(&fixture).is_file());
    std::fs::remove_file(program_file(&fixture.programs(), "grok")).unwrap();
    let tree = home_tree(fixture.home());

    let report = apply(&fixture.target, &Scope::automatic());

    // Nothing is taken out or written: the operator's choice and Hide's
    // pieces stay as they were, so the agent is whole again once its
    // program is back.
    assert_eq!(home_tree(fixture.home()), tree);
    assert_eq!(record(&fixture)["agents"]["grok"], true);
    let grok = agent(&report, "grok");
    assert_eq!(grok.availability, Availability::NotInstalled);
    assert!(grok.enabled, "the switch stays so it can be turned off");
    assert!(
        grok.chosen,
        "the record holds the operator's choice, which is what keeps the row's switch"
    );
    assert!(!grok.needs_attention(), "nothing for Reinstall to do");
    for piece in [&grok.skill, grok.hook.as_ref().unwrap()] {
        assert_eq!(piece.state, ComponentState::Absent, "{grok:?}");
        assert!(
            piece
                .reason
                .as_deref()
                .unwrap()
                .contains("`grok` is not found"),
            "{piece:?}"
        );
    }

    // The switch still takes Hide's pieces out.
    let report = apply(&fixture.target, &Scope::agents([], ["grok"]));

    assert!(!agent(&report, "grok").enabled);
    assert!(!shared_skill(&fixture).exists());
    assert!(
        !std::fs::read_to_string(grok_hooks(&fixture))
            .map(|text| text.contains("hide-guidance"))
            .unwrap_or(false)
    );
}

#[test]
fn an_agent_on_only_by_default_with_no_program_reports_no_operator_choice() {
    let fixture = Fixture::new();
    // A machine that already has a record, so the first-run hold does not
    // switch the default-on agents off.
    apply(&fixture.target, &Scope::agents([], ["grok"]));

    let report = status(&fixture.target);

    let codex = agent(&report, "codex");
    assert_eq!(codex.availability, Availability::NotInstalled);
    assert!(codex.enabled, "Codex is on by default");
    assert!(!codex.chosen, "{codex:?}");
    // Switched off by the operator, the choice is on record whatever it is.
    assert!(agent(&report, "grok").chosen);
}

/// An agent a definition file adds has its switch alone in the record
/// (mission-164): a switch off is kept and reported, a switch on forgets it,
/// and neither answers the first-run question, which is about the agents
/// Hide installs for.
#[test]
fn an_added_agent_s_switch_off_is_kept_and_reported_and_its_switch_on_forgets_it() {
    let fixture = Fixture::new();
    let before = apply(&fixture.target, &Scope::automatic());

    // `opencode` is a retired adapter's id, which an operator's file may take
    // again: retiring the adapter on every pass must not forget the switch.
    let off = apply(&fixture.target, &Scope::agents([], ["claw", "opencode"]));
    assert_eq!(off.added_off, ["claw", "opencode"]);
    assert_eq!(
        off.held_for_onboarding, before.held_for_onboarding,
        "the first-run question is not answered by it"
    );
    assert_eq!(
        apply(&fixture.target, &Scope::automatic()).added_off,
        ["claw", "opencode"]
    );
    assert_eq!(status(&fixture.target).added_off, ["claw", "opencode"]);
    assert!(off.agents.iter().all(|agent| agent.id != "claw"));
    // The record keeps them under keys of their own, never as plain ids.
    let record = crate::record::load(&fixture.target.home, &fixture.target.install).unwrap();
    assert_eq!(record.agent_choice("opencode"), None);
    assert_eq!(record.agent_choice("added:opencode"), Some(false));

    let on = apply(&fixture.target, &Scope::agents(["claw", "opencode"], []));
    assert!(on.added_off.is_empty());
    assert!(status(&fixture.target).added_off.is_empty());
}

/// An agent of the catalog may have been only such an agent before Hide
/// started it in panes, as Hermes was: a switch off kept from then stays
/// until its own row is switched on, which forgets it, so it never holds back
/// what the operator turned on since.
#[test]
fn a_switch_off_kept_from_before_an_agent_had_a_row_ends_when_the_row_is_switched_on() {
    let fixture = Fixture::new();
    let mut record = crate::record::load(&fixture.target.home, &fixture.target.install).unwrap();
    for row in ADAPTERS {
        record.set_added_off(row.id, true);
    }
    crate::record::save(&fixture.target.home, &record).unwrap();
    assert_eq!(status(&fixture.target).added_off.len(), ADAPTERS.len());

    let on = apply(
        &fixture.target,
        &Scope::agents(ADAPTERS.iter().map(|row| row.id), []),
    );
    assert!(on.added_off.is_empty(), "{:?}", on.added_off);
    assert!(on.agents.iter().all(|agent| agent.enabled));
}

/// Every agent Hide offers, switched on where it is installed, is on and has
/// its hook after the passes that follow, each of which takes out what Hide
/// put down for the agents it stopped supporting. One that came back while its
/// retired row stayed would lose its switch and its hook at the next start,
/// with nothing said.
#[test]
fn an_agent_switched_on_keeps_its_switch_and_its_hook_through_the_passes_after_it() {
    let fixture = Fixture::new();
    for row in ADAPTERS {
        installed(&fixture.programs(), row.executables[0]);
        let folder = hide_agent_adapter::adapter(row.id)
            .unwrap()
            .place_in(fixture.home(), hide_agent_adapter::AccountPath::State);
        std::fs::create_dir_all(folder).unwrap();
    }
    // The settings an agent keeps its list of plugins in, which its first run
    // leaves and Hide never makes.
    for hook in status(&fixture.target)
        .agents
        .iter()
        .filter_map(|agent| agent.hook.as_ref())
    {
        if let Some(settings) = &hook.settings {
            std::fs::write(settings, "# the operator's own\n").unwrap();
        }
    }
    let on = apply(
        &fixture.target,
        &Scope::agents(ADAPTERS.iter().map(|row| row.id), []),
    );
    apply(&fixture.target, &Scope::automatic());
    let after = apply(&fixture.target, &Scope::automatic());

    let hook =
        |report: &KitReport, id: &str| agent(report, id).hook.as_ref().map(|hook| hook.state);
    let mut lost = Vec::new();
    for row in ADAPTERS {
        assert_eq!(
            hook(&on, row.id),
            Some(ComponentState::Installed),
            "{}: switched on, its hook did not go in, so nothing after it is proven; the report \
             says why, and what the agent's first run leaves is made above: {:?}",
            row.id,
            agent(&on, row.id)
        );
        let now = agent(&after, row.id);
        if !(now.enabled && now.chosen) || hook(&after, row.id) != Some(ComponentState::Installed) {
            lost.push(format!(
                "{}: on is {}, chosen is {}, its hook is {:?}. When Hide once stopped supporting \
                 it, take its row, and what only that row uses, out of `RETIRED` \
                 (hide-kit/src/retired_agents.rs)",
                row.id,
                now.enabled,
                now.chosen,
                hook(&after, row.id)
            ));
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// Hermes loads only the plugins its settings list, so the report names both
/// files Hide writes, before anything is written too: the first run says
/// what will change.
#[test]
fn hermess_hook_names_the_settings_that_turn_its_plugin_on() {
    let fixture = Fixture::new();
    installed(&fixture.home().join(".local/bin"), "hermes");
    let account = adapter_place(
        &fixture,
        hide_agent_adapter::AgentId::Hermes,
        hide_agent_adapter::AccountPath::State,
    );
    std::fs::create_dir_all(&account).unwrap();

    let hook = agent(&status(&fixture.target), "hermes")
        .hook
        .clone()
        .unwrap();

    assert_eq!(hook.state, ComponentState::Off);
    assert_eq!(
        hook.settings.as_deref().map(Path::new),
        Some(&*account.join("config.yaml"))
    );
}

#[test]
fn a_report_from_a_build_that_predates_chosen_reads_as_no_choice() {
    let fixture = Fixture::new();
    let report = status(&fixture.target);
    let mut wire = serde_json::to_value(agent(&report, "codex")).unwrap();
    wire.as_object_mut().unwrap().remove("chosen");

    let parsed: AgentReport = serde_json::from_value(wire).unwrap();

    assert!(!parsed.chosen);
}

/// A stand-in login shell that puts `~/.grok/bin` on its `PATH`, as Grok's
/// installer does in `~/.zshrc`, and counts how often it is asked. Its `PATH`
/// is that folder alone, so this process's own `PATH` stays out of the
/// search as in every other test. Windows has no login shell to ask.
#[cfg(unix)]
fn grok_login_shell(fixture: &Fixture) -> PathBuf {
    let shell = fixture.root.join("bin/login-shell");
    program(
        &shell,
        "#!/bin/sh\n[ \"$1\" = -ilc ] || exit 64\necho x >> \"${HOME%/*}/shell-asked\"\necho 'Last login: today'\nPATH=\"$HOME/.grok/bin\"\nexport PATH\neval \"$2\"\n",
    );
    shell
}

#[cfg(unix)]
#[test]
fn a_program_on_the_login_shells_path_is_installed_and_the_shell_is_asked_again_only_after_its_files_change()
 {
    let mut fixture = Fixture::new();
    executable(&fixture.home().join(".grok/bin/grok"), "#!/bin/sh\n");
    assert_eq!(
        agent(&status(&fixture.target), "grok").availability,
        Availability::NotInstalled,
        "no other folder this test searches holds it"
    );
    fixture.target.login_shell = Some(grok_login_shell(&fixture));
    let asked = || {
        std::fs::read_to_string(fixture.root.join("shell-asked"))
            .map(|text| text.lines().count())
            .unwrap_or(0)
    };

    for _ in 0..3 {
        assert_eq!(
            agent(&status(&fixture.target), "grok").availability,
            Availability::Available
        );
    }
    assert_eq!(asked(), 1, "Settings re-reads the kit every few seconds");

    // An installer that adds its folder edits a startup file.
    std::fs::write(
        fixture.home().join(".zshrc"),
        "export PATH=\"$HOME/.kilo/bin:$PATH\"\n",
    )
    .unwrap();
    status(&fixture.target);
    assert_eq!(asked(), 2);
}

/// The feedback of 2026-10-27: the operator's terminal ran an nvm copy of
/// the agent, which its startup files put on the `PATH`, while an older copy
/// sat in `~/.local/bin`; Hide asked the older one for its version and
/// refused the hook as needing an update the operator had already made. The
/// version is asked of the copy the login shell finds, run with the `PATH`
/// it was found on (the nvm copy is a script that runs nvm's `node`), and a
/// refusal names the copy it judged.
#[cfg(unix)]
#[test]
fn the_hook_is_judged_by_the_copy_the_login_shell_runs_not_an_older_one_in_an_install_folder() {
    let mut fixture = Fixture::new();
    // Started before the pass, so the version probe's bound does not wait on
    // the system's first-start check of a new file (`stand_ins`).
    answering(&fixture.programs(), "claude", "2.1.100 (Claude Code)");
    program(
        &fixture.home().join(".nvm/bin/claude"),
        "#!/bin/sh\nexec hide-fixture-node \"$@\"\n",
    );
    program(
        &fixture.home().join(".nvm/bin/hide-fixture-node"),
        "#!/bin/sh\necho '2.1.300 (Claude Code)'\n",
    );
    let shell = fixture.root.join("bin/login-shell");
    program(
        &shell,
        "#!/bin/sh\n[ \"$1\" = -ilc ] || exit 64\nPATH=\"$HOME/.nvm/bin\"\nexport PATH\neval \"$2\"\n",
    );

    let refused = apply(&fixture.target, &Scope::automatic());
    let hook = agent(&refused, "claude-code").hook.clone().unwrap();
    assert_ne!(hook.state, ComponentState::Installed);
    let reason = hook.reason.unwrap();
    assert!(
        reason.contains("2.1.100") && reason.contains(".local/bin/claude"),
        "{reason}"
    );

    fixture.target.login_shell = Some(shell);
    let report = apply(&fixture.target, &Scope::automatic());
    assert_eq!(
        agent(&report, "claude-code").hook.as_ref().unwrap().state,
        ComponentState::Installed
    );
}

/// Every agent whose hook, plugin or extension the kit writes (beside Claude
/// Code's and Codex's kit parts above) gets it only from a CLI at least as new
/// as the oldest version it was proven on: an older one is refused with the
/// agent, the version it answered, the program's path and the minimum, and
/// nothing of Hide's is written; the same CLI at its minimum gets it.
#[test]
fn an_agent_older_than_its_minimum_version_gets_no_hook_plugin_or_extension() {
    let fixture = Fixture::new();
    let agents = [
        ("grok", "grok", ".grok"),
        ("pi", "pi", ".pi/agent"),
        ("omp", "omp", ".omp/agent"),
        ("antigravity", "agy", ".gemini/config"),
    ];
    for (_, name, folder) in agents {
        answering(&fixture.programs(), name, "0.0.1");
        set_up(&fixture, folder);
    }

    let refused = apply(
        &fixture.target,
        &Scope::agents(agents.map(|(id, ..)| id), []),
    );
    for (id, name, _) in agents {
        let minimum = crate::agents::adapter(id).unwrap().minimum;
        let hook = agent(&refused, id).hook.clone().unwrap();
        assert_eq!(hook.state, ComponentState::Failed, "{id}: {hook:?}");
        assert_eq!(
            hook.why,
            Some(crate::PartWhy {
                cause: PartCause::UpdateAgent,
                value: Some(minimum.to_owned()),
            }),
            "{id}"
        );
        // The row says what to update and how: omp's and agy's installers
        // leave their program in `~/.local/bin`, while a Grok or Pi there
        // came from no way their vendors document, so it gets no
        // command. No vendor leaves a batch file there on Windows.
        let command = match id {
            _ if cfg!(windows) => None,
            "omp" => Some("omp update"),
            "antigravity" => Some("curl -fsSL https://antigravity.google/cli/install.sh | bash"),
            _ => None,
        };
        let update = agent(&refused, id).update.clone().unwrap();
        // As paths, since Windows takes either separator.
        assert_eq!(
            Path::new(&update.path),
            program_file(&fixture.programs(), name),
            "{id}"
        );
        let reason = hook.reason.unwrap();
        let label = crate::agents::adapter(id).unwrap().label;
        for part in [label, "0.0.1", update.path.as_str(), minimum] {
            assert!(reason.contains(part), "{id}: {reason}");
        }
        assert!(
            !Path::new(&hook.location.unwrap()).exists(),
            "{id}: Hide's file was written"
        );
        assert_eq!(
            (
                update.installed.as_str(),
                update.minimum.as_str(),
                update.command.as_deref()
            ),
            ("0.0.1", minimum, command),
            "{id}"
        );
    }

    for (id, name, _) in agents {
        let minimum = crate::agents::adapter(id).unwrap().minimum;
        answering(&fixture.programs(), name, &format!("{name} {minimum}"));
    }
    // A read after the update judges the new copy, which the core turns
    // into the next automatic pass (`Runtime::install_updated_agents`); that
    // pass installs with nothing pressed.
    let read = status(&fixture.target);
    for (id, ..) in agents {
        let row = agent(&read, id);
        assert_eq!(row.update, None, "{id}");
        assert!(row.needs_attention(), "{id}: {row:?}");
    }
    let report = apply(&fixture.target, &Scope::automatic());
    for (id, ..) in agents {
        let hook = agent(&report, id).hook.clone().unwrap();
        assert_eq!(hook.state, ComponentState::Installed, "{id}: {hook:?}");
        assert_eq!(agent(&report, id).update, None, "{id}");
    }
}

/// An agent that is off still says its copy is too old, since switching it
/// on would install nothing (the first-run choice shows it), and one that is
/// on and current says nothing even with an old copy, since nothing of
/// Hide's is refused for it.
#[test]
fn an_agent_too_old_reports_its_update_while_off_and_only_while_refused_when_on() {
    let fixture = Fixture::new();
    answering(&fixture.programs(), "omp", "omp 18.7.0");
    set_up(&fixture, ".omp/agent");
    let report = apply(&fixture.target, &Scope::agents(["omp"], []));
    assert_eq!(
        agent(&report, "omp").hook.as_ref().unwrap().state,
        ComponentState::Installed
    );

    answering(&fixture.programs(), "omp", "omp 18.6.0 (old)");
    let current = status(&fixture.target);
    assert_eq!(agent(&current, "omp").update, None);

    let off = apply(&fixture.target, &Scope::agents([], ["omp"]));
    let update = agent(&off, "omp").update.clone().unwrap();
    assert_eq!(
        (
            update.installed.as_str(),
            update.minimum.as_str(),
            update.command.as_deref()
        ),
        (
            "18.6.0",
            "18.7.0",
            // No vendor leaves a batch file there on Windows.
            (!cfg!(windows)).then_some("omp update")
        )
    );
}

#[test]
fn a_machine_the_kit_has_never_touched_waits_for_the_first_choice_before_any_agent_gets_anything() {
    let fixture = Fixture::fresh();
    install(&fixture, "codex", ".codex");
    install(&fixture, "agy", ".gemini/config");

    let report = apply(&fixture.target, &Scope::automatic());

    assert!(report.held_for_onboarding);
    for id in ["claude-code", "codex", "antigravity"] {
        let held = agent(&report, id);
        assert!(!held.enabled, "{held:?}");
        assert_eq!(held.skill.state, ComponentState::Off);
    }
    assert_eq!(
        state(&report, ComponentId::ClaudeCodeHook),
        ComponentState::Off
    );
    assert!(!fixture.settings().contains("hide-subagents@"));
    assert!(
        !fixture
            .home()
            .join(".claude/skills")
            .join(GUIDE_SKILL.name)
            .exists()
    );
    assert!(!shared_skill(&fixture).exists());
    assert!(!agy_hooks(&fixture).exists());
    // The CLI link and the retirement stage are not agents and are applied.
    assert_eq!(state(&report, ComponentId::Cli), ComponentState::Installed);

    // The next pass is not the first, and still waits: the record says so,
    // so a launch after a quit between the hold and the answer asks again.
    let again = apply(&fixture.target, &Scope::automatic());
    assert!(again.held_for_onboarding);
    assert!(!agent(&again, "claude-code").enabled);
    assert!(crate::status(&fixture.target).held_for_onboarding);

    // The operator's choice puts back what they chose and nothing else.
    let chosen = apply(&fixture.target, &Scope::agents(["claude-code"], []));
    assert!(!chosen.held_for_onboarding);
    assert!(agent(&chosen, "claude-code").enabled);
    assert_eq!(
        state(&chosen, ComponentId::ClaudeCodeHook),
        ComponentState::Installed
    );
    assert!(!agent(&chosen, "codex").enabled);
    assert!(!shared_skill(&fixture).exists());
    assert!(!crate::status(&fixture.target).held_for_onboarding);
}

#[test]
fn answering_with_nothing_chosen_is_still_an_answer() {
    let fixture = Fixture::fresh();
    install(&fixture, "codex", ".codex");
    assert!(apply(&fixture.target, &Scope::automatic()).held_for_onboarding);

    let answered = apply(&fixture.target, &Scope::first_run([]));

    assert!(!answered.held_for_onboarding);
    assert!(!agent(&answered, "claude-code").enabled);
    assert!(!agent(&answered, "codex").enabled);
    // Later passes and a status read agree, and nothing is asked again.
    assert!(!apply(&fixture.target, &Scope::automatic()).held_for_onboarding);
    assert!(!crate::status(&fixture.target).held_for_onboarding);
}

#[test]
fn the_choice_made_in_the_first_pass_wins_over_the_hold() {
    let fixture = Fixture::fresh();

    let report = apply(&fixture.target, &Scope::agents(["claude-code"], []));

    // The choice is an answer too: the machine does not ask afterwards.
    assert!(!report.held_for_onboarding);
    assert!(agent(&report, "claude-code").enabled);
    assert_eq!(
        state(&report, ComponentId::ClaudeCodeHook),
        ComponentState::Installed
    );
}

#[test]
fn a_machine_with_a_record_keeps_what_it_had_when_this_build_arrives() {
    let fixture = Fixture::new();

    let report = apply(&fixture.target, &Scope::automatic());

    assert!(!report.held_for_onboarding);
    assert!(agent(&report, "claude-code").enabled);
    assert_eq!(
        state(&report, ComponentId::ClaudeCodeHook),
        ComponentState::Installed
    );
}

fn agy_hooks(fixture: &Fixture) -> std::path::PathBuf {
    fixture.home().join(".gemini/config/hooks.json")
}

#[test]
fn agy_is_on_by_default_where_its_program_is_found_and_gets_nothing_where_it_is_not() {
    let fixture = Fixture::new();
    // Gemini CLI's folder alone is not agy.
    set_up(&fixture, ".gemini");

    let report = apply(&fixture.target, &Scope::automatic());

    let agy = agent(&report, "antigravity");
    assert!(agy.enabled, "{agy:?}");
    assert_eq!(agy.availability, Availability::NotInstalled);
    assert!(!agy_hooks(&fixture).exists());

    install(&fixture, "agy", ".gemini/config");
    let report = apply(&fixture.target, &Scope::automatic());

    let hook = agent(&report, "antigravity").hook.as_ref().unwrap();
    assert_eq!(hook.state, ComponentState::Installed, "{hook:?}");
    let block: Value =
        serde_json::from_str(&std::fs::read_to_string(agy_hooks(&fixture)).unwrap()).unwrap();
    assert!(block["hide"].is_object(), "{block}");
    // On by default, not by the operator's choice.
    assert!(!agent(&report, "antigravity").chosen);
}

#[test]
fn grok_gets_the_guidance_hook_with_the_switch_and_loses_it_with_it() {
    let file = ".grok/hooks/hide.json";
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");

    let report = apply(&fixture.target, &Scope::agents(["grok"], []));

    let hook = agent(&report, "grok").hook.as_ref().unwrap();
    assert_eq!(hook.state, ComponentState::Installed, "{hook:?}");
    let written = std::fs::read_to_string(fixture.home().join(file)).unwrap();
    assert!(written.contains(&format!(
        "hide-guidance@{}",
        hide_agent_hooks::guidance::GuidanceAgent::Grok.version()
    )));

    let report = apply(&fixture.target, &Scope::agents([], ["grok"]));

    assert_eq!(
        agent(&report, "grok").hook.as_ref().unwrap().state,
        ComponentState::Off
    );
    // Hide created the file and nothing else was in it, so the file goes.
    assert!(!fixture.home().join(file).exists());
}

/// What Hide does for each agent, from the matrix kept beside the
/// declarations and written apart from them.
#[test]
fn every_offered_agent_does_what_the_support_matrix_says_and_grok_alone_is_partial() {
    use crate::agents::Feature;
    #[derive(serde::Deserialize)]
    struct Sample {
        id: String,
        features: Vec<Feature>,
    }
    let samples: Vec<Sample> = serde_json::from_str(include_str!(
        "../../../hide-agent-adapter/tests/fixtures/support.json"
    ))
    .unwrap();
    // One Hide does not start yet is not offered.
    let offered: Vec<_> = samples
        .iter()
        .filter(|sample| sample.features.contains(&Feature::Start))
        .collect();
    assert_eq!(
        ADAPTERS.iter().map(|row| row.id).collect::<Vec<_>>(),
        offered
            .iter()
            .map(|sample| sample.id.as_str())
            .collect::<Vec<_>>()
    );
    for (row, sample) in ADAPTERS.iter().zip(offered) {
        for feature in Feature::ALL {
            assert_eq!(
                row.supports(feature),
                sample.features.contains(&feature),
                "{}: {feature:?}",
                row.id
            );
        }
        // Grok's hook takes no letters into a prompt and discards what a
        // session start prints.
        assert_eq!(row.partial(), row.id == "grok", "{}", row.id);
    }
}

#[test]
fn the_features_the_hook_gives_are_the_ones_a_hook_runtime_exists_for() {
    // Letters and Memory come from the six-event hook, a script file of
    // Hide's (Pi's and omp's extension) or agy's hook
    // block, which answers its prompt event,
    // which the hook crate speaks a dialect for; the subagent count and the
    // opener guard also come from Grok's own hook file. An agent
    // claiming them without a hook would be a popover that says more than
    // the kit installs.
    let with_runtime: Vec<&str> = ADAPTERS
        .iter()
        .filter(|row| row.supports(crate::agents::Feature::Letters))
        .map(|row| row.id)
        .collect();
    assert_eq!(
        with_runtime.len(),
        hide_agent_adapter::HookDialect::ALL
            .iter()
            .filter(|dialect| ADAPTERS.iter().any(|row| {
                hide_agent_adapter::adapter(row.id).is_some_and(|adapter| {
                    adapter
                        .prompt_hook
                        .is_some_and(|hook| hook.context && hook.dialect == **dialect)
                })
            }))
            .count()
    );
    for row in ADAPTERS {
        let declared = hide_agent_adapter::adapter(row.id).unwrap();
        // agy's hook entry answers its prompt event, so it carries letters.
        let instrumented = matches!(row.hook, HookSupport::Part(_) | HookSupport::Plugin(_))
            || matches!(row.hook, HookSupport::Guidance(agent)
                if agent.dialect().is_some() && agent.dialect() == declared.prompt_hook.filter(|hook| hook.context).map(|hook| hook.dialect));
        assert_eq!(
            row.supports(crate::agents::Feature::Letters),
            instrumented,
            "{}",
            row.id
        );
        // Memory needs the hook too, and its own declaration.
        assert_eq!(
            row.supports(crate::agents::Feature::Memory),
            instrumented && declared.memory.is_some(),
            "{}: memory",
            row.id
        );
    }
}

fn grok_hooks(fixture: &Fixture) -> PathBuf {
    fixture.home().join(".grok/hooks/hide.json")
}

#[test]
fn grok_gets_its_own_hook_file_beside_the_others_and_only_inside_its_own_folder() {
    let fixture = Fixture::new();
    install(&fixture, "grok", ".grok");
    // Another tool's file is already there and stays byte for byte.
    let herdr = br#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"/herdr.sh"}]}]}}"#;
    set_up(&fixture, ".grok/hooks");
    std::fs::write(fixture.home().join(".grok/hooks/herdr.json"), herdr).unwrap();

    let report = apply(&fixture.target, &Scope::agents(["grok"], []));
    let grok = agent(&report, "grok");
    assert_eq!(
        grok.hook.as_ref().unwrap().state,
        ComponentState::Installed,
        "{grok:?}"
    );
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(grok_hooks(&fixture)).unwrap()).unwrap();
    for event in [
        "SessionStart",
        "PreToolUse",
        "SubagentStart",
        "SubagentStop",
        "Stop",
    ] {
        let command = written["hooks"][event][0]["hooks"][0]["command"]
            .as_str()
            .unwrap_or_else(|| panic!("{event}: {written}"));
        assert!(command.contains("--runtime grok"), "{command}");
        assert!(command.contains(&format!("--event {event}")), "{command}");
    }
    assert!(written["hooks"]["PreToolUse"][0].get("matcher").is_none());
    assert_eq!(
        std::fs::read(fixture.home().join(".grok/hooks/herdr.json")).unwrap(),
        herdr
    );

    // A generated entry for a previous daemon state is safe to refresh;
    // the operator edit below must still be left alone by an automatic pass.
    let helper = fixture.target.kit_dir.join("hide-agent-hooks");
    let previous = fixture.home().join("previous-daemon-state");
    hide_agent_hooks::guidance::install(
        hide_agent_hooks::guidance::GuidanceAgent::Grok,
        fixture.home(),
        hide_agent_hooks::route::HookTarget::new(&helper, &previous).unwrap(),
    )
    .unwrap();
    let old = std::fs::read_to_string(grok_hooks(&fixture)).unwrap();
    let report = apply(&fixture.target, &Scope::automatic());
    assert_eq!(
        agent(&report, "grok").hook.as_ref().unwrap().state,
        ComponentState::Installed
    );
    assert_ne!(std::fs::read_to_string(grok_hooks(&fixture)).unwrap(), old);

    // An entry the operator edited reads Outdated and is theirs until
    // Reinstall, which puts Hide's back (B8).
    let edited = std::fs::read_to_string(grok_hooks(&fixture))
        .unwrap()
        .replace("--event Stop", "--event Stop --verbose");
    std::fs::write(grok_hooks(&fixture), &edited).unwrap();
    let report = apply(&fixture.target, &Scope::automatic());
    let hook = agent(&report, "grok").hook.clone().unwrap();
    assert_eq!(hook.state, ComponentState::Outdated, "{hook:?}");
    assert!(hook.reason.unwrap().contains("edited"));
    assert_eq!(
        std::fs::read_to_string(grok_hooks(&fixture)).unwrap(),
        edited
    );
    let report = apply(&fixture.target, &Scope::agents(["grok"], []));
    assert_eq!(
        agent(&report, "grok").hook.as_ref().unwrap().state,
        ComponentState::Installed
    );
    assert!(
        !std::fs::read_to_string(grok_hooks(&fixture))
            .unwrap()
            .contains("--verbose")
    );

    // Switched off, Hide's own file goes and Herdr's stays.
    let report = apply(&fixture.target, &Scope::agents([], ["grok"]));
    assert_eq!(
        agent(&report, "grok").hook.as_ref().unwrap().state,
        ComponentState::Off
    );
    assert!(!grok_hooks(&fixture).exists());
    assert_eq!(
        std::fs::read(fixture.home().join(".grok/hooks/herdr.json")).unwrap(),
        herdr
    );
}

#[test]
fn grok_without_its_own_folder_gets_no_folder_and_its_row_says_why() {
    let fixture = Fixture::new();
    installed(&fixture.programs(), "grok");
    let report = apply(&fixture.target, &Scope::agents(["grok"], []));
    let hook = agent(&report, "grok").hook.clone().unwrap();
    assert_eq!(hook.state, ComponentState::Absent, "{hook:?}");
    assert!(hook.reason.unwrap().contains(".grok"));
    assert!(!fixture.home().join(".grok").exists());
}

fn pi_extension(fixture: &Fixture) -> PathBuf {
    hide_agent_hooks::pi_extension::PI_PLUGIN.path(fixture.home(), None)
}

/// An operator's edit of Hide's extension: a line added at its end.
fn edited_extension(fixture: &Fixture) -> String {
    format!(
        "{}// the operator's line\n",
        std::fs::read_to_string(pi_extension(fixture)).unwrap()
    )
}

#[test]
fn pi_switched_on_gets_hides_extension_beside_herdrs_and_reads_installed() {
    let fixture = Fixture::new();
    install(&fixture, "pi", ".pi/agent");
    let herdr = fixture
        .home()
        .join(".pi/agent/extensions/herdr-agent-state.ts");
    std::fs::create_dir_all(herdr.parent().unwrap()).unwrap();
    std::fs::write(&herdr, b"herdr's extension").unwrap();

    let report = apply(&fixture.target, &Scope::agents(["pi"], []));

    let pi = agent(&report, "pi");
    let hook = pi.hook.as_ref().unwrap();
    assert_eq!(hook.state, ComponentState::Installed, "{pi:?}");
    assert_eq!(hook.location.as_deref(), pi_extension(&fixture).to_str());
    assert_eq!(
        std::fs::read_to_string(pi_extension(&fixture)).unwrap(),
        hide_agent_hooks::pi_extension::PI.text(
            hide_agent_hooks::route::HookTarget::new(
                &fixture
                    .target
                    .kit_dir
                    .join(format!("hide-agent-hooks{}", std::env::consts::EXE_SUFFIX)),
                &crate::layout::state_dir_from_process(fixture.home()),
            )
            .and_then(|target| target.of_install(&fixture.target.install))
            .unwrap()
        )
    );
    assert_eq!(std::fs::read(&herdr).unwrap(), b"herdr's extension");
    assert!(
        record(&fixture)["installed"]
            .as_array()
            .unwrap()
            .contains(&json!("hook:pi"))
    );
}

#[test]
fn an_edited_pi_extension_reads_outdated_and_stays_until_reinstall() {
    let fixture = Fixture::new();
    install(&fixture, "pi", ".pi/agent");
    apply(&fixture.target, &Scope::agents(["pi"], []));
    let edited = edited_extension(&fixture);
    std::fs::write(pi_extension(&fixture), &edited).unwrap();

    let report = apply(&fixture.target, &Scope::automatic());

    let hook = agent(&report, "pi").hook.clone().unwrap();
    assert_eq!(hook.state, ComponentState::Outdated);
    assert!(hook.reason.unwrap().contains("edited"));
    assert_eq!(
        std::fs::read_to_string(pi_extension(&fixture)).unwrap(),
        edited
    );

    // Reinstall is the agent's switch made again.
    let report = apply(&fixture.target, &Scope::agents(["pi"], []));
    assert_eq!(
        agent(&report, "pi").hook.as_ref().unwrap().state,
        ComponentState::Installed
    );
}

#[test]
fn switching_pi_off_removes_only_an_unedited_extension() {
    let fixture = Fixture::new();
    install(&fixture, "pi", ".pi/agent");
    apply(&fixture.target, &Scope::agents(["pi"], []));

    let report = apply(&fixture.target, &Scope::agents([], ["pi"]));

    assert_eq!(
        agent(&report, "pi").hook.as_ref().unwrap().state,
        ComponentState::Off
    );
    assert!(!pi_extension(&fixture).exists());
    assert!(
        !record(&fixture)["installed"]
            .as_array()
            .unwrap()
            .contains(&json!("hook:pi"))
    );

    // An edited extension is the operator's: switching off leaves it.
    apply(&fixture.target, &Scope::agents(["pi"], []));
    let edited = edited_extension(&fixture);
    std::fs::write(pi_extension(&fixture), &edited).unwrap();
    apply(&fixture.target, &Scope::agents([], ["pi"]));
    assert_eq!(
        std::fs::read_to_string(pi_extension(&fixture)).unwrap(),
        edited
    );
}

#[test]
fn pi_without_its_own_folder_gets_no_folder_made_and_says_why() {
    let fixture = Fixture::new();
    installed(&fixture.programs(), "pi");

    let report = apply(&fixture.target, &Scope::agents(["pi"], []));

    let hook = agent(&report, "pi").hook.clone().unwrap();
    assert_eq!(hook.state, ComponentState::Absent);
    assert!(hook.reason.unwrap().contains("has not created"));
    // The screen words the cause with the folder; the sentence above is the log's.
    let why = hook.why.unwrap();
    assert_eq!(why.cause, crate::PartCause::NotCreatedYet);
    assert!(Path::new(&why.value.unwrap()).ends_with(".pi/agent"));
    assert!(!fixture.home().join(".pi/agent").exists());
}

#[test]
fn an_extension_named_like_hides_that_hide_did_not_write_is_left_alone() {
    let fixture = Fixture::new();
    install(&fixture, "pi", ".pi/agent");
    std::fs::create_dir_all(pi_extension(&fixture).parent().unwrap()).unwrap();
    std::fs::write(pi_extension(&fixture), "export default function () {}\n").unwrap();

    let report = apply(&fixture.target, &Scope::agents(["pi"], []));

    let hook = agent(&report, "pi").hook.clone().unwrap();
    assert_eq!(hook.state, ComponentState::Absent);
    assert!(hook.reason.unwrap().contains("did not write"));
    assert_eq!(
        std::fs::read_to_string(pi_extension(&fixture)).unwrap(),
        "export default function () {}\n"
    );
    apply(&fixture.target, &Scope::agents([], ["pi"]));
    assert!(pi_extension(&fixture).exists());
}

/// Switching Pi off takes out the folder trust Hide recorded for the
/// worktrees it started Pi in, as removing Hide does, and leaves the
/// operator's own entries in Pi's `trust.json`.
#[test]
fn switching_pi_off_forgets_hides_folder_trust_and_keeps_the_operators() {
    use hide_agent_hooks::folder_trust::{self, Agent, Tools};
    let fixture = Fixture::new();
    install(&fixture, "pi", ".pi/agent");
    apply(&fixture.target, &Scope::agents(["pi"], []));
    let trust = fixture.home().join(".pi/agent/trust.json");
    let operators = fixture.home().join("theirs");
    std::fs::create_dir_all(&operators).unwrap();
    let operators = hide_platform::fs::identity::canonical(&operators).unwrap();
    std::fs::write(
        &trust,
        serde_json::json!({ operators.to_str().unwrap(): false }).to_string(),
    )
    .unwrap();
    let worktree = fixture.home().join("work/app-wt");
    std::fs::create_dir_all(&worktree).unwrap();
    let worktree = hide_platform::fs::identity::canonical(&worktree).unwrap();
    folder_trust::trust(Agent::Pi, fixture.home(), &worktree, Tools::none()).unwrap();
    let read =
        || -> Value { serde_json::from_str(&std::fs::read_to_string(&trust).unwrap()).unwrap() };
    assert_eq!(read()[worktree.to_str().unwrap()], true);

    apply(&fixture.target, &Scope::agents([], ["pi"]));

    assert_eq!(
        read(),
        serde_json::json!({ operators.to_str().unwrap(): false })
    );
}

/// A stub's text moves only with its version: a stub whose text changes at
/// the same version reads, on every machine that has the released stub, as
/// one the operator edited (`Skill::observe_in`), so it is never replaced.
/// A change to a stub's text, the session-start table included, raises its
/// version and pins the new text here.
#[test]
fn a_stub_text_changes_only_with_its_version() {
    use sha2::Digest;
    let pinned = [
        (
            "hide",
            17,
            "a474aafb6b384436dae3022ccca50dea293841105f455e305df1cb096b9b6d8f",
        ),
        (
            "hide-mission",
            4,
            "699b9ac09302dab4892e41a10121787dba8cecc9ef31d2a0728e23a2b6383c4b",
        ),
        (
            "hide-issue",
            2,
            "68575be901c70dfaa2aec050bb7e483c29d0b02e92412c2cdce2fb3433a141ad",
        ),
    ];
    for skill in SKILLS {
        let digest: String = sha2::Sha256::digest(skill.text().as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let (_, version, text) = pinned
            .iter()
            .find(|(name, ..)| *name == skill.name)
            .unwrap_or_else(|| panic!("{} is not pinned", skill.name));
        assert_eq!(
            (skill.version, digest.as_str()),
            (*version, *text),
            "the {} stub's text changed: raise its version and pin the new text's digest",
            skill.name
        );
    }
}
