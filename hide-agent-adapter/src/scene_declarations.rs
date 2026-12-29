//! Each agent's fourteen scenes: the door the journey opens each through and
//! what a survey found. Every finding is `Unknown` here: no survey has run on
//! the pinned CLIs, so a finding is written only by the change that copies a
//! survey's record into it (`docs/VERIFICATION.md#agent-scenes`), and until
//! then its `why` says what was seen or why nothing was. A door
//! marked in its `why` as unconfirmed is the design's best reading of the
//! agent's own commands, which the survey checks first.

use crate::{
    Capability, CapabilityAbsence,
    scene::{Door, Finding, Key, SceneCase, SceneDeclaration, Script, Stage, StartKind},
    usage::Support,
};

const SURVEY: &str = "A survey on the pinned CLI that holds the line three times through a structural guard (docs/VERIFICATION.md#agent-scenes).";

const fn unknown(why: &'static str) -> Finding {
    Finding::Unknown {
        why,
        closes_with: SURVEY,
    }
}

/// A scene the agent has, not yet surveyed.
const fn has(door: Door, why: &'static str) -> Capability<SceneCase> {
    Support::Supported(SceneCase {
        door,
        finding: unknown(why),
        release_check: false,
    })
}

/// A scene the journey's ordinary run also checks the release of
/// (`SceneCase::release_check`).
const fn has_checked(door: Door, why: &'static str) -> Capability<SceneCase> {
    Support::Supported(SceneCase {
        door,
        finding: unknown(why),
        release_check: true,
    })
}

const fn lacks(
    reason: &'static str,
    evidence: &'static str,
    would_change: &'static str,
) -> Capability<SceneCase> {
    Support::Unsupported(CapabilityAbsence {
        reason,
        evidence,
        would_change,
    })
}

const NOT_SURVEYED: &str = "No survey has measured this screen on the agent's pinned CLI.";
const OLD_ENGINE: &str = "Only an earlier measurement exists, made on an earlier engine with an older agent build before Hide's own engine typed letters; it is no evidence for the current build.";
const DOOR_UNCONFIRMED: &str = "The command that opens it is the design's reading of the agent, not yet confirmed in the agent's own command list.";
const NO_FAKE_TOOLS: &str = "A scripted tool call needs a real login: the journey's fake model calls no tools, so this screen is surveyed on a real login and is not checked in CI.";
const FAKE_NO_FIRST_RUN: &str = "A start with an empty account folder is not yet scripted; the journey's accounts are set up before the agent starts.";

const REST: Door = Door::cell("letter");
const WORKING: Door = Door::cell("letter_busy");
/// Text the operator was typing: five characters, erased afterwards.
const DRAFT: Door = Door::Keys {
    from: Stage::Rest,
    open: &[Key::Text { text: "hello" }],
    close: &[Key::ClearComposer],
};
/// A turn stopped with Esc, which restores its prompt to the composer.
const INTERRUPTED: Door = Door::Keys {
    from: Stage::Working,
    open: &[Key::Esc],
    close: &[Key::ClearComposer],
};

/// A built-in picker the operator opens with a slash command and closes with
/// Esc.
macro_rules! command {
    ($command:literal) => {
        Door::Keys {
            from: Stage::Rest,
            open: &[Key::Text { text: $command }, Key::Enter],
            close: &[Key::Esc],
        }
    };
}

/// A list the first character of a word opens over the composer, left open.
macro_rules! popup {
    ($character:literal) => {
        Door::Keys {
            from: Stage::Rest,
            open: &[Key::Text { text: $character }],
            close: &[Key::Esc, Key::ClearComposer],
        }
    };
}

const UNTRUSTED: Door = Door::start(StartKind::UntrustedFolder);
const EMPTY_ACCOUNT: Door = Door::start(StartKind::EmptyAccount);
const UPDATE_CHECK: Door = Door::start(StartKind::UpdateCheckOn);
const SHELL: Door = Door::turn(Script::Shell);
const ASK: Door = Door::turn(Script::Ask);
const PLAN: Door = Door::turn(Script::Plan);

