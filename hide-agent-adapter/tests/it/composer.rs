//! Each agent's composer declaration against screens captured from the real
//! agent under Herdr 0.9.5 at 60 columns on 2026-10-21: type `hello
//! 안녕하세요`, Backspace it all, paste 12 lines, Backspace twice, clear
//! (`docs/delivery.md`, Reading the composer). The expected verdict is what
//! the operator saw in the composer at each step.

use std::path::Path;

use hide_agent_adapter::composer::{Input, Miss, PANE_FLOOR_COLUMNS, Verdict};
use hide_agent_adapter::{ADAPTERS, AgentId};

fn screen(name: &str) -> String {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/composer/{name}.ansi"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn every_supported_agent_reads_typed_pasted_and_erased_composers() {
    use Verdict::{Empty, Holds};
    let cases = [
        (
            AgentId::ClaudeCode,
            "claude",
            [Empty, Holds, Empty, Holds, Empty, Empty],
        ),
        // Two Backspaces leave eleven and a half pasted lines in Codex.
        (
            AgentId::Codex,
            "codex",
            [Empty, Holds, Empty, Holds, Holds, Empty],
        ),
        (
            AgentId::Grok,
            "grok",
            [Empty, Holds, Empty, Holds, Empty, Empty],
        ),
        (
            AgentId::Pi,
            "pi",
            [Empty, Holds, Empty, Holds, Empty, Empty],
        ),
        (
            AgentId::Omp,
            "omp",
            [Empty, Holds, Empty, Holds, Empty, Empty],
        ),
        (
            AgentId::Antigravity,
            "agy",
            [Empty, Holds, Empty, Holds, Empty, Empty],
        ),
        // The paste is a line of text that names a file: two Backspaces take
        // two characters of it. On 1.1.1, 2026-12-27, in an isolated Hide.
        (
            AgentId::Hermes,
            "hermes-1.1.1",
            [Empty, Holds, Empty, Holds, Holds, Empty],
        ),
        (
            AgentId::OpenCode,
            "opencode-2.6.7",
            [Empty, Holds, Empty, Holds, Empty, Empty],
        ),
    ];
    assert_eq!(
        cases.len(),
        ADAPTERS.len(),
        "every supported agent has captures"
    );
    let steps = [
        "0-empty",
        "1-typed",
        "2-erased",
        "3-pasted",
        "4-pasted-bs2",
        "5-cleared",
    ];
    for (agent, prefix, expected) in cases {
        let composer = agent
            .adapter()
            .composer
            .supported()
            .unwrap_or_else(|| panic!("{prefix}: no composer declaration"));
        for (step, want) in steps.iter().zip(expected) {
            assert_eq!(
                composer.judge(&screen(&format!("{prefix}-{step}"))),
                want,
                "{prefix}-{step}"
            );
        }
    }
}

/// A program built on Pi runs in a Pi profile's place and is read by Pi's
/// declaration, whatever glyph it draws before its prompt: omo 5.1.193, the
/// same steps captured on 2026-12-26 at 60 and 18 columns. Read as text, its
/// `❯` made every empty composer a person's draft, which refused a forced
/// letter and `hide pane send`.
#[test]
fn a_program_built_on_pi_with_a_prompt_glyph_reads_as_pi_does() {
    use Verdict::{Empty, Holds};
    let composer = AgentId::Pi.adapter().composer.supported().unwrap();
    let shot = |step: &str| screen(&format!("omo-5.1.193-{step}"));
    for (step, want) in [
        ("0-empty", Empty),
        ("1-typed", Holds),
        ("2-erased", Empty),
        ("3-pasted", Holds),
        ("4-pasted-bs2", Empty),
        ("5-cleared", Empty),
        ("18-columns-0-empty", Empty),
        ("18-columns-1-typed", Holds),
    ] {
        assert_eq!(composer.judge(&shot(step)), want, "{step}");
    }
    assert_eq!(
        composer.input(&shot("1-typed")),
        Input::Typed("hello 안녕하세요".to_owned())
    );
    for typed in ["1-typed", "18-columns-1-typed"] {
        assert!(composer.holds(&shot(typed), "hello 안녕하세요"), "{typed}");
    }
    let twelve = "line\n".repeat(12);
    assert!(composer.holds(&shot("3-pasted"), &twelve));
    let rule = "─".repeat(60);
    assert_eq!(
        composer.judge(&format!("answer\n{rule}\n{rule}\n~/work")),
        Empty
    );
}

/// A program of Pi's family that draws a box for its prompt is read by that
/// box where Pi's two rules are not on the screen: Gajae-Code 0.24.1, the
/// same steps captured on 2026-12-29 at 60 and 18 columns in a private
/// terminal. Its mark for a paste is text, and two Backspaces take two of its
/// characters. At 18 columns it cuts its hint with `…`, which is not read as
/// the hint, so the empty prompt there reads as held.
#[test]
fn a_program_of_pis_family_that_boxes_its_prompt_is_read_by_its_box() {
    use Verdict::{Empty, Holds};
    let composer = AgentId::Pi.adapter().composer.supported().unwrap();
    let shot = |step: &str| screen(&format!("gjc-{step}"));
    for (step, want) in [
        ("0-empty", Empty),
        ("1-typed", Holds),
        ("2-erased", Empty),
        ("3-pasted", Holds),
        ("4-pasted-bs2", Holds),
        ("5-cleared", Empty),
        ("18-columns-0-empty", Holds),
        ("18-columns-1-typed", Holds),
        ("18-columns-2-erased", Holds),
        ("18-columns-3-pasted", Holds),
        ("18-columns-4-pasted-bs2", Holds),
        ("18-columns-5-cleared", Holds),
    ] {
        assert_eq!(composer.judge(&shot(step)), want, "{step}");
    }
    assert_eq!(
        composer.input(&shot("1-typed")),
        Input::Typed("hello 안녕하세요".to_owned())
    );
    for typed in ["1-typed", "18-columns-1-typed"] {
        assert!(composer.holds(&shot(typed), "hello 안녕하세요"), "{typed}");
    }
    let twelve = ["line"; 12].join("\n");
    assert!(composer.holds(&shot("3-pasted"), &twelve));
    assert!(!composer.holds(&shot("3-pasted"), &format!("{twelve}\nline")));
    // The mark counts the parts a new line divides the paste into, so eleven
    // lines and the new line that ends them are its twelve too.
    let eleven = format!("{}\n", ["line"; 11].join("\n"));
    assert!(composer.holds(&shot("3-pasted"), &eleven));
}

