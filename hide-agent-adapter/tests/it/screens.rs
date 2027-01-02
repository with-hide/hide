//! Every built-in agent's screen rules against screens captured from the
//! real agent (`tests/fixtures/screens/<agent id>/<state>-<what>.ansi`; the
//! idle ones are the composer captures of `composer.rs`): the state in a
//! capture's name is what the operator saw. A change to an agent's
//! `[screen]` raises its version and passes these
//! (`scripts/check-agent-screen-rules.py`, docs/TESTING.md).

use std::path::Path;

use hide_agent_adapter::definition::{builtin, builtins};
use hide_screen_rules::{Input, State};

/// The text a capture shows, without its colours and line ends.
fn screen_text(capture: &str) -> String {
    let mut text = String::with_capacity(capture.len());
    let mut chars = capture.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if ch != '\r' {
            text.push(ch);
        }
    }
    text
}

#[test]
fn every_captured_screen_reads_as_the_state_the_operator_saw() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/screens");
    let mut checked = 0;
    for agent in std::fs::read_dir(&root).unwrap() {
        let agent = agent.unwrap();
        let id = agent.file_name().into_string().unwrap();
        let definition = builtin(&id).unwrap_or_else(|| panic!("{id}: not a built-in agent"));
        let rules = &definition
            .screen
            .as_ref()
            .unwrap_or_else(|| panic!("{id}: no screen rules"))
            .rules;
        for capture in std::fs::read_dir(agent.path()).unwrap() {
            let path = capture.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let expected = match name.split('-').next() {
                Some("idle") => State::Idle,
                Some("working") => State::Working,
                Some("blocked") => State::Blocked,
                _ => panic!("{id}/{name}: a capture is named <idle|working|blocked>-<what>"),
            };
            let text = screen_text(&std::fs::read_to_string(&path).unwrap());
            // No rule matching reads as idle, as Herdr reads it.
            let state = rules
                .evaluate(Input::screen(&text))
                .map_or(State::Idle, |detection| detection.state);
            assert_eq!(state, expected, "{id}/{name}");
            // A capture of a stop only a person ends is read by the rule that
            // says which it is, which is what Hide's folder trust contract, a
            // start's answer and a stopped row read (docs/agent-hooks.md,
            // docs/delivery/registration.md, docs/status-model.md).
            let says = [
                ("blocked-trust-folder", hide_screen_rules::Asks::FolderTrust),
                ("blocked-sign-in", hide_screen_rules::Asks::SignIn),
                (
                    "blocked-account-mismatch",
                    hide_screen_rules::Asks::AnotherAccount,
                ),
                ("blocked-refused-send", hide_screen_rules::Asks::RefusedSend),
                ("blocked-usage-limit", hide_screen_rules::Asks::UsageLimit),
            ]
            .into_iter()
            .find_map(|(prefix, asks)| name.starts_with(prefix).then_some(asks));
            if let Some(says) = says {
                let rule = rules
                    .evaluate(Input::screen(&text))
                    .map(|detection| detection.rule.to_owned());
                let asks = rules
                    .rules()
                    .iter()
                    .find(|each| Some(&each.id) == rule.as_ref())
                    .and_then(|each| each.asks);
                assert_eq!(asks, Some(says), "{id}/{name}: read by {rule:?}");
            }
            checked += 1;
        }
    }
    assert!(checked >= 12, "the captured screens were found");
}

/// Grok's dialog says each limit of a plan in the words its program has, and
/// one quoted in a conversation has the composer under it.
#[test]
fn groks_dialog_of_a_used_up_plan_is_read_by_any_of_its_titles_and_a_quoted_one_is_not() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/screens/grok/blocked-usage-limit.txt");
    let shown = std::fs::read_to_string(path).unwrap();
    let title = "You hit your free usage limit.";
    assert!(shown.contains(title));
    let rules = &builtin("grok").unwrap().screen.as_ref().unwrap().rules;
    let read = |text: &str| {
        let read = rules.evaluate(Input::screen(text));
        read.is_some_and(|read| read.rule == "usage_limit_dialog")
    };
    for said in [
        title,
        "You hit your weekly limit.",
        "You\u{2019}ve hit the credit limit for your plan.",
        "You've hit your spending cap.",
        "You hit your 5-hour limit.",
    ] {
        assert!(read(&shown.replace(title, said)), "{said}");
    }
    assert!(!read(&format!(
        "{shown}  \u{256d}\u{2500}\u{2500}\u{256e}\n  \u{2502} \u{276f} \u{2502}\n  Shift+Tab:mode\n"
    )));
}