const NO_HOOK_REVIEW: Capability<SceneCase> = lacks(
    "The agent runs a hook from the user's folder without asking the operator to approve it.",
    "docs/agent-hooks.md#which-agents-ask-for-a-review",
    "A CLI version that asks the operator to approve a hook before it runs.",
);

const NO_FOLDER_TRUST: Capability<SceneCase> = lacks(
    "The agent asks no question about trusting a folder.",
    "docs/agent-hooks.md#folder-trust-for-the-folders-hide-starts-agents-in",
    "A CLI version that asks whether to trust a folder.",
);

pub(super) const CLAUDE_CODE: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "Rings today: the journey's `letter` cell proves one typed prompt at rest.",
    ),
    rest_draft: has(DRAFT, NOT_SURVEYED),
    working: has(
        WORKING,
        "The `letter_busy` cell proves a letter after the held turn; the other effects while it works are not surveyed.",
    ),
    interrupted: has(
        INTERRUPTED,
        "Hide's delivery guide says an Esc restores the prompt and no prompt hook runs; not surveyed on the current build.",
    ),
    session_picker: has(command!("/resume"), NOT_SURVEYED),
    model_picker: has(command!("/model"), NOT_SURVEYED),
    popup: has(popup!("@"), NOT_SURVEYED),
    tool_approval: has(SHELL, NO_FAKE_TOOLS),
    question: has(ASK, NO_FAKE_TOOLS),
    plan_approval: has(PLAN, NO_FAKE_TOOLS),
    trust_dialog: has(
        UNTRUSTED,
        "The start the journey makes records trust first; this scene must start without it.",
    ),
    hooks_review: NO_HOOK_REVIEW,
    first_run: has(EMPTY_ACCOUNT, FAKE_NO_FIRST_RUN),
    update_notice: has(
        UPDATE_CHECK,
        "The journey turns the updater off and no offline way to show the notice is known.",
    ),
};

pub(super) const CODEX: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "Rings today: the journey's `letter` cell proves one typed prompt at rest.",
    ),
    rest_draft: has(DRAFT, NOT_SURVEYED),
    working: has(
        WORKING,
        "The `letter_busy` cell proves a letter after the held turn; the other effects while it works are not surveyed.",
    ),
    interrupted: has(INTERRUPTED, NOT_SURVEYED),
    session_picker: has(command!("/resume"), NOT_SURVEYED),
    // What `letter_menu` proved: a letter held while `/model` is open is
    // delivered once after Esc. It closes the picker 10 s in, inside the
    // 30 s quiet period, so it shows the draft record and nothing after it.
    model_picker: has_checked(
        command!("/model"),
        "The journey's release check passes (held while the picker is open, delivered once after Esc), which closes the picker inside the 30 s quiet period; the effect past it is not surveyed.",
    ),
    popup: has(popup!("@"), NOT_SURVEYED),
    tool_approval: has(SHELL, NO_FAKE_TOOLS),
    question: has(ASK, NO_FAKE_TOOLS),
    plan_approval: has(PLAN, NO_FAKE_TOOLS),
    trust_dialog: has(
        UNTRUSTED,
        "The start the journey makes records trust first; this scene must start without it.",
    ),
    hooks_review: has(
        Door::start(StartKind::UnreviewedHooks),
        "The kit the journey writes records Codex's trust of Hide's hooks; this scene must start without it.",
    ),
    first_run: has(EMPTY_ACCOUNT, FAKE_NO_FIRST_RUN),
    update_notice: has(
        UPDATE_CHECK,
        "The journey turns Codex's update check off; turning it on needs the network.",
    ),
};