/// A draft that begins with the box's own hint is a person's: it is in the
/// terminal's own colour, where the whole hint is in one colour of the theme.
#[test]
fn a_draft_that_reads_like_the_boxs_hint_is_no_empty_prompt() {
    let composer = AgentId::Pi.adapter().composer.supported().unwrap();
    let hint = "Type your message... ⌥Q: Queue (busy) · ⇧⇥: Thinking…";
    let screen = screen("gjc-0-empty");
    let faint = "\u{1b}[38;2;111;71;67m";
    let drawn = format!("{faint}{hint}");
    assert!(screen.contains(&drawn));
    for typed in [
        hint.to_owned(),
        hint.replace("message...", "message... and fix it"),
        // A part of it in a colour of its own, as a mention is drawn.
        format!("Type your message... {faint}and\u{1b}[39m more"),
    ] {
        let width = |text: &str| text.chars().count();
        let pad = " ".repeat(width(hint).saturating_sub(width(&typed)));
        let screen = screen.replace(&drawn, &format!("{typed}{pad}{faint}"));
        assert_eq!(composer.judge(&screen), Verdict::Holds, "{typed}");
        let plain = typed.replace(faint, "").replace("\u{1b}[39m", "");
        assert_eq!(composer.shown(&screen), Ok(Some(plain)), "{typed}");
    }
}

/// The box reads empty only with its own hint in it and nothing under it.
/// Blanks a person typed leave no hint, a list or a question under the box
/// takes the keys, and a box quoted above a dialog is no prompt at all; and
/// where Pi's two rules stand on the screen with nothing between them, a box
/// that holds a draft still holds it. A letter typed into any of these would
/// go into a person's text or answer a dialog.
#[test]
fn a_box_without_its_hint_or_above_a_list_and_a_draft_under_empty_rules_are_never_empty() {
    let composer = AgentId::Pi.adapter().composer.supported().unwrap();
    let rest = screen("gjc-0-empty");
    assert_eq!(composer.judge(&rest), Verdict::Empty);

    let hint = "Type your message... ⌥Q: Queue (busy) · ⇧⇥: Thinking…";
    let blanks = rest.replace(hint, &" ".repeat(hint.chars().count()));
    assert_ne!(blanks, rest);
    assert_ne!(composer.judge(&blanks), Verdict::Empty, "blanks typed");

    let under = format!("{}\n  one\n  two\n", rest.trim_end());
    assert_ne!(composer.judge(&under), Verdict::Empty, "a list under it");

    let quoted = "╭──────╮\n│ >    │\n╰──────╯\n Enter to confirm · Esc to cancel\n";
    assert_ne!(composer.judge(quoted), Verdict::Empty, "a quoted box");

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/composer/scenes/gjc-0.24.1.json");
    let scenes: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let rule = "─".repeat(80);
    let ruled = format!("{rule}\n{rule}\n{}", scenes["rest_draft"]);
    assert_eq!(
        composer.judge(&ruled),
        Verdict::Holds,
        "rules above a draft"
    );
    assert_eq!(composer.shown(&ruled), Ok(Some("half a draft".to_owned())));
    // The same rules above the empty box leave it empty.
    let ruled = format!("{rule}\n{rule}\n{}", scenes["rest"]);
    assert_eq!(composer.judge(&ruled), Verdict::Empty);
    // A box the transcript quotes above Pi's own empty prompt holds no letter.
    let quoted = format!("╭──────────╮\n│ > quoted │\n╰──────────╯\n{rule}\n\n{rule}\n");
    assert_eq!(
        composer.judge(&quoted),
        Verdict::Empty,
        "a box above the rules"
    );
}

/// Every screen a letter's bell met in Gajae-Code 0.24.1, added by its file
/// alone and opened in an isolated Hide on the fake model at 80 columns on
/// 2027-01-02 (the last 26 rows, trailing blanks and the machine's paths
/// taken out). Which of them read empty is listed whole. A draft and the
/// lists a `/` and an `@` open are text in the box; its model list, its
/// question and its first start draw Pi's two rules around what they show and
/// no box, so they read as Pi's composer holding that text, and a letter
/// waits on each.
#[test]
fn only_the_boxs_own_empty_prompt_reads_empty_among_the_screens_a_bell_can_meet() {
    let composer = AgentId::Pi.adapter().composer.supported().unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/composer/scenes/gjc-0.24.1.json");
    let scenes: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(scenes.len(), 11);
    let empty: Vec<&str> = scenes
        .iter()
        .filter(|(_, screen)| composer.judge(screen) == Verdict::Empty)
        .map(|(scene, _)| scene.as_str())
        .collect();
    // At rest, after a draft was erased, while a turn runs, after one was
    // stopped, and after a question was answered.
    assert_eq!(
        empty,
        [
            "erased",
            "interrupted",
            "question_answered",
            "rest",
            "working"
        ]
    );
    for (scene, text) in [
        ("rest_draft", "half a draft"),
        ("popup_commands", "/"),
        ("popup_files", "@"),
    ] {
        assert_eq!(composer.judge(&scenes[scene]), Verdict::Holds, "{scene}");
        assert_eq!(
            composer.shown(&scenes[scene]),
            Ok(Some(text.to_owned())),
            "{scene}"
        );
    }
    for scene in ["model_picker", "question", "first_run"] {
        assert_eq!(composer.judge(&scenes[scene]), Verdict::Holds, "{scene}");
    }
}