/// The questions Hermes 1.1.1 asks before its chat that no run could open: an
/// expensive model's, no provider's in the words of its settings, and a
/// sandbox's old image, by the words of its source
/// (`hermes_cli/main.py`, `locales/en.yaml`, `sandbox_image_switch.py`). A
/// conversation that quotes one has Hermes's status line under it.
#[test]
fn hermess_questions_before_its_chat_wait_for_the_person_and_a_quoted_one_does_not() {
    let rules = &builtin("hermes").unwrap().screen.as_ref().unwrap().rules;
    for asked in [
        "Use this model for this invocation? [y/N] ",
        "  Set up a provider now? [Y/n]: ",
        "  Switch now? [y = switch / n = keep the current image / Enter = ask later]: ",
    ] {
        let read = |text: &str| {
            rules
                .evaluate(Input::screen(text))
                .map(|read| (read.state, read.rule.to_owned()))
        };
        assert_eq!(
            read(&format!("$ hermes chat\n\n{asked}\n\n")),
            Some((State::Blocked, "question_before_the_chat".to_owned())),
            "{asked}"
        );
        let rule = "─".repeat(40);
        let quoted = format!("it asked:\n{asked}\n{rule}\n❯ \n{rule}\n ☤ model · 1s\n");
        assert_eq!(read(&quoted), None, "{asked}");
    }
}

/// The whole file the user docs give for a program built on Pi (FAQ, Can I
/// use omo?) is one Hide starts, and its rules read that program's own screens
/// as a person sees them: its question and its folder trust question stop on
/// the operator (`tests/fixtures/copy-screens/`, omo 5.1.194 on a fake model,
/// 2026-12-26).
#[test]
fn the_definition_file_the_user_docs_give_is_started_and_reads_its_programs_screens() {
    use hide_agent_adapter::definition::{Catalog, CopyStart, UserFile};
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let faq =
        std::fs::read_to_string(crate_dir.join("../site/src/content/docs/docs/reference/faq.md"))
            .unwrap()
            .replace("\r\n", "\n");
    let file = faq
        .split("```toml\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("the FAQ gives the file");
    let read = Catalog::read(vec![UserFile::Text {
        name: "copy.toml".to_owned(),
        text: file.to_owned(),
    }]);
    assert!(read.rejected.is_empty(), "{:?}", read.rejected);
    let copy = read.definitions.last().unwrap();
    assert_eq!(copy.copy_start(), Some(CopyStart::Starts));
    let rules = &copy.screen.as_ref().unwrap().rules;
    for (name, state, asks) in [
        ("blocked-question", State::Blocked, None),
        ("blocked-question-narrow", State::Blocked, None),
        (
            "blocked-trust-folder",
            State::Blocked,
            Some(hide_screen_rules::Asks::FolderTrust),
        ),
        ("working-turn", State::Working, None),
        ("idle-done", State::Idle, None),
        // omo's last line still says it waits once the question is answered.
        ("idle-answered", State::Idle, None),
    ] {
        let text = std::fs::read_to_string(
            crate_dir.join(format!("tests/fixtures/copy-screens/{name}.txt")),
        )
        .unwrap();
        let read = rules.evaluate(Input::screen(&text));
        let rule = read.as_ref().map(|read| read.rule.to_owned());
        assert_eq!(read.map_or(State::Idle, |read| read.state), state, "{name}");
        let said = rules
            .rules()
            .iter()
            .find(|each| Some(&each.id) == rule.as_ref())
            .and_then(|each| each.asks);
        assert_eq!(said, asks, "{name}");
    }
}

/// The file the user docs give for Gajae-Code (FAQ, Can I use Gajae-Code?) is
/// one Hide starts as a copy of Pi, and its rules read that program's own
/// screens: its first start, a session another process holds, and its
/// questions stop on the operator, and a question still on show above an
/// empty prompt does not (`tests/fixtures/copy-screens/gjc-0.24.1/`, gjc
/// 0.24.1 on a fake model, 2026-12-29; a file's name begins with the state
/// it shows).
#[test]
fn the_definition_file_the_user_docs_give_for_gajae_code_reads_its_screens() {
    use hide_agent_adapter::definition::{Catalog, CopyStart, UserFile};
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let faq =
        std::fs::read_to_string(crate_dir.join("../site/src/content/docs/docs/reference/faq.md"))
            .unwrap()
            .replace("\r\n", "\n");
    let file = faq
        .split("```toml\n")
        .filter_map(|rest| rest.split("```").next())
        .find(|file| file.contains("id = \"gjc\""))
        .expect("the FAQ gives the file");
    let read = Catalog::read(vec![UserFile::Text {
        name: "gjc.toml".to_owned(),
        text: file.to_owned(),
    }]);
    assert!(read.rejected.is_empty(), "{:?}", read.rejected);
    let copy = read.definitions.last().unwrap();
    assert_eq!(copy.copy_start(), Some(CopyStart::Starts));
    assert_eq!(copy.based_on.as_deref(), Some("pi"));
    let rules = &copy.screen.as_ref().unwrap().rules;
    let folder = crate_dir.join("tests/fixtures/copy-screens/gjc-0.24.1");
    let mut read = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let want = match name.split('-').next() {
            Some("blocked") => State::Blocked,
            Some("idle") => State::Idle,
            other => panic!("{name}: {other:?}"),
        };
        let text = std::fs::read_to_string(&path).unwrap();
        let state = rules
            .evaluate(Input::screen(&text))
            .map_or(State::Idle, |read| read.state);
        assert_eq!(state, want, "{name}");
        read += 1;
    }
    assert_eq!(read, 12);
}