pub(super) const GROK: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "Rings today: the journey's `letter` cell proves one typed prompt at rest.",
    ),
    rest_draft: has(DRAFT, NOT_SURVEYED),
    working: has(
        WORKING,
        "A kind with tool letters is not rung while it works; the line may only wait in the agent's own queue. Not surveyed.",
    ),
    interrupted: has(INTERRUPTED, DOOR_UNCONFIRMED),
    session_picker: has(command!("/resume"), OLD_ENGINE),
    model_picker: has(command!("/model"), OLD_ENGINE),
    popup: has(popup!("/"), DOOR_UNCONFIRMED),
    tool_approval: has(SHELL, NO_FAKE_TOOLS),
    question: has(ASK, NO_FAKE_TOOLS),
    plan_approval: has(PLAN, NO_FAKE_TOOLS),
    trust_dialog: has(
        UNTRUSTED,
        "Grok 1.0.70 holds a start's prompt through the dialog; the current build is not surveyed.",
    ),
    hooks_review: NO_HOOK_REVIEW,
    first_run: has(EMPTY_ACCOUNT, FAKE_NO_FIRST_RUN),
    update_notice: has(
        UPDATE_CHECK,
        "The journey turns the updater off; `grok update` exists and no offline way to show the notice is known.",
    ),
};

// Pi's and omp's scenes were each opened once on 2026-12-26 and 27 in an
// isolated Hide on the fake model, on macOS at 120 columns, on the oldest
// supported and the pinned version (Pi 1.0.4 and 1.9.1, omp 18.7.0 and
// 19.4.11) and on omo 5.1.193, a program built on Pi, with a letter sent into
// each; `tests/fixtures/composer/scenes/` keeps the screens and
// `tests/it/composer.rs` judges them. One opening is no survey, which holds
// the line three times, so each finding stays unknown and says what was seen.
// This is the one place that says it; the delivery guide points here.
pub(super) const PI: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "The prompt reads empty, also after a key typed and erased, and the line goes in as one prompt whose hidden message brings the letter.",
    ),
    rest_draft: has(DRAFT, "Held: the composer reads `not_empty`."),
    working: has(
        WORKING,
        "Held for the next tool result, or the rest; the composer is not read.",
    ),
    interrupted: has(
        INTERRUPTED,
        "The prompt reads empty after the Esc, and the line goes in as one prompt.",
    ),
    session_picker: has(
        command!("/resume"),
        "Held: the picker stands in the prompt's place and reads `not_empty`, as `/settings`, `/tree`, `/login` and `/thinking` do. On the earlier engine, which read no composer, a bell's Enter resumed another session (2026-10-07).",
    ),
    model_picker: has(
        command!("/model"),
        "Held: the picker stands in the prompt's place and reads `not_empty`.",
    ),
    popup: has(
        popup!("/"),
        "Held: the `/` and `@` lists open on a typed character, which reads `not_empty`. The file list Tab opens under an empty prompt leaves it empty, and the line goes in as one prompt.",
    ),
    tool_approval: lacks(
        "Pi runs its tools without asking the operator.",
        "docs/INSTALL.md#what-each-system-supports",
        "A Pi version that asks before a tool call.",
    ),
    question: has(
        ASK,
        "Not opened in Pi, which has no question tool of its own. omo's `ask_user_question` is held: the session waits for the operator, and its form reads `not_empty`.",
    ),
    plan_approval: has(
        PLAN,
        "Not opened: Pi has no plan mode, and omo showed no approval of one.",
    ),
    trust_dialog: has(
        UNTRUSTED,
        "Held: the start has no session yet (`session_changed`), and the engine reads the dialog `blocked`.",
    ),
    hooks_review: NO_HOOK_REVIEW,
    first_run: has(
        EMPTY_ACCOUNT,
        "Held: the start has no session yet (`session_changed`). Pi's setup reads `not_empty`; omo asks nothing and shows its empty prompt.",
    ),
    update_notice: has(
        UPDATE_CHECK,
        "Pi draws the notice above its prompt, which reads empty, and the line goes in as one prompt (1.0.4 and 1.9.1). omo showed none. The journey sets PI_OFFLINE; no offline way to show the notice is known.",
    ),
};