/// The boxed form is read where Pi's rules are not on the screen, or where
/// they read empty beside a box that holds something, so it changes what no
/// screen of Pi, of omp or of a program that draws Pi's rules says: every one
/// captured from them, dialogs, pickers and first starts included, reads the
/// same with that form and without it.
#[test]
fn the_boxed_form_changes_the_read_of_no_screen_of_pi_omp_or_a_program_that_draws_pis_rules() {
    let with = AgentId::Pi.adapter().composer.supported().unwrap();
    assert!(with.other.is_some());
    let without = hide_agent_adapter::composer::Composer {
        other: None,
        ..with
    };
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/composer");
    let theirs = |name: &str| {
        ["pi-", "omp-", "omo-"]
            .iter()
            .any(|own| name.starts_with(own))
    };
    let mut screens = Vec::new();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if theirs(&name) && name.ends_with(".ansi") {
            screens.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
    for entry in std::fs::read_dir(folder.join("scenes")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if theirs(&name) {
            let scenes: std::collections::BTreeMap<String, String> =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            screens.extend(
                scenes
                    .into_iter()
                    .map(|(scene, screen)| (format!("{name} {scene}"), screen)),
            );
        }
    }
    assert!(screens.len() > 80, "{}", screens.len());
    for (name, screen) in &screens {
        assert_eq!(with.explain(screen), without.explain(screen), "{name}");
        assert_eq!(with.input(screen), without.input(screen), "{name}");
        assert_eq!(with.shown(screen), without.shown(screen), "{name}");
    }
}

/// Every declared composer at the pane floor's width, captured on 2026-11-27
/// from the installed agents (Claude Code 2.1.332, Codex 0.172.0, Grok
/// 1.0.92, Pi 1.0.4, omp 18.7.0 and Antigravity 1.5.18, and Hermes 1.1.1 on
/// 2026-12-27) in a private 40-row terminal with a Hide pane's `TERM` and `COLORTERM`:
/// the composer at rest, then `hello 안녕하세요` typed into it. The account
/// and folder names are replaced.
#[test]
fn every_declared_composer_reads_empty_and_typed_at_the_pane_floor() {
    let cases = [
        (AgentId::ClaudeCode, "claude"),
        (AgentId::Codex, "codex"),
        (AgentId::Grok, "grok"),
        (AgentId::Pi, "pi"),
        (AgentId::Omp, "omp"),
        (AgentId::Antigravity, "agy"),
        (AgentId::Hermes, "hermes-1.1.1"),
        (AgentId::OpenCode, "opencode-2.6.7"),
    ];
    assert_eq!(
        cases.len(),
        ADAPTERS.len(),
        "every supported agent has captures"
    );
    for (agent, prefix) in cases {
        let composer = agent.adapter().composer.supported().unwrap();
        let name = |step: &str| format!("{prefix}-{PANE_FLOOR_COLUMNS}-columns-{step}");
        assert_eq!(
            composer.judge(&screen(&name("0-empty"))),
            Verdict::Empty,
            "{}",
            name("0-empty")
        );
        assert_eq!(
            composer.judge(&screen(&name("1-typed"))),
            Verdict::Holds,
            "{}",
            name("1-typed")
        );
    }
}

/// Under 27 columns Codex 0.172.0 cuts its dim placeholder at the pane's
/// edge, at a word at 18 columns (`Ask Codex to do`) and inside one at 24
/// and 26 (`… anyth`, `… anythin`): each reads empty. The same words typed
/// are drawn in the default pen and hold text, and so does typed text
/// followed by a dim rest of the placeholder.
#[test]
fn codex_reads_its_cut_placeholder_as_empty_and_typed_words_as_text() {
    let codex = AgentId::Codex.adapter().composer.supported().unwrap();
    for name in [
        "codex-18-columns-0-empty",
        "codex-24-columns-0-empty",
        "codex-26-columns-0-empty",
    ] {
        assert_eq!(codex.explain(&screen(name)), Ok(()), "{name}");
    }
    assert_eq!(
        codex.explain(&screen("codex-18-columns-2-typed-placeholder")),
        Err(Miss::PlaceholderStyle)
    );
    let typed_then_dim = "\x1b[1m›\x1b[0m Ask\x1b[2m Codex to do\x1b[0m\n";
    assert_eq!(codex.explain(typed_then_dim), Err(Miss::PlaceholderStyle));
    let other_then_dim = "\x1b[1m›\x1b[0m hello\x1b[2m Ask Codex\x1b[0m\n";
    assert_eq!(codex.explain(other_then_dim), Err(Miss::NotPlaceholder));
}

/// Grok 1.0.52 under Herdr 0.9.5 at 119 columns on 2026-10-22, after a turn
/// ended: its predicted next prompt stands in the empty composer as italic
/// ghost text (`suggest`), and a console Grok takes for Windows' legacy one
/// (`GROK_FORCE_LEGACY_CONSOLE=1`, as a pane on Windows is) draws `>`
/// for `❯` (`legacy`). Each step as above, then typing the start of the
/// suggestion, which leaves the rest of it as ghost text after the typed
/// letters.
#[test]
fn grok_reads_its_suggestion_as_empty_on_either_console() {
    use Verdict::{Empty, Holds};
    let grok = AgentId::Grok.adapter().composer.supported().unwrap();
    let steps = [
        ("0-suggested", Empty),
        ("1-typed", Holds),
        ("2-erased", Empty),
        ("3-pasted", Holds),
        ("4-pasted-bs2", Empty),
        ("5-cleared", Empty),
        ("6-typed-prefix", Holds),
    ];
    for console in ["suggest", "legacy"] {
        for (step, want) in steps {
            let name = format!("grok-{console}-{step}");
            assert_eq!(grok.judge(&screen(&name)), want, "{name}");
        }
    }
}

/// Claude Code 2.1.332 in a private 80-column, 40-row terminal with a Hide
/// pane's `TERM` and `COLORTERM` on 2026-11-29, after a turn ended
/// (with-hide/hide#3144): the next prompt it suggests, `CI 결과 알려줘`, put
/// through the path its own guesses take (`prompt.suggest`), stands dim in
/// the empty composer for Tab to take. Typing replaces it, erasing back to
/// nothing brings it back, what is left of a word partly erased and a paste
/// mark are drawn plain, and so is the suggestion once Tab took it.
#[test]
fn claude_reads_its_suggestion_as_empty_and_anything_typed_or_taken_as_text() {
    use Verdict::{Empty, Holds};
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    for (step, want) in [
        ("0-suggested", Empty),
        ("1-typed", Holds),
        ("2-erased", Empty),
        ("3-partly-erased", Holds),
        ("4-pasted", Holds),
        ("5-cleared", Empty),
        ("6-taken", Holds),
    ] {
        let name = format!("claude-2.1.332-suggest-{step}");
        assert_eq!(claude.judge(&screen(&name)), want, "{name}");
    }
    let pasted = screen("claude-2.1.332-suggest-4-pasted");
    assert!(claude.holds(&pasted, "line one\nline two\nline three\nline four\n"));
    let suggested = screen("claude-2.1.332-suggest-0-suggested");
    assert_eq!(
        claude.draft_or_empty(&suggested, "CI 결과 알려줘"),
        Ok(false)
    );
    let taken = screen("claude-2.1.332-suggest-6-taken");
    assert_eq!(claude.draft_or_empty(&taken, "CI 결과 알려줘"), Ok(true));
}

/// Claude Code 2.1.346, the version with-hide/hide#4054 reported, in a pane
/// of Hide 1.4.3's own engine at 81 columns on macOS on 2026-12-16, read with
/// `hide pane read --source visible --format ansi` after a turn ended: the
/// reporter's suggestion, `계약 오면 이어서 진행해`, put through
/// `prompt.suggest`. Every cell of it, the wide Hangul ones included, is dim
/// and no cell carries a drawn cursor, so it reads as the agent's own; the
/// light ANSI theme drew it the same. The report's own read named every
/// character of the line typed, which only a line with no dim cell at all
/// gives, as a suggestion Tab took is drawn (`claude-2.1.332-suggest-6-taken`).
#[test]
fn claude_2_1_346_draws_a_korean_suggestion_dim_in_every_cell() {
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    let suggested = screen("claude-2.1.346-suggest-korean");
    assert_eq!(claude.judge(&suggested), Verdict::Empty);
    assert_eq!(
        claude.input(&suggested),
        Input::Suggestion("계약 오면 이어서 진행해".to_owned())
    );
    assert_eq!(
        claude.draft_or_empty(&suggested, "계약 오면 이어서 진행해"),
        Ok(false)
    );
}

/// omp 19.2.1 in the agent journey's pane at 80 columns on Linux on
/// 2026-11-28 (hand run 46094104848), after its last turn ended: the next
/// prompt it predicts stands in the empty composer as ghost text in its
/// theme's `dim` colour, (107,114,128) in the default theme, with no SGR
/// attribute. A theme may paint typed text that colour (`colors.text`), so
/// the same cells can be a draft: both hold text, never empty.
#[test]
fn omp_reads_its_predicted_prompt_and_a_draft_in_the_same_colour_as_text() {
    let omp = AgentId::Omp.adapter().composer.supported().unwrap();
    let predicted = screen("omp-19.2.1-predicted");
    assert_eq!(omp.judge(&predicted), Verdict::Holds);
    let ghost = "\x1b[38;2;107;114;128mJOURNEY-FB3D0CB2";
    assert!(predicted.contains(ghost));
    let themed_draft = predicted.replace(ghost, "\x1b[38;2;107;114;128mhello there");
    assert_eq!(omp.judge(&themed_draft), Verdict::Holds);
}

/// Claude Code 2.1.314 under Herdr 0.9.5 at 60 columns on 2026-10-30. A
/// session named with `--name` or `/rename` draws its name in the composer's
/// top rule (`labelled`), and the same steps run beside a session without a
/// name (`plain`), then after a turn (`6-answered`). `/color green` draws the
/// rule green and the name black on it (`coloured`), and a name too long for
/// the pane loses the rule's run and ends in `…` (`cut-label`).
#[test]
fn claude_reads_its_composer_under_a_labelled_top_rule() {
    use Verdict::{Empty, Holds};
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    let steps = [
        ("0-empty", Empty),
        ("1-typed", Holds),
        ("2-erased", Empty),
        ("3-pasted", Holds),
        ("4-pasted-bs2", Empty),
        ("5-cleared", Empty),
        ("6-answered", Empty),
    ];
    for session in ["labelled", "plain"] {
        for (step, want) in steps {
            let name = format!("claude-2.1.314-{session}-{step}");
            assert_eq!(claude.judge(&screen(&name)), want, "{name}");
        }
    }
    for (name, want) in [
        ("coloured-0-answered", Empty),
        ("coloured-1-typed", Holds),
        ("cut-label-0-empty", Empty),
        ("cut-label-1-typed", Holds),
    ] {
        let name = format!("claude-2.1.314-{name}");
        assert_eq!(claude.judge(&screen(&name)), want, "{name}");
    }
}

/// Antigravity 1.5.11 in an isolated Hide at 80 columns on 2026-11-19
/// (with-hide/hide#2580): the mode hint shift+tab cycles stands in its
/// empty composer in palette grey, so its prompt reads empty with no mode,
/// in accept-edits, in plan and after an interrupted turn, while typed text
/// is drawn in the default colour; and every list or question agy opens
/// under its composer (`/`, `?`, `/resume`, `/model`, a permission or ask
/// question) takes the keys, so a screen showing one has no composer to
/// type into. The trust capture's folder path is replaced with
/// `~/projects/fixture`.
#[test]
fn antigravity_reads_its_mode_hint_as_empty_and_a_list_under_its_composer_as_none() {
    let agy = AgentId::Antigravity.adapter().composer.supported().unwrap();
    for (step, want) in [
        ("0-empty", Ok(())),
        ("accept-edits-hint", Ok(())),
        ("plan-hint", Ok(())),
        // At 50 and 40 columns agy cuts its hint with `...`, and at 40 drops
        // the model from its status line, which stays one row.
        ("50-columns-plan-hint", Ok(())),
        ("40-columns-plan-hint", Ok(())),
        ("interrupted", Ok(())),
        ("typed", Err(Miss::PlaceholderStyle)),
        ("slash-popup", Err(Miss::OpenUnder)),
        ("shortcuts", Err(Miss::OpenUnder)),
        ("session-picker", Err(Miss::OpenUnder)),
        ("model-picker", Err(Miss::OpenUnder)),
        // Its questions are drawn under the composer too, and the
        // folder-trust question at start draws no rules at all.
        ("permission", Err(Miss::OpenUnder)),
        ("question", Err(Miss::OpenUnder)),
        ("trust", Err(Miss::NoRule)),
    ] {
        let name = format!("agy-1.5.11-{step}");
        assert_eq!(agy.explain(&screen(&name)), want, "{name}");
    }
    assert!(agy.holds(&screen("agy-1.5.11-typed"), "hello"));
}

/// What an agent draws under its composer is read only where it is
/// declared. An empty composer reads empty only above exactly the declared
/// rows, each beginning with its words; blank rows never count, and any
/// other row, alone or beside them, is something open under it, such as a
/// notice or a plan approval a capture never showed. A composer holding
/// text may change those rows' words, so it only has no more of them.
#[test]
fn an_empty_composer_reads_empty_only_above_the_rows_its_agent_declares_under_it() {
    let agy = AgentId::Antigravity.adapter().composer.supported().unwrap();
    let grey = |text: &str| format!("\x1b[38;5;8m{text}\x1b[0m");
    let rule = grey(&"─".repeat(40));
    let prompt = format!("\x1b[38;5;12m> \x1b[0m{}", grey("Plan mode: research"));
    let screen = |under: &str| format!("{rule}\n{prompt}\n{rule}\n{under}");
    let status = "? for shortcuts            plan · Gemini 3.1 Pro · low";
    assert_eq!(agy.explain(&screen(status)), Ok(()));
    assert_eq!(agy.explain(&screen("? for shortcuts\n\n\n")), Ok(()));
    for under in [
        "",
        "                           plan · Gemini 3.1 Pro · low",
        "esc to cancel              plan · Gemini 3.1 Pro · low",
        "Update available: run agy update",
        "  Conversations\n? for shortcuts",
        "? for shortcuts\n  Approve this plan?",
    ] {
        assert_eq!(
            agy.explain(&screen(under)),
            Err(Miss::OpenUnder),
            "{under:?}"
        );
    }
    assert_eq!(Miss::OpenUnder.verdict(), Verdict::NotFound);
    // Typed text, which drops `? for shortcuts`, still reads as held.
    let typed = |under: &str| format!("{rule}\n> hello\n{rule}\n{under}");
    let model = "                           plan · Gemini 3.1 Pro · low";
    assert!(agy.holds(&typed(model), "hello"));
    assert!(!agy.holds(&typed(&format!("  Approve this plan?\n{model}")), "hello"));
    // A grey line is the hint; the same words in the default colour were typed.
    assert_eq!(
        agy.explain(&format!("{rule}\n> Plan mode: research\n{rule}\n")),
        Err(Miss::PlaceholderStyle)
    );
    // Claude Code declares nothing under its composer: its lines there are not read.
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    let rule = "─".repeat(40);
    assert_eq!(
        claude.judge(&format!("{rule}\n❯ \n{rule}\none\ntwo\nthree\n")),
        Verdict::Empty
    );
}

/// A label is text between a space and a closing run of `─` drawn in the
/// bottom rule's own pen; typed text that ends in `─` is the operator's.
#[test]
fn only_a_rule_in_the_bottom_rules_pen_carries_a_label() {
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    let grey = |text: &str| format!("\x1b[38;2;136;136;136m{text}\x1b[0m");
    let bottom = grey(&"─".repeat(40));
    let screen = |top: &str, composer: &str| format!("{top}\r\n{composer}\r\n{bottom}\r\n");
    let labelled = grey(&format!("{} name ─", "─".repeat(33)));
    assert_eq!(claude.judge(&screen(&labelled, "❯ ")), Verdict::Empty);
    assert_eq!(claude.judge(&screen(&labelled, "❯ hello")), Verdict::Holds);
    assert_eq!(
        claude.judge(&screen(&grey(" a long na… ─"), "❯ ")),
        Verdict::Empty
    );
    // The same line in another pen, as typed text above an empty first line
    // of a draft would be, is no rule: no composer is found below a rule.
    let typed = format!("{} name ─", "─".repeat(33));
    assert_eq!(claude.judge(&screen(&typed, "❯ ")), Verdict::NotFound);
    assert_eq!(
        claude.judge(&screen(&format!("\x1b[38;5;8m{typed}\x1b[0m"), "❯ ")),
        Verdict::NotFound
    );
    // A label needs its spaces and a closing `─`.
    for top in [
        format!("{}name─", "─".repeat(33)),
        format!("{} name", "─".repeat(33)),
        format!("{}   ─", "─".repeat(33)),
    ] {
        assert_eq!(
            claude.judge(&screen(&grey(&top), "❯ ")),
            Verdict::NotFound,
            "{top}"
        );
    }
}

#[test]
fn a_screen_without_the_declared_composer_is_not_found() {
    for row in ADAPTERS {
        let composer = row.composer.supported().unwrap();
        for screen in ["", "\r\n\r\n", "$ ls\r\nREADME.md\r\n$ "] {
            assert_eq!(
                composer.judge(screen),
                Verdict::NotFound,
                "{}: {screen:?}",
                row.id
            );
        }
    }
}

#[test]
fn only_the_declared_signature_reads_empty() {
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    let rule = "─".repeat(40);
    let composer = |line: &str| format!("{rule}\r\n{line}\r\n{rule}\r\n");
    assert_eq!(claude.judge(&composer("❯ ")), Verdict::Empty);
    assert_eq!(
        claude.judge(&composer("❯ \x1b[2mTry \"fix it\"\x1b[0m")),
        Verdict::Empty
    );
    // A faint colour is not the dim attribute, and a dim line ended by a
    // reset leaves the plain text after it.
    assert_eq!(
        claude.judge(&composer("❯ \x1b[38;2;80;80;80mhello\x1b[0m")),
        Verdict::Holds
    );
    assert_eq!(
        claude.judge(&composer("❯ \x1b[2mTry\x1b[0m hello")),
        Verdict::Holds
    );
    // A second line of a multi-line draft is content even when the first is empty.
    assert_eq!(
        claude.judge(&format!("{rule}\r\n❯ \r\n  more\r\n{rule}\r\n")),
        Verdict::Holds
    );
    // Another program's screen with two rules is not Claude's composer.
    assert_eq!(claude.judge(&composer("$ ")), Verdict::NotFound);

    let codex = AgentId::Codex.adapter().composer.supported().unwrap();
    assert_eq!(
        codex.judge("\x1b[1m› \x1b[0m\x1b[2mAsk Codex to do anything\x1b[0m\r\n\r\n"),
        Verdict::Empty
    );
    // Another dim text in the same place is not the known placeholder.
    assert_eq!(
        codex.judge("\x1b[1m› \x1b[0m\x1b[2mExplain this codebase\x1b[0m\r\n\r\n"),
        Verdict::Holds
    );
    assert_eq!(
        codex.judge("› Ask Codex to do anything\r\n\r\n"),
        Verdict::Holds
    );

    let grok = AgentId::Grok.adapter().composer.supported().unwrap();
    let boxed = |line: &str| format!("╭────╮\r\n│ {line} │\r\n╰────╯\r\n");
    // A faint colour is not italic, and italic switched off leaves plain text.
    assert_eq!(
        grok.judge(&boxed("❯ \x1b[38;2;88;88;88mhello\x1b[0m")),
        Verdict::Holds
    );
    assert_eq!(
        grok.judge(&boxed("> \x1b[3mrun the tests\x1b[23m hello")),
        Verdict::Holds
    );
    assert_eq!(
        grok.judge(&boxed("$ \x1b[3mhello\x1b[0m")),
        Verdict::NotFound
    );
}

/// A screen that does not read empty names the step that stopped it, so a
/// diagnostic can say why without the screen's text.
#[test]
fn a_screen_not_read_empty_names_the_step_that_stopped_it() {
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    let rule = "─".repeat(40);
    let composer = |line: &str| format!("{rule}\r\n{line}\r\n{rule}\r\n");
    for (screen, miss) in [
        (String::new(), Miss::NoRule),
        (format!("{rule}\r\n❯ \r\n"), Miss::NoTopRule),
        (format!("─── name\r\n❯ \r\n{rule}\r\n"), Miss::NoTopRule),
        (composer("$ "), Miss::NoMarker),
        (composer("❯ hello"), Miss::PlaceholderStyle),
    ] {
        assert_eq!(claude.explain(&screen), Err(miss), "{screen:?}");
        assert_eq!(claude.judge(&screen), miss.verdict());
    }
    assert_eq!(
        claude.explain(&screen("claude-2.1.314-labelled-0-empty")),
        Ok(())
    );

    let codex = AgentId::Codex.adapter().composer.supported().unwrap();
    assert_eq!(
        codex.explain("\x1b[1m› \x1b[0m\x1b[2mExplain this codebase\x1b[0m\r\n\r\n"),
        Err(Miss::NotPlaceholder)
    );
    assert_eq!(
        codex.explain("› Ask Codex to do anything\r\n\r\n"),
        Err(Miss::PlaceholderStyle)
    );
    let grok = AgentId::Grok.adapter().composer.supported().unwrap();
    assert_eq!(grok.explain("$ ls\r\n"), Err(Miss::NoRegion));

    for miss in [
        Miss::NoRule,
        Miss::NoMarker,
        Miss::OpenUnder,
        Miss::NotPlaceholder,
    ] {
        assert_eq!(Miss::from_code(miss.code()), Some(miss));
    }
    assert_eq!(Miss::from_code("hello"), None);
}

/// A composer still showing what was typed into it, and only that, is told
/// from one showing anything else (`docs/delivery.md`, Input an agent did not
/// take): typed input that was never submitted gets its Enter.
#[test]
fn a_composer_holds_typed_text_only_when_it_shows_that_text_and_nothing_else() {
    for (agent, name) in [
        (AgentId::ClaudeCode, "claude"),
        (AgentId::Codex, "codex"),
        (AgentId::Grok, "grok"),
        (AgentId::Pi, "pi"),
        (AgentId::Omp, "omp"),
        (AgentId::Antigravity, "agy"),
        (AgentId::Hermes, "hermes-1.1.1"),
        (AgentId::OpenCode, "opencode-2.6.7"),
    ] {
        let composer = agent.adapter().composer.supported().expect(name);
        let typed = screen(&format!("{name}-1-typed"));
        assert!(composer.holds(&typed, "hello 안녕하세요"), "{name}");
        // omp's composer is one marked line, which shows only a text's
        // first line; the others show the text however it wraps.
        if agent != AgentId::Omp {
            assert!(
                composer.holds(&typed, "hello\n안녕하세요\n"),
                "{name}: wrapped the same"
            );
        }
        assert!(!composer.holds(&typed, "hello"), "{name}: more than that");
        assert!(
            !composer.holds(&typed, "hello 안녕하세요 again"),
            "{name}: less than that"
        );
        assert!(
            !composer.holds(&screen(&format!("{name}-0-empty")), "hello 안녕하세요"),
            "{name}: empty"
        );
    }
}

/// What a composer shows is read by the same judgment as its verdict: the
/// words typed into it, nothing for an empty or erased one or a suggestion,
/// a paste as what the screen shows of it, and no composer as the step that
/// missed it (`docs/delivery.md`, Words left in the terminal's input).
#[test]
fn a_composer_shows_the_words_left_in_it_and_nothing_when_it_reads_empty() {
    for (agent, name) in [
        (AgentId::ClaudeCode, "claude"),
        (AgentId::Codex, "codex"),
        (AgentId::Grok, "grok"),
        (AgentId::Pi, "pi"),
        (AgentId::Omp, "omp"),
        (AgentId::Antigravity, "agy"),
    ] {
        let composer = agent.adapter().composer.supported().expect(name);
        assert_eq!(
            composer.shown(&screen(&format!("{name}-1-typed"))),
            Ok(Some("hello 안녕하세요".to_owned())),
            "{name}: typed"
        );
        for empty in ["0-empty", "2-erased", "5-cleared"] {
            assert_eq!(
                composer.shown(&screen(&format!("{name}-{empty}"))),
                Ok(None),
                "{name}: {empty}"
            );
        }
        let pasted = composer
            .shown(&screen(&format!("{name}-3-pasted")))
            .expect(name)
            .expect(name);
        assert!(!pasted.trim().is_empty(), "{name}: pasted");
        assert_eq!(
            composer.shown(&screen(&format!("{name}-3-pasted"))),
            Ok(Some(pasted)),
            "{name}: the same screen reads the same text"
        );
        assert!(
            composer.shown("plain output\nno composer here").is_err(),
            "{name}: no composer"
        );
    }
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    assert_eq!(
        claude.shown(&screen("claude-2.1.332-suggest-0-suggested")),
        Ok(None),
        "a suggestion is not the operator's"
    );
    assert_eq!(
        claude.shown(&screen("claude-3-pasted")),
        Ok(Some("[Pasted text #1 +11 lines]".to_owned())),
        "a paste kept as one mark shows as the mark"
    );
}

/// omp 18.7.0 left a three-line brief in its composer, its Enter lost while
/// its session start ran (captured 2026-10-31 under Herdr 0.9.5): the one
/// line omp's composer is read from is the brief's first line.
#[test]
fn omp_holds_a_brief_left_unsubmitted_by_its_first_line() {
    let composer = AgentId::Omp.adapter().composer.supported().unwrap();
    let held = screen("omp-18.7.0-brief-held");
    let brief =
        "Line one of the brief.\nReply with exactly the token on the next line.\nJOURNEY-31FD51C1";
    assert!(composer.holds(&held, brief));
    assert!(!composer.holds(&held, "Another brief.\nJOURNEY-31FD51C1"));
}

/// A paste the agent keeps as one mark shows in its composer as that mark
/// alone, with the paste's line count in the agent's own unit: twelve lines
/// pasted (the captures above) are held, any other count is another paste,
/// and an agent whose mark has no count, or that shows the text, holds it
/// only as text.
#[test]
fn a_composer_holds_a_paste_by_the_agents_mark_with_its_line_count() {
    let twelve: String = (1..=12)
        .map(|n| format!("composer check line {n:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    let thirteen = format!("{twelve}\ncomposer check line 13");
    for (agent, name) in [
        (AgentId::ClaudeCode, "claude"),
        (AgentId::ClaudeCode, "claude-2.1.314-labelled"),
        (AgentId::Grok, "grok"),
        (AgentId::Grok, "grok-legacy"),
        (AgentId::Pi, "pi"),
        (AgentId::Antigravity, "agy"),
    ] {
        let composer = agent.adapter().composer.supported().expect(name);
        let pasted = screen(&format!("{name}-3-pasted"));
        assert!(composer.holds(&pasted, &twelve), "{name}");
        assert!(!composer.holds(&pasted, &thirteen), "{name}: another count");
        assert!(
            !composer.holds(&screen(&format!("{name}-5-cleared")), &twelve),
            "{name}: cleared"
        );
    }
    let omp = AgentId::Omp.adapter().composer.supported().unwrap();
    assert!(
        !omp.holds(&screen("omp-3-pasted"), &twelve),
        "no count to match"
    );
}

/// `hide pane send --paste` goes only to an agent the composer cell
/// measured taking a paste whole: every measured agent on every system but
/// Grok on Windows, which sends a paste partway (docs/INSTALL.md).
#[test]
fn every_measured_agent_takes_one_paste_except_grok_on_windows() {
    let takes = |agent: AgentId, windows| agent.adapter().start.unwrap().one_paste.include(windows);
    for agent in [
        AgentId::ClaudeCode,
        AgentId::Codex,
        AgentId::Pi,
        AgentId::Omp,
        AgentId::Antigravity,
        AgentId::Hermes,
    ] {
        assert!(takes(agent, false) && takes(agent, true), "{agent:?}");
    }
    assert!(takes(AgentId::Grok, false));
    assert!(!takes(AgentId::Grok, true));
}

/// Who put what a composer shows there (`hide pane read`'s `input`): the
/// agent's own guess at the next prompt is a suggestion, never typed, on
/// every agent that draws one in a pen of its own; text no drawing explains
/// is typed; and where Hide cannot tell, because the agent's guess has no
/// pen of its own or no composer is on the screen, the author is unknown
/// (with-hide/hide thread 10: a Claude Code suggestion told to the operator
/// as their unsent words).
#[test]
fn a_composer_names_a_suggestion_typed_text_and_an_author_it_cannot_tell() {
    let suggestion = |text: &str| Input::Suggestion(text.to_owned());
    let typed = |text: &str| Input::Typed(text.to_owned());
    let claude = AgentId::ClaudeCode.adapter().composer.supported().unwrap();
    for (name, want) in [
        (
            "claude-2.1.332-suggest-0-suggested",
            suggestion("CI 결과 알려줘"),
        ),
        ("claude-2.1.332-suggest-1-typed", typed("abc")),
        (
            "claude-2.1.332-suggest-2-erased",
            suggestion("CI 결과 알려줘"),
        ),
        ("claude-2.1.332-suggest-6-taken", typed("CI 결과 알려줘")),
        // Its start hint is drawn dim too: the agent's words, not typed.
        (
            "claude-0-empty",
            suggestion("Try \"write a test for actions.ts\""),
        ),
        ("claude-1-typed", typed("hello 안녕하세요")),
    ] {
        assert_eq!(claude.input(&screen(name)), want, "{name}");
    }
    let grok = AgentId::Grok.adapter().composer.supported().unwrap();
    for console in ["suggest", "legacy"] {
        let name = format!("grok-{console}-0-suggested");
        assert!(
            matches!(grok.input(&screen(&name)), Input::Suggestion(text) if !text.is_empty()),
            "{name}"
        );
        // Typed letters before the rest of the guess are typed, the rest not.
        let name = format!("grok-{console}-6-typed-prefix");
        let Input::Typed(text) = grok.input(&screen(&name)) else {
            panic!("{name}: typed");
        };
        let Input::Suggestion(guess) = grok.input(&screen(&format!("grok-{console}-0-suggested")))
        else {
            unreachable!()
        };
        assert!(
            guess.starts_with(&text) && guess != text,
            "{name}: {text:?} is the typed start of {guess:?}"
        );
    }
    let codex = AgentId::Codex.adapter().composer.supported().unwrap();
    assert_eq!(
        codex.input(&screen("codex-0-empty")),
        Input::Empty,
        "a fixed hint is no suggestion"
    );
    assert_eq!(
        codex.input(&screen("codex-1-typed")),
        typed("hello 안녕하세요")
    );
    let omp = AgentId::Omp.adapter().composer.supported().unwrap();
    assert_eq!(
        omp.input(&screen("omp-19.2.1-predicted")),
        Input::Unknown(Some("JOURNEY-FB3D0CB2".to_owned())),
        "a guess in a pen typed text can take has no author Hide can tell"
    );
    assert_eq!(
        omp.input(&screen("omp-1-typed")),
        Input::Unknown(Some("hello 안녕하세요".to_owned())),
        "nor has a draft in the same composer"
    );
    for (agent, name) in [
        (AgentId::ClaudeCode, "claude"),
        (AgentId::Codex, "codex"),
        (AgentId::Grok, "grok"),
        (AgentId::Pi, "pi"),
        (AgentId::Omp, "omp"),
        (AgentId::Antigravity, "agy"),
    ] {
        let composer = agent.adapter().composer.supported().expect(name);
        assert_eq!(
            composer.input("plain output\nno composer here"),
            Input::Unknown(None),
            "{name}: no composer"
        );
    }
}

/// Every screen a letter's bell can meet in Pi 1.0.4 and 1.9.1, omo 5.1.193
/// (built on Pi) and omp 18.7.0 and 19.4.11, the oldest supported and the
/// pinned versions, each opened in an isolated Hide on the fake model at 120
/// columns on 2026-12-26 (the last 26 rows, trailing blanks and the machine's
/// paths taken out). Which of them read empty is listed whole, so a screen
/// that starts to, or a new capture that does, is looked at here.
#[test]
fn only_pis_and_omps_own_empty_prompt_reads_empty_among_the_screens_a_bell_can_meet() {
    // The empty prompt itself: after a key was typed and erased, while a turn
    // runs, after one was interrupted, under an update notice (omo shows
    // none), and with the file list Tab opens under it, where the line goes in
    // as one prompt.
    const PROMPT: [&str; 5] = [
        "rest",
        "working",
        "interrupted",
        "files_under_empty_prompt",
        "update_notice",
    ];
    // Text a person typed, which a composer that marks itself holds.
    const TYPED: [&str; 3] = ["rest_draft", "popup_commands", "popup_files"];
    // The prompt still on show while something else takes the keys, which
    // another fact holds the letter for: an editor in a window of its own
    // (the program reads no keys), omp 19's question form and tool approval
    // (the session waits for the operator), omo's first start, which asks
    // nothing (no session is known yet), and a panel an extension draws over
    // the screen (Pi reports it; omp before 19.2.0 does not and is not rung,
    // `Bell::covered_unseen`).
    const EDITOR: &str = "editor_in_a_window";
    const PANELS: [&str; 2] = ["extension_overlay", "overlay_after_turn"];
    for (program, agent, on_show) in [
        ("pi-1.0.4", AgentId::Pi, [&[EDITOR][..], &PANELS].concat()),
        ("pi-1.9.1", AgentId::Pi, [&[EDITOR][..], &PANELS].concat()),
        (
            "omo-5.1.193",
            AgentId::Pi,
            [&[EDITOR, "first_run"][..], &PANELS].concat(),
        ),
        (
            "omp-18.7.0",
            AgentId::Omp,
            [&[EDITOR][..], &PANELS].concat(),
        ),
        (
            "omp-19.4.11",
            AgentId::Omp,
            vec![EDITOR, "question", "tool_approval"],
        ),
    ] {
        let composer = agent.adapter().composer.supported().unwrap();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/fixtures/composer/scenes/{program}.json"));
        let scenes: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut expected = [&PROMPT[..], &on_show].concat();
        expected.retain(|scene| *scene != "update_notice" || !program.starts_with("omo"));
        expected.sort_unstable();
        let empty: Vec<&str> = scenes
            .iter()
            .filter(|(_, screen)| composer.judge(screen) == Verdict::Empty)
            .map(|(scene, _)| scene.as_str())
            .collect();
        assert_eq!(empty, expected, "{program}");
        // While nobody touched the pane, text in a composer that marks itself
        // is the agent's own and a letter is typed over it, so no picker,
        // question or dialog may read as such text: a question an extension
        // opened after a turn did, and a forced letter answered it.
        for (scene, screen) in &scenes {
            if TYPED.contains(&scene.as_str()) || expected.contains(&scene.as_str()) {
                continue;
            }
            assert!(
                composer.judge(screen) == Verdict::NotFound || !composer.marks_itself(),
                "{program} {scene}: {:?}",
                composer.explain(screen)
            );
        }
    }
}

/// Every screen a letter's bell can meet in Hermes 1.1.1, opened at 120 and 50
/// columns in an isolated Hide on the fake model on 2026-12-27; 0.23.4 drew the
/// same marks on macOS, Linux and Windows. Its model picker, command palette,
/// rewind list and stash list leave its empty prompt on show and take the
/// keys, which only the status line or their own border tells.
#[test]
fn only_hermess_own_empty_prompt_reads_empty_among_the_screens_a_bell_can_meet() {
    let hermes = AgentId::Hermes.adapter().composer.supported().unwrap();
    const PROMPT: [&str; 10] = [
        "after_new",
        "error_key",
        "error_quota",
        "error_rate_limit",
        "error_request",
        "interrupted",
        "rest",
        "rest_erased",
        "rest_never_used",
        // One draft kept aside changes the hint and opens nothing.
        "stash_one",
    ];
    for columns in ["", "-50-columns"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/composer/scenes/hermes-1.1.1{columns}.json"
        ));
        let scenes: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for (scene, screen) in &scenes {
            let want = match scene.as_str() {
                scene if PROMPT.contains(&scene) => Ok(()),
                "rest_draft" => Err(Miss::PlaceholderStyle),
                // In a wide pane the prompt's lower rule lies over the list.
                "popup_commands" | "popup_files" if !columns.is_empty() => {
                    Err(Miss::PlaceholderStyle)
                }
                // The status line stays under these three, and what stands
                // above the prompt ends in a border.
                "rewind_list" | "stash_list" | "box_printed_by_a_command" => Err(Miss::OpenAbove),
                _ => Err(Miss::NoRegion),
            };
            assert_eq!(hermes.explain(screen), want, "{scene}{columns}");
        }
        assert!(hermes.holds(&scenes["rest_draft"], "alf a draft 한글"));
        assert_eq!(
            hermes.input(&scenes["rest"]),
            Input::Empty,
            "a hint is nobody's words"
        );
    }
}

/// Every screen a letter's bell can meet in OpenCode 2.6.7, opened at 120 and
/// 50 columns in a private terminal on the fake model on 2026-12-27 and 28.
/// The windows in `COVERED` leave its empty prompt on show and take the keys:
/// only its plugin tells them (`BellDeclaration::covered_unseen`, tested in
/// hide-agent-hooks), so the prompt reads empty under each here.
#[test]
fn opencodes_prompt_reads_empty_under_its_windows_and_nowhere_else() {
    const PROMPT: [&str; 7] = [
        "after_escape",
        "agent_switch",
        "leader_pending",
        "rest",
        "rest_erased",
        "rest_never_used",
        "working",
    ];
    const COVERED: [&str; 14] = [
        "command_palette",
        "connect_provider",
        "diff",
        "fork_dialog",
        "help",
        "model_picker",
        "session_picker",
        "settings",
        "status",
        "terminal_pane",
        "themes",
        "timeline",
        "update_highlights",
        "usage",
    ];
    // The words of an interrupted turn go back into the prompt.
    const HELD: [&str; 5] = [
        "interrupted",
        "popup_commands",
        "popup_files",
        "rest_draft",
        "working_draft",
    ];
    let opencode = AgentId::OpenCode.adapter().composer.supported().unwrap();
    for columns in ["", "-50-columns"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/composer/scenes/opencode-2.6.7{columns}.json"
        ));
        let scenes: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for (scene, screen) in &scenes {
            let scene = scene.as_str();
            let want = match scene {
                // In a narrow pane the changes stand in the prompt's place.
                "diff" if !columns.is_empty() => Err(Miss::NoRegion),
                _ if PROMPT.contains(&scene) || COVERED.contains(&scene) => Ok(()),
                _ if HELD.contains(&scene) => Err(Miss::NotPlaceholder),
                _ => Err(Miss::NoRegion),
            };
            assert_eq!(opencode.explain(screen), want, "{scene}{columns}");
        }
        assert!(opencode.holds(&scenes["rest_draft"], "쓰던 글"));
        assert_eq!(
            opencode.input(&scenes["rest_never_used"]),
            Input::Empty,
            "a hint is nobody's words"
        );
    }
}