/// An agent whose start waits for a ready screen (`[start] ready`) shows it
/// in every idle capture but the ones taken before it takes a line, named
/// `idle-loading-<what>`: a Claude Code fork's pane before it drew its
/// prompt box, which kept a prompt typed then without its Enter (#3171).
#[test]
fn a_start_waits_for_the_ready_screen_only_until_the_agent_takes_a_line() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/screens");
    let mut agents = 0;
    for definition in builtins() {
        let Some(ready) = definition.start_ready.as_deref() else {
            continue;
        };
        let id = &definition.id;
        let rules = &definition.screen.as_ref().unwrap().rules;
        let (mut loading, mut taking) = (0, 0);
        for capture in std::fs::read_dir(root.join(id)).unwrap() {
            let path = capture.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.starts_with("idle-") {
                continue;
            }
            let text = screen_text(&std::fs::read_to_string(&path).unwrap());
            let shown = rules
                .evaluate(Input::screen(&text))
                .is_some_and(|detection| detection.rule == ready);
            let before = name.starts_with("idle-loading-");
            assert_eq!(shown, !before, "{id}/{name}");
            if before {
                loading += 1;
            } else {
                taking += 1;
            }
        }
        assert!(
            loading > 0 && taking > 0,
            "{id}: captures before and after it takes a line"
        );
        agents += 1;
    }
    assert!(agents >= 1, "Claude Code waits for its prompt box");
}

/// The known cost of reading Codex's numbered menus by their shape
/// (`numbered_choice`): a draft whose first line begins `1. ` is drawn the
/// way a menu's selected row is, so it reads as a question until it is sent,
/// and Hide holds letters and automatic input for that pane meanwhile (it
/// holds them for a draft anyway). The same list once sent reads idle
/// (`screens/codex/idle-numbered-message-sent.txt`).
#[test]
fn a_codex_draft_that_begins_with_a_number_reads_as_a_question_until_it_is_sent() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/screen-limits/codex/numbered-draft.txt");
    let text = screen_text(&std::fs::read_to_string(path).unwrap());
    let rules = &builtin("codex").unwrap().screen.as_ref().unwrap().rules;
    let detection = rules.evaluate(Input::screen(&text)).unwrap();
    assert_eq!(
        (detection.state, detection.rule),
        (State::Blocked, "numbered_choice")
    );
}

/// with-hide/hide#3771: after a first turn Codex 0.163.0 turns a spinner in
/// its terminal title while it asks its model for the thread's title, a few
/// seconds with a real model, and its offer of a cheaper model, opened at
/// the turn's end, sits under that spinner. The menu is what takes the keys,
/// so it reads as the question it is; the same title over an empty composer
/// still reads as work. The title is the one Codex 0.163.0 drew over the
/// offer (`screens/codex/blocked-rate-limit-picker.txt`) in a terminal of 80
/// columns while its title request was held.
#[test]
fn a_codex_menu_reads_as_a_question_while_its_title_spins() {
    const TITLE_WHILE_NAMING_THE_THREAD: &str = "⠼ | work";
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/screens/codex");
    let rules = &builtin("codex").unwrap().screen.as_ref().unwrap().rules;
    let read = |capture: &str| {
        let text = screen_text(&std::fs::read_to_string(root.join(capture)).unwrap());
        rules
            .evaluate(Input {
                screen: &text,
                osc_title: TITLE_WHILE_NAMING_THE_THREAD,
                osc_progress: "",
            })
            .map(|detection| (detection.state, detection.rule.to_owned()))
    };
    assert_eq!(
        read("blocked-rate-limit-picker.txt"),
        Some((State::Blocked, "numbered_choice".to_owned()))
    );
    assert_eq!(
        read("idle-empty-composer.ansi"),
        Some((State::Working, "osc_title_working".to_owned()))
    );
}

/// The words of a stop a person has to end, quoted in an answer above the
/// agent's own prompt, name no stop.
#[test]
fn a_quoted_trust_question_or_refused_send_is_none() {
    let read = |id: &str, text: &str| {
        let rules = &builtin(id).unwrap().screen.as_ref().unwrap().rules;
        rules
            .evaluate(Input::screen(text))
            .map_or(State::Idle, |read| read.state)
    };
    let screens = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/screens");
    let shown = |name: &str| std::fs::read_to_string(screens.join(name)).unwrap();

    let asked = shown("grok/blocked-trust-folder.txt");
    let quoted =
        format!("{asked}\n  ╭──╮\n  │ ❯ │\n  ╰──╯\n  Shift+Tab:mode  │  Ctrl+x:shortcuts\n");
    assert_eq!(read("grok", &quoted), State::Idle);

    let refused = shown("claude-code/blocked-refused-send-model-2.1.358.txt");
    let words = "Once fixed, send a message";
    assert!(refused.contains(words));
    let box_free = refused.replace(words, "");
    assert_eq!(
        read("claude-code", &format!("❯ {words}\n{box_free}")),
        State::Idle
    );
}