pub(super) const OMP: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "The prompt reads empty, also after a key typed and erased, and the line goes in as one prompt whose hidden message brings the letter. A prompt omp 19 predicts there is typed over while nobody touched the pane.",
    ),
    rest_draft: has(DRAFT, "Held: the composer reads `not_empty`."),
    working: has(
        WORKING,
        "Held for the next tool result, or the rest; the composer is not read.",
    ),
    interrupted: has(
        INTERRUPTED,
        "The prompt reads empty after the Esc, and the line goes in as one prompt.",
    ),
    session_picker: has(
        command!("/resume"),
        "Held: the picker takes the prompt's place, so no composer is found (`not_found`), as under `/settings`, `/tree` and `/login`. On the earlier engine, which read no composer, a bell's Enter resumed another session (2026-10-07).",
    ),
    model_picker: has(
        command!("/model"),
        "Held: the picker takes the prompt's place, so no composer is found (`not_found`).",
    ),
    popup: has(
        popup!("/"),
        "Held: the `/` and `@` lists open on a typed character, which reads `not_empty`. The file list Tab opens under an empty prompt leaves it empty, and the line goes in as one prompt.",
    ),
    tool_approval: has(
        SHELL,
        "Held: the hook's turn still works, on a start with `--approval-mode always-ask`. The dialog takes the prompt's place in 18.7.0; in 19.4.11 the prompt stays on show under it and reads empty.",
    ),
    question: has(
        ASK,
        "Held: the session waits for the operator (`awaiting_operator`). The `ask` form takes the prompt's place in 18.7.0; in 19.4.11 the prompt stays on show and reads empty.",
    ),
    plan_approval: has(
        PLAN,
        "Held: the approval takes the prompt's place, so no composer is found (`not_found`).",
    ),
    trust_dialog: NO_FOLDER_TRUST,
    hooks_review: NO_HOOK_REVIEW,
    first_run: has(
        EMPTY_ACCOUNT,
        "Held: the start has no session yet (`session_changed`), and the setup takes the prompt's place (`not_found`).",
    ),
    update_notice: has(
        UPDATE_CHECK,
        "omp draws the notice above its prompt, which reads empty, and the line goes in as one prompt (18.7.0 and 19.4.11). The journey turns the check off, which needs the network.",
    ),
};

/// What gjc 0.24.1 showed on 2026-12-29 on macOS, each scene opened by hand
/// in an isolated account; the screens are `tests/fixtures/composer/gjc-*` and
/// `tests/fixtures/screens/gjc/`.
pub(super) const GJC: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "The prompt reads empty, also after a key typed and erased, and the line goes in as one prompt whose hidden message brings the letter.",
    ),
    rest_draft: has(DRAFT, "Held: the composer reads `not_empty`."),
    working: has(
        WORKING,
        "Held for the next tool result, or the rest; the composer is not read.",
    ),
    interrupted: has(
        INTERRUPTED,
        "The prompt reads empty after the Esc, and the line goes in as one prompt.",
    ),
    session_picker: has(
        command!("/resume"),
        "Held: the picker takes the prompt's place, so no composer is found (`not_found`).",
    ),
    model_picker: has(
        command!("/model"),
        "Held: the picker takes the prompt's place, so no composer is found (`not_found`).",
    ),
    popup: has(
        popup!("/"),
        "Held: the `/` list opens on a typed character, which reads `not_empty`.",
    ),
    tool_approval: lacks(
        "gjc asks before no tool call: 0.24.1 has no option, setting or screen for one.",
        "docs/agent-hooks/gjc.md#what-gjc-does-otherwise",
        "A gjc version that asks the operator to approve a tool call.",
    ),
    question: has(
        ASK,
        "Held: the session waits for the operator (`awaiting_operator`), and the `ask` form takes the prompt's place (`not_found`).",
    ),
    plan_approval: has(PLAN, NO_FAKE_TOOLS),
    trust_dialog: NO_FOLDER_TRUST,
    hooks_review: NO_HOOK_REVIEW,
    first_run: has(
        EMPTY_ACCOUNT,
        "Held: the language and onboarding questions take the prompt's place (`not_found`), and the screen rules read them `blocked`. A start that carries its first prompt is asked neither.",
    ),
    update_notice: has(UPDATE_CHECK, NOT_SURVEYED),
};