/// Beside its prompt OpenCode draws a panel in a pane wider than 120 columns,
/// whose words stand on the prompt's own lines when the pane is low (200
/// columns and 12 rows, 2026-12-28): they are no input.
#[test]
fn opencodes_panel_beside_the_prompt_is_no_input() {
    let opencode = AgentId::OpenCode.adapter().composer.supported().unwrap();
    let empty = screen("opencode-2.6.7-beside-panel-0-empty");
    assert!(empty.contains("20% cached"), "the panel is on the screen");
    assert_eq!(opencode.explain(&empty), Ok(()));
    let typed = screen("opencode-2.6.7-beside-panel-1-typed");
    assert!(opencode.holds(&typed, "hello 안녕하세요"));
}

/// A Hermes that went to a kept conversation by `/resume` prints its earlier
/// turns in a box right above the prompt, and nothing under it until the next
/// turn: a letter or a fork's command waits for no turn there. The same box in
/// a panel's own pen covers the prompt. The agent journey's screen of
/// 2026-12-28 on Linux.
#[test]
fn the_box_of_a_resumed_hermess_earlier_turns_covers_no_prompt() {
    let hermes = AgentId::Hermes.adapter().composer.supported().unwrap();
    let screen = include_str!("../fixtures/composer/hermes-1.1.1-resumed.ansi");
    assert_eq!(hermes.explain(screen), Ok(()));
    assert_eq!(hermes.input(screen), Input::Empty);
    assert_eq!(
        hermes.explain(&screen.replace("\x1b[2m", "")),
        Err(Miss::OpenAbove)
    );
}

/// Hermes's prompt names the account when it is one of Hermes's own profiles,
/// and nothing else may stand before the glyph.
#[test]
fn hermess_prompt_may_name_the_account_before_its_glyph() {
    let hermes = AgentId::Hermes.adapter().composer.supported().unwrap();
    let rule = "─".repeat(60);
    let screen = |prompt: &str, status: &str| {
        format!("{rule}\n❯ sent before\n{rule}\n\n{rule}\n{prompt}\n{rule}\n{status}")
    };
    let status = " ☤ model · 1s";
    let hint = "\x1b[3mAsk anything\x1b[0m";
    assert_eq!(
        hermes.explain(&screen(&format!("❯ {hint}"), status)),
        Ok(())
    );
    assert_eq!(
        hermes.explain(&screen(&format!("work-2 ❯ {hint}"), status)),
        Ok(())
    );
    assert_eq!(
        hermes.input(&screen("work-2 ❯ hello", status)),
        Input::Typed("hello".to_owned())
    );
    for (prompt, status) in [
        // A state's own mark, and a skin's own glyph.
        (format!("☤ ❯ {hint}"), status),
        (format!("two words ❯ {hint}"), status),
        (format!("> {hint}"), status),
        // The status line switched off, or another line in its place.
        (format!("❯ {hint}"), ""),
        (format!("❯ {hint}"), "☤ type to redirect this turn"),
    ] {
        assert_eq!(
            hermes.explain(&screen(&prompt, status)),
            Err(Miss::NoRegion),
            "{prompt} {status}"
        );
    }
}