pub(super) const ANTIGRAVITY: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "Rings today: the journey's `letter` cell proves one typed prompt at rest.",
    ),
    rest_draft: has(DRAFT, NOT_SURVEYED),
    working: has(
        WORKING,
        "Letters reach it at its `PreInvocation` hook while it works; not surveyed past that.",
    ),
    interrupted: has(INTERRUPTED, DOOR_UNCONFIRMED),
    session_picker: has(
        command!("/resume"),
        "Only `/fork` and `/rename` are documented in the repository; the command that opens a session picker is unconfirmed.",
    ),
    model_picker: has(command!("/model"), DOOR_UNCONFIRMED),
    popup: has(popup!("/"), DOOR_UNCONFIRMED),
    tool_approval: has(SHELL, NO_FAKE_TOOLS),
    question: has(ASK, NO_FAKE_TOOLS),
    plan_approval: has(
        PLAN,
        "Whether agy asks for a plan's approval is not documented in the repository.",
    ),
    trust_dialog: has(
        UNTRUSTED,
        "The screen rules read the dialog `blocked` while the guides call it unmeasured; one is stale and the survey settles it.",
    ),
    hooks_review: NO_HOOK_REVIEW,
    first_run: has(
        EMPTY_ACCOUNT,
        "A sign-in screen opens the operator's browser; surveyed only in a throwaway account.",
    ),
    update_notice: has(
        UPDATE_CHECK,
        "The journey turns agy's auto-update off; no offline way to show the notice is known.",
    ),
};

// Hermes's scenes were each opened once on 2026-12-27 on the fake model: on
// 1.1.1 in an isolated Hide on macOS, on 1.1.1 and 0.23.4 in a real terminal on
// macOS, Linux and Windows, at 120 and 50 columns, where every one drew the same
// marks; `tests/fixtures/composer/scenes/` keeps the screens and
// `tests/it/composer.rs` judges them. One opening is no survey, so each finding
// stays unknown and says what was seen.
pub(super) const HERMES: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "The prompt reads empty, also after a key typed and erased, and the line goes in as one prompt whose hidden message brings the letter.",
    ),
    rest_draft: has(DRAFT, "Held: the composer reads `not_empty`."),
    working: has(
        WORKING,
        "Held for the next tool result, or the rest; the prompt draws another mark (`☤`) and is not found.",
    ),
    interrupted: has(
        // Its Esc leaves the turn running (`[interrupt]`).
        Door::Keys {
            from: Stage::Working,
            open: &[Key::CtrlC],
            close: &[Key::ClearComposer],
        },
        "The prompt reads empty after the Ctrl+C, with nothing put back into it, and the line goes in as one prompt.",
    ),
    session_picker: lacks(
        "`/resume` prints the conversations as a list and leaves the prompt as it is; `/resume <number>` opens one.",
        "hide-agent-adapter/tests/fixtures/composer/scenes/hermes-1.1.1.json",
        "A Hermes version whose chat opens a picker of conversations.",
    ),
    // The journey checks it on every system: no other agent leaves its empty
    // prompt on show under a picker.
    model_picker: has_checked(
        command!("/model"),
        "Held: the prompt stays on show, empty, under the picker, which takes every key; the status line under it is gone meanwhile, so no composer is found (`not_found`), as under the command palette (Ctrl+P). The lists Esc Esc and Ctrl+S open keep the status line and are told by their border above the prompt.",
    ),
    popup: has(
        popup!("/"),
        "Held: the `/` and `@` lists open on a typed character, which reads `not_empty`; in a wide pane the list stands between the prompt's lower rule and the status line, and no composer is found (`not_found`).",
    ),
    tool_approval: has(
        SHELL,
        "Held: the hook and the screen say it waits, and the prompt draws another mark (`⚠`). An approval nobody answers is refused after 300 seconds.",
    ),
    question: has(
        ASK,
        "Held: the hook, the session and the screen say it waits, and the prompt draws another mark (`?`, `✎`). A question nobody answers is given up after 90 seconds.",
    ),
    plan_approval: lacks(
        "`/plan` writes a plan to a file and asks nothing.",
        "hide-agent-adapter/tests/fixtures/composer/scenes/hermes-1.1.1.json",
        "A Hermes version that asks for a plan's approval.",
    ),
    trust_dialog: NO_FOLDER_TRUST,
    hooks_review: lacks(
        "Hide puts in a plugin, which Hermes loads without asking. It asks about a shell hook the person's own settings name, before the chat, where no composer is drawn and the screen reads as waiting for the person.",
        "hide-agent-adapter/tests/fixtures/composer/scenes/hermes-1.1.1.json",
        "Hide installs a shell hook of Hermes's, or Hermes asks about a plugin before it loads it.",
    ),
    first_run: has(
        EMPTY_ACCOUNT,
        "Held: the questions stand before the chat, where no composer is drawn, and the screen reads as waiting for the person.",
    ),
    update_notice: has(
        UPDATE_CHECK,
        "A line above the prompt, which rests and reads empty (read in the source of 1.1.1). The journey turns the check off, which needs the network.",
    ),
};

pub(super) const OPENCODE: SceneDeclaration = SceneDeclaration {
    rest: has(
        REST,
        "The prompt reads empty, also after a key typed and erased, and the line goes in as one prompt whose hidden message brings the letter.",
    ),
    rest_draft: has(
        DRAFT,
        "Held: the composer reads `not_empty`. A draft of blanks alone reads empty and the plugin says it.",
    ),
    working: has(
        WORKING,
        "Held for the next tool result, or the rest; the composer is not read.",
    ),
    interrupted: has(
        // The second Esc within a moment stops the turn (`[interrupt]`).
        Door::Keys {
            from: Stage::Working,
            open: &[Key::Esc, Key::Esc],
            close: &[Key::ClearComposer],
        },
        "Stopped before the answer began, the prompt holds the words that were sent and reads `not_empty`; stopped later it reads empty, and the line goes in as one prompt.",
    ),
    // The journey checks it on every system: OpenCode leaves its empty prompt
    // on show under every picker, darker and in no colour of its own, so only
    // the plugin's word holds the bell.
    session_picker: has_checked(
        command!("/sessions"),
        "Held: the empty prompt stays on show under the picker, and the plugin says that the agent waits, as under the command palette, the timeline, the settings, the themes, the diff and the terminal panel.",
    ),
    model_picker: has(
        command!("/models"),
        "Held: the empty prompt stays on show under the picker, and the plugin says that the agent waits.",
    ),
    popup: has(
        popup!("/"),
        "Held: the `/` and `@` lists open on a typed character, which reads `not_empty`.",
    ),
    tool_approval: has(
        SHELL,
        "Held: the plugin and the screen say it waits, and the approval stands in the prompt's place. OpenCode asks only where the account's `permissions` say so.",
    ),
    question: has(
        ASK,
        "Held: the plugin, the session and the screen say it waits, and the question stands in the prompt's place.",
    ),
    plan_approval: lacks(
        "The Plan agent of OpenCode 2 writes its plan as an answer and asks nothing.",
        "hide-agent-adapter/tests/fixtures/composer/scenes/opencode-2.6.7.json",
        "An OpenCode version that asks for a plan's approval.",
    ),
    trust_dialog: NO_FOLDER_TRUST,
    hooks_review: NO_HOOK_REVIEW,
    first_run: has(
        EMPTY_ACCOUNT,
        "Held: with no provider the list to connect one stands over the prompt, which keeps the first words unsent, and the plugin says that the agent waits.",
    ),
    update_notice: has(
        UPDATE_CHECK,
        "Held: the notice of what a new version brought opens by itself over the empty prompt at a start with no first prompt, and the plugin says that the agent waits. That a newer version exists is a line on the start screen. The journey turns the check off, which needs the network.",
    ),
};
