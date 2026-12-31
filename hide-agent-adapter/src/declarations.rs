use super::*;
use crate::definition::builtin as defs;
use composer::{Composer, Cut, LineCount, PasteMark, Placeholder, Region, Style};
const GROK_CONTEXT_ABSENCE: CapabilityAbsence = CapabilityAbsence {
    reason: "Grok discards SessionStart and UserPromptSubmit output; the installed path cannot inject guidance or Memory.",
    evidence: "docs/agent-hooks.md#which-agents-hide-supports",
    would_change: "Prove a model-context delivery path on the real agent, implement it and add installed-host and journey fixtures.",
};

const RETIRED_CONTEXT_ABSENCE: CapabilityAbsence = CapabilityAbsence {
    reason: "Cursor is retired from active support; only historical conversation reading remains.",
    evidence: "docs/agent-hooks.md",
    would_change: "Restore active support with hooks Hide installs and measured context and title contracts.",
};

/// Hide AI's calls are proven read-only, and Hermes's one-question run takes
/// its tools from the account's settings.
const HERMES_NO_READ_ONLY_RUN: CapabilityAbsence = CapabilityAbsence {
    reason: "Hermes answers one question (`chat -Q`) through its background process, with the account's own tools, plugins and memory, and keeps the question as a conversation of the person's; no option gives it no tools and keeps nothing.",
    evidence: "docs/ai-providers/providers.md#providers",
    would_change: "A Hermes option that answers one question with no tool, no plugin and no conversation kept, proven on every system as the other providers' is.",
};

const HERMES_NO_LIMITS: Support<LimitSource> = absent(
    AbsenceKind::NoSuchData,
    "The agent has no subscription window of its own: it runs on the model provider the operator chose.",
    "The agent exposes its own subscription limits.",
);

/// OpenCode 2 answers one question with `opencode run`, which runs in the
/// account's own server.
const OPENCODE_NO_READ_ONLY_RUN: CapabilityAbsence = CapabilityAbsence {
    reason: "OpenCode answers one question (`opencode run`) in the server every conversation of the account shares, with the account's own tools, plugins and agents, and keeps the question as a conversation of the person's; no option gives it no tools and keeps nothing.",
    evidence: "docs/ai-providers/providers.md#providers",
    would_change: "An OpenCode option that answers one question with no tool, no plugin and no conversation kept, proven on every system as the other providers' is.",
};

const OPENCODE_NO_LIMITS: Support<LimitSource> = absent(
    AbsenceKind::NoSuchData,
    "The agent has no subscription window of its own: it runs on the model provider the operator chose.",
    "The agent exposes its own subscription limits.",
);

/// Hermes keeps the effort of a subagent's run and none of the session's own.
const HERMES_NO_EFFORT: CapabilityAbsence = CapabilityAbsence {
    reason: "Hermes writes the effort a session runs at into no record of it; only a subagent's row names one.",
    evidence: "hide-session/tests/fixtures/thread/reply/hermes-1.1.1/state.sql",
    would_change: "A Hermes session or message row names the effort it ran at.",
};

/// What Cursor's chat store keeps of a step besides an answer's text: its
/// kind alone, so its thread holds the requests and the answers.
/// Grok's update records name the model a prompt is sent to and no effort;
/// its session summary names the effort it runs at now, which no reply
/// proves.
const GROK_EFFORT_IN_SUMMARY_ONLY: CapabilityAbsence = CapabilityAbsence {
    reason: "Grok's update records name the model a prompt is sent to (`_meta.modelId`) and no effort; only its session summary names the effort, which no reply proves.",
    evidence: "hide-session/tests/fixtures/thread/reply/grok-1.0.106/updates.jsonl",
    would_change: "A Grok update record names the effort a turn or a reply ran at.",
};

/// agy names the effort only inside its model's name.
const ANTIGRAVITY_EFFORT_IN_MODEL: CapabilityAbsence = CapabilityAbsence {
    reason: "agy's response names its model with the effort in the name (`gemini-4-neon-medium`) and no effort of its own.",
    evidence: "hide-session/tests/fixtures/thread/reply/antigravity-1.5.27/transcript_full.jsonl",
    would_change: "An agy response step names the effort it ran at apart from its model.",
};

/// Cursor's chat store is read for its steps' kinds only.
const CURSOR_NO_CHOICE: CapabilityAbsence = CapabilityAbsence {
    reason: "Cursor is retired and its reader is kept for old sessions; its chat store is read for steps and their kinds, never for the model or effort a reply ran with.",
    evidence: "hide-session/tests/fixtures/thread/cursor-2026.10.01/login.json",
    would_change: "Cursor is supported again and its chat store names the model a reply ran with.",
};

const CURSOR_STEP_KIND_ONLY: CapabilityAbsence = CapabilityAbsence {
    reason: "Cursor's chat store keeps a tool step's and a thought's kind and none of its input, output, image or change.",
    evidence: "hide-session/tests/fixtures/thread/cursor-2026.10.01/login.json",
    would_change: "Cursor records a tool step's call and result in its chat store, or a pinned Cursor build writes them elsewhere.",
};

/// An agent Hide never rings has no screen to declare, for the one reason
/// `absence` gives.
const fn no_scenes(absence: CapabilityAbsence) -> scene::SceneDeclaration {
    let none: Capability<scene::SceneCase> = Support::Unsupported(absence);
    scene::SceneDeclaration {
        rest: none,
        rest_draft: none,
        working: none,
        interrupted: none,
        session_picker: none,
        model_picker: none,
        popup: none,
        tool_approval: none,
        question: none,
        plan_approval: none,
        trust_dialog: none,
        hooks_review: none,
        first_run: none,
        update_notice: none,
    }
}

use usage::{
    AbsenceKind, Attribution, AttributionFrom, CostBasis, LimitDeclaration, LimitSource, ModelFrom,
    Support, TokenSource, UsageDeclaration, absent, not_built,
};

// Each agent's update routes, read from its vendor's documentation
// (docs/agent-hooks.md, Updating an agent that is too old). A command the
// vendor does not document is never written here: a package the vendor
// names for a package manager is updated with that manager's own command for
// it, and a way of installing no route covers gets the install page.

const CLAUDE_UPDATES: &[UpdateRoute] = &[
    // "the native installer manages the launcher at `~/.local/bin/claude` as
    // a symlink into `~/.local/share/claude/versions/`"; on Windows it
    // "places `claude` at `%USERPROFILE%\.local\bin\claude.exe`".
    UpdateRoute {
        method: InstallMethod::Installer(&[
            ".local/share/claude/versions",
            ".local/bin/claude.exe",
        ]),
        systems: Systems::Every,
        command: "claude update",
        source: "https://code.claude.com/docs/en/setup https://code.claude.com/docs/en/troubleshoot-install",
    },
    // "Run `brew upgrade claude-code` or `brew upgrade claude-code@latest`,
    // depending on which cask you installed".
    UpdateRoute {
        method: InstallMethod::Homebrew("claude-code"),
        systems: Systems::MacOsAndLinux,
        command: "brew upgrade claude-code",
        source: "https://code.claude.com/docs/en/setup",
    },
    UpdateRoute {
        method: InstallMethod::Homebrew("claude-code@latest"),
        systems: Systems::MacOsAndLinux,
        command: "brew upgrade claude-code@latest",
        source: "https://code.claude.com/docs/en/setup",
    },
    // "Run `winget upgrade Anthropic.ClaudeCode` periodically".
    UpdateRoute {
        method: InstallMethod::WinGet("Anthropic.ClaudeCode"),
        systems: Systems::Windows,
        command: "winget upgrade Anthropic.ClaudeCode",
        source: "https://code.claude.com/docs/en/setup",
    },
    // "To upgrade an npm installation, run `npm install -g
    // @anthropic-ai/claude-code@latest`. Avoid `npm update -g`".
    UpdateRoute {
        method: InstallMethod::Npm("@anthropic-ai/claude-code"),
        systems: Systems::Every,
        command: "npm install -g @anthropic-ai/claude-code@latest",
        source: "https://code.claude.com/docs/en/setup",
    },
];

const CODEX_UPDATES: &[UpdateRoute] = &[
    // "Update Codex" gives the standalone installer again; it links
    // `~/.local/bin/codex` into `~/.codex/packages/standalone/current`.
    // Windows has no documented update, so its standalone copy gets the page.
    UpdateRoute {
        method: InstallMethod::Installer(&[".codex/packages/standalone"]),
        systems: Systems::MacOsAndLinux,
        command: "curl -fsSL https://chatgpt.com/codex/install.sh | sh",
        source: "https://learn.chatgpt.com/docs/codex/cli https://chatgpt.com/codex/install.sh",
    },
    // The README's install line, which installs the newest release.
    UpdateRoute {
        method: InstallMethod::Npm("@openai/codex"),
        systems: Systems::Every,
        command: "npm install -g @openai/codex",
        source: "https://github.com/openai/codex#installing-and-running-codex-cli",
    },
    // The README installs the `codex` cask; Homebrew upgrades a cask so.
    UpdateRoute {
        method: InstallMethod::Homebrew("codex"),
        systems: Systems::MacOsAndLinux,
        command: "brew upgrade --cask codex",
        source: "https://github.com/openai/codex#installing-and-running-codex-cli https://docs.brew.sh/Manpage#upgrade-options-installed_formulainstalled_cask-",
    },
];

const GROK_UPDATES: &[UpdateRoute] = &[
    // The install script links `~/.grok/bin/grok` into `~/.grok/downloads`
    // on macOS and Linux and writes `%USERPROFILE%\.grok\bin\grok.exe` on
    // Windows; "`grok update` | Check for updates or install a specific
    // version".
    UpdateRoute {
        method: InstallMethod::Installer(&[".grok/downloads", ".grok/bin/grok.exe"]),
        systems: Systems::Every,
        command: "grok update",
        source: "https://docs.x.ai/build/cli/reference https://x.ai/cli/install.sh https://x.ai/cli/install.ps1",
    },
    // "Use `npm install -g @xai-official/grok` as an alternative".
    UpdateRoute {
        method: InstallMethod::Npm("@xai-official/grok"),
        systems: Systems::Every,
        command: "npm install -g @xai-official/grok",
        source: "https://docs.x.ai/build/enterprise",
    },
];

const PI_UPDATES: &[UpdateRoute] = &[
    // The installer writes its launcher to `~/.pi/agent/bin/pi` and links
    // it from a folder on `PATH`; "The installer pins all dependencies and
    // updates Pi with `pi update`."
    UpdateRoute {
        method: InstallMethod::Installer(&[".pi/agent/bin"]),
        systems: Systems::MacOsAndLinux,
        command: "pi update",
        source: "https://pi.dev/docs/quickstart https://pi.dev/install.sh",
    },
    // The README's npm line (Windows' installer installs with npm too).
    UpdateRoute {
        method: InstallMethod::Npm("@earendil-works/pi-coding-agent"),
        systems: Systems::Every,
        command: "npm install -g --ignore-scripts @earendil-works/pi-coding-agent",
        source: "https://github.com/earendil-works/pi#installation",
    },
    UpdateRoute {
        method: InstallMethod::Bun("@earendil-works/pi-coding-agent"),
        systems: Systems::Every,
        command: "bun add -g --ignore-scripts @earendil-works/pi-coding-agent",
        source: "https://pi.dev/",
    },
];

const OMP_UPDATES: &[UpdateRoute] = &[
    // The install script writes `~/.local/bin/omp`, and on Windows
    // `%LOCALAPPDATA%\omp\omp.exe`; "`omp update [flags]` Installs the
    // current channel's update."
    UpdateRoute {
        method: InstallMethod::Installer(&[".local/bin/omp", "AppData/Local/omp/omp.exe"]),
        systems: Systems::Every,
        command: "omp update",
        source: "https://omp.sh/docs/cli https://omp.sh/install https://omp.sh/install.ps1",
    },
    // The README's "Bun (recommended)" line.
    UpdateRoute {
        method: InstallMethod::Bun("@oh-my-pi/pi-coding-agent"),
        systems: Systems::Every,
        command: "bun install -g @oh-my-pi/pi-coding-agent",
        source: "https://github.com/can1357/oh-my-pi#installation",
    },
    // The README installs `can1357/tap/omp`; Homebrew upgrades it so.
    UpdateRoute {
        method: InstallMethod::Homebrew("omp"),
        systems: Systems::MacOsAndLinux,
        command: "brew upgrade can1357/tap/omp",
        source: "https://github.com/can1357/oh-my-pi#installation https://docs.brew.sh/Manpage#upgrade-options-installed_formulainstalled_cask-",
    },
];

// "Default binary location: `~/.local/bin/agy`", and on Windows the user's
// `AppData\Local\agy\bin` under the home folder: the documented page has
// no update command, so the update is its install command, which installs
// the newest release.
/// The variable that turns agy's own update check off, as a name and the
/// value agy reads. agy honours only the exact value `true`: with `1`,
/// `TRUE` or `yes` (agy 1.5.27, measured 2026-12-10) a run still starts
/// `agy --bg-updater`, which on Windows starts a console program from a
/// process without a console, and Windows opens a terminal window for it.
/// Every agy child Hide starts in the background (`hide_ai`'s Antigravity
/// backend) and the journey's private home set it.
pub const ANTIGRAVITY_UPDATE_OFF: (&str, &str) = ("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
const ANTIGRAVITY_INSTALL: &str = "https://antigravity.google/docs/getting-started?tab=cli";
const ANTIGRAVITY_UPDATES: &[UpdateRoute] = &[
    UpdateRoute {
        method: InstallMethod::Installer(&[".local/bin/agy"]),
        systems: Systems::MacOsAndLinux,
        command: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
        source: ANTIGRAVITY_INSTALL,
    },
    UpdateRoute {
        method: InstallMethod::Installer(&["AppData/Local/agy/bin/agy.exe"]),
        systems: Systems::Windows,
        command: "irm https://antigravity.google/cli/install.ps1 | iex",
        source: ANTIGRAVITY_INSTALL,
    },
];

const HERMES_INSTALL: &str =
    "https://hermes-agent.nousresearch.com/docs/getting-started/installation";
const HERMES_UPDATES: &[UpdateRoute] = &[
    // The install script writes its launcher to `~/.local/bin/hermes`, and on
    // Windows to `%LOCALAPPDATA%\hermes\bin\hermes.exe`; "`hermes update`" is
    // its one documented update.
    UpdateRoute {
        method: InstallMethod::Installer(&[
            ".local/bin/hermes",
            "AppData/Local/hermes/bin/hermes.exe",
        ]),
        systems: Systems::Every,
        command: "hermes update",
        source: HERMES_INSTALL,
    },
];

const GJC_INSTALL: &str = "https://github.com/Yeachan-Heo/gajae-code/blob/main/docs/install.md";
const GJC_UPDATES: &[UpdateRoute] = &[
    // The installer writes `~/.local/bin/gjc`, and on Windows
    // `%LOCALAPPDATA%\gjc\gjc.exe`; "Standalone binary or former Bun/npm
    // install on a supported platform → `gjc update` installs the matching
    // GitHub release".
    UpdateRoute {
        method: InstallMethod::Installer(&[".local/bin/gjc", "AppData/Local/gjc/gjc.exe"]),
        systems: Systems::Every,
        command: "gjc update",
        source: GJC_INSTALL,
    },
    UpdateRoute {
        method: InstallMethod::Npm("gajae-code"),
        systems: Systems::Every,
        command: "gjc update",
        source: GJC_INSTALL,
    },
    UpdateRoute {
        method: InstallMethod::Bun("gajae-code"),
        systems: Systems::Every,
        command: "gjc update",
        source: GJC_INSTALL,
    },
];

/// Hide AI's calls are proven read-only, and no such run of gjc is.
const GJC_NO_READ_ONLY_RUN: CapabilityAbsence = CapabilityAbsence {
    reason: "Hide AI takes only a call proven to write nothing and keep nothing on every system; gjc's one-question run (`-p --no-tools --no-session`) still starts its background broker, which outlives the call, and loads the account's extensions.",
    evidence: "docs/ai-providers/providers.md#providers",
    would_change: "A gjc run that answers one question with no tool, no extension and no process left, proven on every system as the other providers' is.",
};

const GJC_NO_LIMITS: Support<LimitSource> = absent(
    AbsenceKind::NoSuchData,
    "The agent has no subscription window of its own: it runs on the model provider the operator chose.",
    "The agent exposes its own subscription limits.",
);

/// The supported order is also the stable Settings order, the three most used
/// first (operator, 2026-12-30).
pub const ADAPTERS: &[AgentAdapter] = &[
    AgentAdapter {
        key: AgentId::ClaudeCode,
        fake_home: journey::FakeHome::Proven {
            key_env: "ANTHROPIC_API_KEY",
            auto_update: journey::AutoUpdate::Environment {
                name: "DISABLE_AUTOUPDATER",
                value: "1",
            },
            evidence: "https://code.claude.com/docs/en/settings-reference",
        },
        id: defs::CLAUDE_CODE.id,
        definition: &defs::CLAUDE_CODE,
        label: defs::CLAUDE_CODE.name,
        picker_label: "Claude",
        sidebar_label: Some("Claude"),
        aliases: defs::CLAUDE_CODE.aliases,
        executables: defs::CLAUDE_CODE.executables,
        minimum: Some(MinimumVersion {
            version: "2.1.278",
            evidence: "docs/agent-hooks.md#the-oldest-version-of-each-agent",
        }),
        skill_location: SkillLocation::Claude,
        skill_also_reads: &[],
        hook: HookInstall::Runtime(HookDialect::ClaudeCode),
        guidance: Support::Supported(ContextRoute::NativeHook(HookDialect::ClaudeCode)),
        engine_kind: "claude",
        ai: Support::Supported(AiProvider { id: "claude" }),
        default_on: true,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::ClaudeCode,
            context: true,
        }),
        guard: Some(HookDialect::ClaudeCode),
        subagent_counts: Some(HookDialect::ClaudeCode),
        memory: Support::Supported(ContextRoute::NativeHook(HookDialect::ClaudeCode)),
        bell: Some(Bell {
            covered_unseen: false,
            names_inbox: false,
            echoes_glyph: true,
            chrome: &['⏺', '⎿'],
        }),
        scenes: scene_declarations::CLAUDE_CODE,
        turn_end_letters: None,
        tool_letters: None,
        session: Some(SessionFormat::Claude),
        conversation: Some(SessionFormat::Claude),
        titles: Support::Supported(SessionFormat::Claude),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Claude,
            absent: &[],
        }),
        composer: Support::Supported(Composer {
            region: Region::BetweenRules,
            marker: &["❯"],
            under: None,
            // A suggestion such as `Try "…"` or the next prompt it predicts,
            // which changes from screen to screen, always dim.
            empty: &[Placeholder {
                text: "",
                style: Style::Dim,
                cut: Cut::Never,
                suggests: true,
            }],
            // Claude Code counts a paste's line breaks: twelve lines show `+11
            // lines` (`tests/fixtures/composer/claude-3-pasted.ansi`).
            pasted: Some(PasteMark {
                words: "[Pasted text #{n} +{count} lines]",
                count: LineCount::Breaks,
            }),
            unmarked_suggestion: false,
            pickers_measured: true,
        }),
        // Claude Code's messaging socket is not a rung: Claude Code holds a
        // message for a session that bypasses permission prompts unless its
        // sender attests a matching permission mode (2.1.302 in the agent
        // journey, 2026-11-01), and a session Hide starts with full access
        // does, so the letter waited for review instead of running.
        input: &[
            InputRung::AgentApi(AgentApi::LaunchPrompt),
            InputRung::Typed,
        ],
        start: Some(defs::CLAUDE_CODE.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: Support::Supported(LimitSource::ClaudeUsage),
                weekly: Support::Supported(LimitSource::ClaudeUsage),
                scoped: Support::Supported(LimitSource::ClaudeUsage),
                monthly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
            },
            tokens: Support::Supported(TokenSource::ClaudeTranscript),
            cost: Support::Supported(CostBasis::PublicTable),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://code.claude.com/docs/en/skills",
        install_url: "https://code.claude.com/docs/en/setup",
        updates: CLAUDE_UPDATES,
        logo_id: "claude-code",
    },
    AgentAdapter {
        key: AgentId::Codex,
        fake_home: journey::FakeHome::Proven {
            key_env: "JOURNEY_FAKE_KEY",
            auto_update: journey::AutoUpdate::Config {
                path: ".codex/config.toml",
                windows_path: None,
                key: "check_for_update_on_startup",
                value: "false",
            },
            evidence: "https://github.com/openai/codex/blob/rust-v0.163.0/codex-rs/core/config.schema.json",
        },
        id: defs::CODEX.id,
        definition: &defs::CODEX,
        label: defs::CODEX.name,
        picker_label: "Codex",
        sidebar_label: Some("Codex"),
        aliases: defs::CODEX.aliases,
        executables: defs::CODEX.executables,
        minimum: Some(MinimumVersion {
            version: "0.155.1",
            evidence: "docs/agent-hooks.md#the-oldest-version-of-each-agent",
        }),
        skill_location: SkillLocation::Shared,
        skill_also_reads: &[],
        hook: HookInstall::Runtime(HookDialect::Codex),
        guidance: Support::Supported(ContextRoute::NativeHook(HookDialect::Codex)),
        engine_kind: "codex",
        ai: Support::Supported(AiProvider { id: "codex" }),
        default_on: true,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::Codex,
            context: true,
        }),
        guard: Some(HookDialect::Codex),
        subagent_counts: Some(HookDialect::Codex),
        memory: Support::Supported(ContextRoute::NativeHook(HookDialect::Codex)),
        bell: Some(Bell {
            covered_unseen: false,
            names_inbox: true,
            echoes_glyph: true,
            chrome: &['•', '└', '├', '│'],
        }),
        scenes: scene_declarations::CODEX,
        turn_end_letters: None,
        tool_letters: None,
        session: Some(SessionFormat::Codex),
        conversation: Some(SessionFormat::Codex),
        titles: Support::Supported(SessionFormat::Codex),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Codex,
            absent: &[],
        }),
        composer: Support::Supported(Composer {
            region: Region::ToBlank,
            marker: &["›"],
            under: None,
            empty: &[Placeholder {
                text: "Ask Codex to do anything",
                style: Style::Dim,
                cut: Cut::AtEdge,
                suggests: false,
            }],
            // Codex shows a paste as its text.
            pasted: None,
            unmarked_suggestion: false,
            pickers_measured: true,
        }),
        input: &[
            InputRung::AgentApi(AgentApi::LaunchPrompt),
            InputRung::Typed,
        ],
        start: Some(defs::CODEX.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: Support::Supported(LimitSource::CodexUsage),
                weekly: Support::Supported(LimitSource::CodexUsage),
                scoped: not_built(5),
                monthly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
            },
            tokens: Support::Supported(TokenSource::CodexRollout),
            cost: Support::Supported(CostBasis::PublicTable),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://learn.chatgpt.com/docs/build-skills",
        install_url: "https://learn.chatgpt.com/docs/codex/cli",
        updates: CODEX_UPDATES,
        logo_id: "codex",
    },
    AgentAdapter {
        key: AgentId::Antigravity,
        fake_home: journey::FakeHome::Exception {
            auto_update: Some(journey::AutoUpdate::Environment {
                name: ANTIGRAVITY_UPDATE_OFF.0,
                value: ANTIGRAVITY_UPDATE_OFF.1,
            }),
            reason: "The API-key environment has not been proven.",
        },
        id: defs::ANTIGRAVITY.id,
        definition: &defs::ANTIGRAVITY,
        label: defs::ANTIGRAVITY.name,
        picker_label: "Antigravity",
        sidebar_label: Some("Antigravity"),
        aliases: defs::ANTIGRAVITY.aliases,
        executables: defs::ANTIGRAVITY.executables,
        minimum: Some(MinimumVersion {
            // The Windows guard was proven on 1.4.2; 1.4.0 on macOS only.
            version: "1.4.2",
            evidence: "docs/agent-hooks.md#the-oldest-version-of-each-agent",
        }),
        skill_location: SkillLocation::Antigravity,
        skill_also_reads: &[],
        hook: HookInstall::Guidance(GuidanceDialect::Antigravity),
        guidance: Support::Supported(ContextRoute::GuidanceHook(GuidanceDialect::Antigravity)),
        engine_kind: "agy",
        ai: Support::Supported(AiProvider { id: "antigravity" }),
        // On by default like Claude Code and Codex: the operator's amendment
        // to PRD antigravity-first-class B1/D-14 (2026-10-16).
        default_on: true,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::Antigravity,
            context: true,
        }),
        guard: Some(HookDialect::Antigravity),
        subagent_counts: Some(HookDialect::Antigravity),
        memory: Support::Supported(ContextRoute::GuidanceHook(GuidanceDialect::Antigravity)),
        // Rung only at rest, and only once the screen read right before the
        // bell shows agy's empty prompt: its composer between the rules with
        // nothing but its mode hint, and nothing under it but its status
        // line. Every question, picker and dialog agy draws either replaces
        // the rules (the folder-trust question, the first start) or is drawn
        // under the composer (a permission or ask question, `/resume`,
        // `/model`), so none reads as that prompt (`docs/delivery.md`, Safe
        // intake and manual fallback; with-hide/hide#2580). While it works,
        // letters reach it on a later model call of the turn, which its
        // `PreInvocation` hook runs before and Hide answers with the letters
        // due as an injected system message (`tool_letters`).
        bell: Some(Bell {
            covered_unseen: false,
            names_inbox: false,
            echoes_glyph: true,
            chrome: &['●', '⎿', '┃'],
        }),
        scenes: scene_declarations::ANTIGRAVITY,
        turn_end_letters: None,
        tool_letters: Some(HookDialect::Antigravity),
        session: Some(SessionFormat::Antigravity),
        conversation: Some(SessionFormat::Antigravity),
        titles: Support::Supported(SessionFormat::Antigravity),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Antigravity,
            absent: &[(ThreadPart::Effort, ANTIGRAVITY_EFFORT_IN_MODEL)],
        }),
        composer: Support::Supported(Composer {
            region: Region::BetweenRules,
            marker: &[">"],
            // Its status line, `? for shortcuts` and on its right the mode
            // and the model; a picker, the shortcuts list, a question or any
            // other row drawn there is not its empty prompt
            // (`tests/fixtures/composer/agy-1.5.11-*`).
            under: Some(&["? for shortcuts"]),
            // Its mode hint, such as `Auto mode: edits & safe commands
            // auto-approved (shift+tab to cycle)`, whose words change with
            // the mode, in palette grey; typed text and the paste mark are
            // drawn in the default colour.
            empty: &[Placeholder {
                text: "",
                style: Style::Palette(8),
                cut: Cut::Never,
                suggests: false,
            }],
            // (`tests/fixtures/composer/agy-3-pasted.ansi`)
            pasted: Some(PasteMark {
                words: "[Pasted text #{n} +{count} lines]",
                count: LineCount::Lines,
            }),
            unmarked_suggestion: false,
            pickers_measured: false,
        }),
        // Typed, never launched: agy 1.5.19 runs an `-i` prompt behind its
        // folder trust question instead of holding it, so the conversation
        // starts before the folder is trusted and agy keeps no folder for it
        // (an empty `workspace_uris`, a hook payload with no `cwd`, and "no
        // active workspace" in its own prompt), which no answer later puts
        // back (measured 2026-11-29; agy 1.4.12 held it, 2026-11-01). Typed,
        // the first input waits on the trust question like every other
        // question on screen. Its running TUI is also a language server on a
        // loopback port that takes a message, but only with a token set by
        // a hidden start flag and a port read from its log: not declared.
        input: TYPED_ONLY,
        start: Some(defs::ANTIGRAVITY.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: Support::Supported(LimitSource::AntigravityUsage),
                weekly: Support::Supported(LimitSource::AntigravityUsage),
                scoped: Support::Supported(LimitSource::AntigravityUsage),
                monthly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
            },
            tokens: Support::Supported(TokenSource::AntigravityTranscript),
            cost: absent(
                AbsenceKind::NoSuchData,
                "Google publishes no price table for the agent's models.",
                "A public price table for the agent's models.",
            ),
            models: absent(
                AbsenceKind::NoSuchData,
                "The transcript does not name the model of a call.",
                "The agent records the model beside each call's tokens.",
            ),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://antigravity.google/docs/skills/",
        install_url: "https://antigravity.google/docs/install?tab=cli",
        updates: ANTIGRAVITY_UPDATES,
        logo_id: "antigravity",
    },
    AgentAdapter {
        key: AgentId::Grok,
        fake_home: journey::FakeHome::Proven {
            key_env: "JOURNEY_FAKE_KEY",
            auto_update: journey::AutoUpdate::Environment {
                name: "GROK_DISABLE_AUTOUPDATER",
                value: "1",
            },
            evidence: "https://docs.x.ai/build/settings/reference.md",
        },
        id: defs::GROK.id,
        definition: &defs::GROK,
        label: defs::GROK.name,
        picker_label: "Grok",
        sidebar_label: None,
        aliases: defs::GROK.aliases,
        executables: defs::GROK.executables,
        minimum: Some(MinimumVersion {
            // The journey ran on 1.0.52 on all three systems; 1.0.50 is a
            // reading of Grok's source, not a run.
            version: "1.0.52",
            evidence: "docs/agent-hooks.md#the-oldest-version-of-each-agent",
        }),
        skill_location: SkillLocation::Shared,
        skill_also_reads: &[SkillLocation::Claude],
        hook: HookInstall::Guidance(GuidanceDialect::Grok),
        guidance: Support::Unsupported(GROK_CONTEXT_ABSENCE),
        engine_kind: "grok",
        ai: Support::Supported(AiProvider { id: "grok" }),
        default_on: false,
        // The prompt hook records submission and recognizes a bell; its
        // output is discarded. Tool and turn-end hooks carry the letters.
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::Grok,
            context: false,
        }),
        guard: Some(HookDialect::Grok),
        subagent_counts: Some(HookDialect::Grok),
        memory: Support::Unsupported(GROK_CONTEXT_ABSENCE),
        bell: Some(Bell {
            covered_unseen: false,
            names_inbox: true,
            echoes_glyph: true,
            chrome: &['◆', '◈', '┃'],
        }),
        scenes: scene_declarations::GROK,
        turn_end_letters: Some(HookDialect::Grok),
        tool_letters: Some(HookDialect::Grok),
        session: Some(SessionFormat::Grok),
        conversation: Some(SessionFormat::Grok),
        titles: Support::Supported(SessionFormat::Grok),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Grok,
            absent: &[(ThreadPart::Effort, GROK_EFFORT_IN_SUMMARY_ONLY)],
        }),
        composer: Support::Supported(Composer {
            region: Region::Box {
                open: '╭',
                close: '╰',
                side: '│',
            },
            // `> ` on a console Grok takes for Windows' legacy one, which a
            // pane on Windows is (`glyphs::prompt_arrow`).
            marker: &["❯", ">"],
            under: None,
            // The next prompt Grok predicts after a turn, drawn as ghost text
            // in an empty composer (`ghost_text_style`, always italic); its
            // words change from screen to screen. Typed text and the grey
            // `[Pasted: …]` chip are never italic, so nothing merely faint
            // reads empty.
            empty: &[Placeholder {
                text: "",
                style: Style::Italic,
                cut: Cut::Never,
                suggests: true,
            }],
            // (`tests/fixtures/composer/grok-3-pasted.ansi`)
            pasted: Some(PasteMark {
                words: "[Pasted: {count} lines]",
                count: LineCount::Lines,
            }),
            unmarked_suggestion: false,
            pickers_measured: false,
        }),
        // Grok 1.0.70 holds `-- <prompt>` through its folder trust question,
        // and 1.0.52 shows none (measured 2026-11-02).
        input: &[
            InputRung::AgentApi(AgentApi::LaunchPrompt),
            InputRung::Typed,
        ],
        start: Some(defs::GROK.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                weekly: not_built(5),
                scoped: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                monthly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
            },
            tokens: Support::Supported(TokenSource::GrokUpdates),
            cost: Support::Supported(CostBasis::Recorded),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://docs.x.ai/build/features/skills-plugins-marketplaces",
        install_url: "https://github.com/xai-org/grok-build",
        updates: GROK_UPDATES,
        logo_id: "grok",
    },
    AgentAdapter {
        key: AgentId::Pi,
        fake_home: journey::FakeHome::Proven {
            key_env: "JOURNEY_FAKE_KEY",
            auto_update: journey::AutoUpdate::Environment {
                name: "PI_OFFLINE",
                value: "1",
            },
            evidence: "https://unpkg.com/@earendil-works/pi-coding-agent@1.0.4/docs/models.md",
        },
        id: defs::PI.id,
        definition: &defs::PI,
        label: defs::PI.name,
        picker_label: "Pi",
        sidebar_label: None,
        aliases: defs::PI.aliases,
        executables: defs::PI.executables,
        minimum: Some(MinimumVersion {
            version: "1.0.4",
            evidence: "hide-agent-hooks/tests/fixtures/pi-extension/pi-1.0.4.json",
        }),
        skill_location: SkillLocation::Shared,
        skill_also_reads: &[],
        hook: HookInstall::Plugin(PluginDialect::Pi),
        guidance: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Pi)),
        engine_kind: "pi",
        ai: Support::Supported(AiProvider { id: "pi" }),
        default_on: false,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::Pi,
            context: true,
        }),
        guard: Some(HookDialect::Pi),
        // Pi runs no subagents.
        subagent_counts: None,
        memory: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Pi)),
        // Rung at rest, once the screen read right before the bell shows its
        // empty prompt: its pickers, questions and dialogs stand in the
        // composer's place and read as text there, and a panel an extension
        // draws over the screen is reported as waiting for the person
        // (`docs/agent-hooks/pi-omp.md`).
        bell: Some(Bell {
            covered_unseen: true,
            names_inbox: true,
            echoes_glyph: false,
            chrome: &[],
        }),
        scenes: scene_declarations::PI,
        turn_end_letters: None,
        tool_letters: Some(HookDialect::Pi),
        session: Some(SessionFormat::Pi),
        conversation: Some(SessionFormat::Pi),
        titles: Support::Supported(SessionFormat::Pi),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Pi,
            absent: &[],
        }),
        composer: Support::Supported(Composer {
            region: Region::BetweenRules,
            // Pi draws no glyph of its own; a program built on it, which runs
            // in its place, may draw `❯`
            // (`tests/fixtures/composer/omo-5.1.193-0-empty.ansi`).
            marker: &["❯", ""],
            under: None,
            empty: &[],
            // (`tests/fixtures/composer/pi-3-pasted.ansi`)
            pasted: Some(PasteMark {
                words: "[paste #{n} +{count} lines]",
                count: LineCount::Lines,
            }),
            unmarked_suggestion: false,
            pickers_measured: true,
        }),
        // Pi 1.0.4 holds `-- <prompt>` through its folder trust question,
        // but reads one that starts with `@` as a file and exits when there
        // is none, `--` or not (measured 2026-11-02), so its brief is typed.
        input: TYPED_ONLY,
        start: Some(defs::PI.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                weekly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                scoped: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                monthly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
            },
            tokens: Support::Supported(TokenSource::PiSession),
            cost: Support::Supported(CostBasis::Recorded),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/skills.md",
        install_url: "https://pi.dev/",
        updates: PI_UPDATES,
        logo_id: "pi",
    },
    AgentAdapter {
        key: AgentId::Omp,
        fake_home: journey::FakeHome::Proven {
            key_env: "JOURNEY_FAKE_KEY",
            auto_update: journey::AutoUpdate::Config {
                path: ".omp/agent/config.yml",
                windows_path: None,
                key: "startup",
                value: "{\"checkUpdate\":false}",
            },
            evidence: "https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/coding-agent/src/main.ts",
        },
        id: defs::OMP.id,
        definition: &defs::OMP,
        label: defs::OMP.name,
        picker_label: "omp",
        sidebar_label: None,
        aliases: defs::OMP.aliases,
        executables: defs::OMP.executables,
        minimum: Some(MinimumVersion {
            version: "18.7.0",
            evidence: "hide-agent-hooks/tests/fixtures/pi-extension/omp-18.7.0.json",
        }),
        skill_location: SkillLocation::Shared,
        skill_also_reads: &[SkillLocation::Claude],
        hook: HookInstall::Plugin(PluginDialect::Omp),
        guidance: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Omp)),
        engine_kind: "omp",
        ai: Support::Supported(AiProvider { id: "omp" }),
        default_on: false,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::Omp,
            context: true,
        }),
        guard: Some(HookDialect::Omp),
        subagent_counts: Some(HookDialect::Omp),
        memory: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Omp)),
        // Rung at rest as Pi is: its pickers and dialogs replace the composer,
        // so no composer is read there (`docs/agent-hooks/pi-omp.md`).
        bell: Some(Bell {
            covered_unseen: true,
            names_inbox: true,
            echoes_glyph: false,
            chrome: &[],
        }),
        scenes: scene_declarations::OMP,
        turn_end_letters: None,
        tool_letters: Some(HookDialect::Omp),
        session: Some(SessionFormat::Omp),
        conversation: Some(SessionFormat::Omp),
        titles: Support::Supported(SessionFormat::Omp),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Omp,
            absent: &[],
        }),
        composer: Support::Supported(Composer {
            region: Region::Line,
            marker: &["╰─"],
            under: None,
            // The next prompt omp 19 predicts after a turn is ghost text in
            // its theme's `dim` colour with no SGR attribute, and a theme may
            // give typed text that colour, so a prediction holds text
            // (`tests/fixtures/composer/omp-19.2.1-predicted.ansi`).
            empty: &[Placeholder {
                text: "⇧⇥ to change thinking effort",
                style: Style::Any,
                cut: Cut::Never,
                suggests: false,
            }],
            // omp marks a paste with its number alone (`📄 #1`), which no count ties to the text.
            pasted: None,
            // Its prediction above has no pen of its own, so who wrote what
            // it holds cannot be told.
            unmarked_suggestion: true,
            pickers_measured: true,
        }),
        // omp 18.7.0 holds `-- <prompt>` through its first-run setup and its
        // update notice (measured 2026-11-02).
        input: &[
            InputRung::AgentApi(AgentApi::LaunchPrompt),
            InputRung::Typed,
        ],
        start: Some(defs::OMP.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                weekly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                scoped: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
                monthly: absent(
                    AbsenceKind::NoSuchData,
                    "The agent has no independent subscription window.",
                    "The agent exposes its own subscription limits.",
                ),
            },
            tokens: Support::Supported(TokenSource::OmpSession),
            cost: Support::Supported(CostBasis::Recorded),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://omp.sh/docs/skills",
        install_url: "https://omp.sh/docs/quickstart",
        updates: OMP_UPDATES,
        logo_id: "omp",
    },
    AgentAdapter {
        key: AgentId::Hermes,
        fake_home: journey::FakeHome::Exception {
            auto_update: Some(journey::AutoUpdate::Config {
                path: ".hermes/config.yaml",
                windows_path: Some("AppData/Local/hermes/config.yaml"),
                key: "updates",
                value: "{\"check\":false}",
            }),
            reason: "The key is a value of its settings file, which the process every conversation runs in reads; no start's environment carries it.",
        },
        id: defs::HERMES.id,
        definition: &defs::HERMES,
        label: defs::HERMES.name,
        picker_label: "Hermes",
        sidebar_label: None,
        aliases: defs::HERMES.aliases,
        executables: defs::HERMES.executables,
        minimum: Some(MinimumVersion {
            version: "0.23.4",
            evidence: "docs/agent-hooks.md#the-oldest-version-of-each-agent",
        }),
        skill_location: SkillLocation::Hermes,
        skill_also_reads: &[],
        hook: HookInstall::Plugin(PluginDialect::Hermes),
        guidance: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Hermes)),
        engine_kind: "hermes",
        ai: Support::Unsupported(HERMES_NO_READ_ONLY_RUN),
        default_on: false,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::Hermes,
            context: true,
        }),
        guard: Some(HookDialect::Hermes),
        subagent_counts: Some(HookDialect::Hermes),
        memory: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Hermes)),
        // Rung at rest, once the screen read right before the bell shows its
        // empty prompt by all four of its marks. Four panels take the keys
        // while that prompt stays on show, and only the screen tells them: a
        // panel's border stands above the prompt or the status line under it
        // is gone (`tests/fixtures/composer/scenes/hermes-1.1.1.json`), so
        // none covers it unseen.
        bell: Some(Bell {
            covered_unseen: false,
            names_inbox: true,
            echoes_glyph: true,
            chrome: &['─'],
        }),
        scenes: scene_declarations::HERMES,
        turn_end_letters: None,
        tool_letters: Some(HookDialect::Hermes),
        session: Some(SessionFormat::Hermes),
        conversation: Some(SessionFormat::Hermes),
        titles: Support::Supported(SessionFormat::Hermes),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Hermes,
            absent: &[(ThreadPart::Effort, HERMES_NO_EFFORT)],
        }),
        composer: Support::Supported(Composer {
            region: Region::AboveStatus {
                status: " ☤",
                covers: &['╰', '│'],
            },
            marker: &["❯"],
            under: None,
            // A hint whose words change with the session and the drafts it
            // keeps aside, always italic; typed text is upright.
            empty: &[Placeholder {
                text: "",
                style: Style::Italic,
                cut: Cut::Never,
                suggests: false,
            }],
            // It names a paste of many lines by a file it wrote it to, over
            // as many rows as the path takes, which no count ties to the text
            // (`tests/fixtures/composer/hermes-1.1.1-3-pasted.ansi`).
            pasted: None,
            unmarked_suggestion: false,
            pickers_measured: true,
        }),
        // Hermes 0.23.4 and 1.1.1 hold `--query=<prompt>` through the
        // questions they ask before the chat and send it once those are
        // answered (measured 2026-12-27).
        input: &[
            InputRung::AgentApi(AgentApi::LaunchPrompt),
            InputRung::Typed,
        ],
        start: Some(defs::HERMES.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: HERMES_NO_LIMITS,
                weekly: HERMES_NO_LIMITS,
                scoped: HERMES_NO_LIMITS,
                monthly: HERMES_NO_LIMITS,
            },
            tokens: Support::Supported(TokenSource::HermesHook),
            cost: absent(
                AbsenceKind::NoSuchData,
                "Hermes's hook gives no cost, and the price table lists models by one provider an agent, while Hermes goes through any, most often a router.",
                "Hermes gives a call's price with its hook, or the price table knows the routers and a call is priced by the provider it names.",
            ),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://hermes-agent.nousresearch.com/docs/user-guide/features/skills",
        install_url: "https://hermes-agent.nousresearch.com/docs/getting-started/installation",
        updates: HERMES_UPDATES,
        logo_id: "hermes",
    },
    AgentAdapter {
        key: AgentId::OpenCode,
        fake_home: journey::FakeHome::Proven {
            key_env: "JOURNEY_FAKE_KEY",
            auto_update: journey::AutoUpdate::Config {
                path: ".config/opencode/opencode.json",
                windows_path: None,
                key: "autoupdate",
                value: "false",
            },
            evidence: "https://opencode.ai/v2/docs/config/",
        },
        id: defs::OPENCODE.id,
        definition: &defs::OPENCODE,
        label: defs::OPENCODE.name,
        picker_label: "OpenCode",
        sidebar_label: None,
        aliases: defs::OPENCODE.aliases,
        executables: defs::OPENCODE.executables,
        minimum: Some(MinimumVersion {
            version: "2.1.0",
            evidence: "docs/adr/0076-opencode-2-alone.md",
        }),
        skill_location: SkillLocation::Shared,
        // Read of 2.6.7 on 2026-12-28, in its own request to the model.
        skill_also_reads: &[SkillLocation::Claude],
        hook: HookInstall::Plugin(PluginDialect::OpenCode),
        guidance: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::OpenCode)),
        engine_kind: "opencode",
        ai: Support::Unsupported(OPENCODE_NO_READ_ONLY_RUN),
        default_on: false,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::OpenCode,
            context: true,
        }),
        guard: Some(HookDialect::OpenCode),
        subagent_counts: Some(HookDialect::OpenCode),
        memory: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::OpenCode)),
        // Rung at rest, once the screen read right before the bell shows its
        // empty prompt and the plugin's terminal half said that nothing
        // stands over it: sixteen windows leave that prompt on show under
        // them, in no colour of the terminal's own
        // (`docs/agent-hooks/opencode.md`, What covers the prompt).
        bell: Some(Bell {
            covered_unseen: true,
            names_inbox: true,
            echoes_glyph: false,
            chrome: &['┃'],
        }),
        scenes: scene_declarations::OPENCODE,
        turn_end_letters: None,
        tool_letters: Some(HookDialect::OpenCode),
        session: Some(SessionFormat::OpenCode),
        conversation: Some(SessionFormat::OpenCode),
        titles: Support::Supported(SessionFormat::OpenCode),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::OpenCode,
            absent: &[],
        }),
        composer: Support::Supported(Composer {
            // The last line inside the bar is the agent and the model, never
            // input; it says `Shell` alone while Enter runs a command.
            region: Region::Bar {
                side: '┃',
                close: '╹',
                elsewhere: "Shell",
            },
            marker: &[],
            under: None,
            // Its hint, on the start screen alone, in a colour of the theme.
            empty: &[Placeholder {
                text: "Ask anything…",
                style: Style::Any,
                cut: Cut::Never,
                suggests: false,
            }],
            // (`tests/fixtures/composer/opencode-2.6.7-3-pasted.ansi`)
            pasted: Some(PasteMark {
                words: "[Pasted ~{count} lines]",
                count: LineCount::Lines,
            }),
            unmarked_suggestion: false,
            // Its pickers do leave the empty prompt on show; the plugin says
            // that the agent waits meanwhile, and no composer is read then.
            pickers_measured: true,
        }),
        // OpenCode 2.1.0 and 2.6.7 hold `--prompt=<prompt>` until their models
        // are there and send it as typed (measured 2026-12-28); one typed
        // after the start is lost under the notice of a new version.
        input: &[
            InputRung::AgentApi(AgentApi::LaunchPrompt),
            InputRung::Typed,
        ],
        start: Some(defs::OPENCODE.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: OPENCODE_NO_LIMITS,
                weekly: OPENCODE_NO_LIMITS,
                scoped: OPENCODE_NO_LIMITS,
                monthly: OPENCODE_NO_LIMITS,
            },
            tokens: Support::Supported(TokenSource::OpenCodeMessages),
            cost: Support::Supported(CostBasis::Recorded),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://opencode.ai/v2/docs/skills/",
        install_url: "https://opencode.ai/v2/docs/",
        updates: OPENCODE_UPDATES,
        logo_id: "opencode",
    },
    AgentAdapter {
        key: AgentId::Gjc,
        fake_home: journey::FakeHome::Proven {
            key_env: "JOURNEY_FAKE_KEY",
            auto_update: journey::AutoUpdate::Config {
                path: ".gjc/agent/config.yml",
                windows_path: None,
                key: "startup",
                value: "{\"checkUpdate\":false}",
            },
            evidence: "https://github.com/Yeachan-Heo/gajae-code/blob/v0.24.1/packages/coding-agent/src/config/settings-schema.ts",
        },
        id: defs::GJC.id,
        definition: &defs::GJC,
        label: defs::GJC.name,
        picker_label: "Gajae-Code",
        sidebar_label: None,
        aliases: defs::GJC.aliases,
        executables: defs::GJC.executables,
        minimum: Some(MinimumVersion {
            version: "0.24.1",
            evidence: "docs/agent-hooks.md#the-oldest-version-of-each-agent",
        }),
        skill_location: SkillLocation::Gjc,
        skill_also_reads: &[],
        hook: HookInstall::Plugin(PluginDialect::Gjc),
        guidance: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Gjc)),
        engine_kind: "gjc",
        ai: Support::Unsupported(GJC_NO_READ_ONLY_RUN),
        default_on: false,
        prompt_hook: Some(PromptHook {
            dialect: HookDialect::Gjc,
            context: true,
        }),
        guard: Some(HookDialect::Gjc),
        subagent_counts: Some(HookDialect::Gjc),
        memory: Support::Supported(ContextRoute::PluginPrompt(PluginDialect::Gjc)),
        // Rung at rest: its pickers and questions stand in the composer's
        // place, and every panel of its own or of an extension's
        // (`ctx.ui.custom`) is drawn from the pane's bottom row up over the
        // whole width, so it covers the composer's bottom border and no
        // composer is read there (0.24.1, 2026-12-29).
        bell: Some(Bell {
            covered_unseen: false,
            names_inbox: true,
            echoes_glyph: false,
            chrome: &[],
        }),
        scenes: scene_declarations::GJC,
        turn_end_letters: None,
        tool_letters: Some(HookDialect::Gjc),
        session: Some(SessionFormat::Gjc),
        conversation: Some(SessionFormat::Gjc),
        titles: Support::Supported(SessionFormat::Gjc),
        thread: Support::Supported(ThreadReading {
            format: SessionFormat::Gjc,
            absent: &[],
        }),
        composer: Support::Supported(Composer {
            region: Region::Box {
                open: '╭',
                close: '╰',
                side: '│',
            },
            marker: &[">"],
            under: None,
            // Its keys follow the words and change with the turn. The line is
            // in the one faint colour of the theme, with no SGR attribute,
            // and typed text in the terminal's own colour.
            empty: &[Placeholder {
                text: "Type your message...",
                style: Style::OneColour,
                cut: Cut::Ellipsis,
                suggests: false,
            }],
            // (`tests/fixtures/composer/gjc-3-pasted.ansi`); a paste of up to
            // ten lines and over 1,000 characters is marked with its
            // characters (`[paste #1 1200 chars]`), which no count here ties.
            pasted: Some(PasteMark {
                words: "[paste #{n} +{count} lines]",
                count: LineCount::Parts,
            }),
            unmarked_suggestion: false,
            pickers_measured: true,
        }),
        // gjc 0.24.1 asks neither its language nor its onboarding question at
        // a start that carries `-- <prompt>` (measured 2026-12-29).
        input: &[
            InputRung::AgentApi(AgentApi::LaunchPrompt),
            InputRung::Typed,
        ],
        start: Some(defs::GJC.launch()),
        usage: UsageDeclaration {
            limits: LimitDeclaration {
                five_hour: GJC_NO_LIMITS,
                weekly: GJC_NO_LIMITS,
                scoped: GJC_NO_LIMITS,
                monthly: GJC_NO_LIMITS,
            },
            tokens: Support::Supported(TokenSource::GjcSession),
            cost: Support::Supported(CostBasis::Recorded),
            models: Support::Supported(ModelFrom::UsageRecord),
            attribution: Attribution {
                session: Support::Supported(AttributionFrom::UsageRecord),
                project: Support::Supported(AttributionFrom::UsageRecord),
            },
        },
        doc_url: "https://github.com/Yeachan-Heo/gajae-code/blob/main/docs/skills.md",
        install_url: "https://github.com/Yeachan-Heo/gajae-code#install",
        updates: GJC_UPDATES,
        logo_id: "gjc",
    },
];

/// "OpenCode 1 now offers the upgrade to OpenCode 2.0"; its option is in
/// `opencode upgrade --help` (1.19.6): "upgrade to OpenCode 2 and remove
/// OpenCode 1".
const OPENCODE_MAJOR: &str = "https://github.com/anomalyco/opencode/releases/tag/v1.19.6";
/// The page names no update beside `opencode upgrade`'s own help, so each way
/// of installing is run again.
const OPENCODE_INSTALL: &str = "https://opencode.ai/v2/docs/";
const OPENCODE_UPDATES: &[UpdateRoute] = &[
    // The package of OpenCode 1 alone.
    UpdateRoute {
        method: InstallMethod::Npm("opencode-ai"),
        systems: Systems::Every,
        command: "opencode upgrade --major",
        source: OPENCODE_MAJOR,
    },
    UpdateRoute {
        method: InstallMethod::Bun("opencode-ai"),
        systems: Systems::Every,
        command: "opencode upgrade --major",
        source: OPENCODE_MAJOR,
    },
    UpdateRoute {
        method: InstallMethod::Npm("@opencode/cli"),
        systems: Systems::Every,
        command: "npm install -g @opencode/cli",
        source: OPENCODE_INSTALL,
    },
    UpdateRoute {
        method: InstallMethod::Bun("@opencode/cli"),
        systems: Systems::Every,
        command: "bun install -g @opencode/cli",
        source: OPENCODE_INSTALL,
    },
    // Both versions' installers put the program here, and the one that installs
    // 2 is the update of either.
    UpdateRoute {
        method: InstallMethod::Installer(&[".opencode/bin/opencode"]),
        systems: Systems::MacOsAndLinux,
        command: "curl -fsSL https://opencode.ai/v2/install | bash",
        source: OPENCODE_INSTALL,
    },
    UpdateRoute {
        method: InstallMethod::Homebrew("opencode-v2"),
        systems: Systems::MacOsAndLinux,
        command: "brew upgrade anomalyco/tap/opencode-v2",
        source: "https://opencode.ai/v2/docs/ https://docs.brew.sh/Manpage#upgrade-options-installed_formulainstalled_cask-",
    },
    // Homebrew's own formula, which installs 2 since 2.5.1.
    UpdateRoute {
        method: InstallMethod::Homebrew("opencode"),
        systems: Systems::MacOsAndLinux,
        command: "brew upgrade opencode",
        source: "https://formulae.brew.sh/formula/opencode https://docs.brew.sh/Manpage#upgrade-options-installed_formulainstalled_cask-",
    },
];

/// Historical descriptor retained for stored Cursor conversations and retirement only.
/// Active support and installation always iterate `ADAPTERS`.
pub(super) const RETIRED_CURSOR: AgentAdapter = AgentAdapter {
    key: AgentId::Cursor,
    fake_home: journey::FakeHome::Exception {
        auto_update: None,
        reason: "The API-key environment and auto-update policy have not been proven.",
    },
    id: defs::CURSOR.id,
    definition: &defs::CURSOR,
    label: defs::CURSOR.name,
    picker_label: "Cursor",
    sidebar_label: None,
    aliases: defs::CURSOR.aliases,
    executables: defs::CURSOR.executables,
    minimum: None,
    skill_location: SkillLocation::Shared,
    skill_also_reads: &[],
    hook: HookInstall::None,
    guidance: Support::Unsupported(RETIRED_CONTEXT_ABSENCE),
    engine_kind: "cursor",
    ai: Support::Unsupported(RETIRED_CONTEXT_ABSENCE),
    default_on: false,
    prompt_hook: None,
    guard: None,
    subagent_counts: None,
    memory: Support::Unsupported(RETIRED_CONTEXT_ABSENCE),
    bell: None,
    scenes: no_scenes(RETIRED_CONTEXT_ABSENCE),
    turn_end_letters: None,
    tool_letters: None,
    session: Some(SessionFormat::Cursor),
    conversation: Some(SessionFormat::Cursor),
    titles: Support::Unsupported(RETIRED_CONTEXT_ABSENCE),
    thread: Support::Supported(ThreadReading {
        format: SessionFormat::Cursor,
        absent: &[
            (ThreadPart::Image, CURSOR_STEP_KIND_ONLY),
            (ThreadPart::FileChange, CURSOR_STEP_KIND_ONLY),
            (ThreadPart::CommandOutput, CURSOR_STEP_KIND_ONLY),
            (ThreadPart::Model, CURSOR_NO_CHOICE),
            (ThreadPart::Effort, CURSOR_NO_CHOICE),
        ],
    }),
    composer: Support::Unsupported(RETIRED_CONTEXT_ABSENCE),
    input: TYPED_ONLY,
    start: None,
    usage: UsageDeclaration {
        limits: LimitDeclaration {
            five_hour: absent(
                AbsenceKind::Excluded,
                "Reading limits requires credentials outside the supported usage boundary.",
                "An official delegated usage reader becomes available.",
            ),
            weekly: absent(
                AbsenceKind::Excluded,
                "Reading limits requires credentials outside the supported usage boundary.",
                "An official delegated usage reader becomes available.",
            ),
            scoped: absent(
                AbsenceKind::Excluded,
                "Reading limits requires credentials outside the supported usage boundary.",
                "An official delegated usage reader becomes available.",
            ),
            monthly: absent(
                AbsenceKind::Excluded,
                "Reading limits requires credentials outside the supported usage boundary.",
                "An official delegated usage reader becomes available.",
            ),
        },
        tokens: absent(
            AbsenceKind::NoSuchData,
            "No supported local usage record is available.",
            "The agent provides a documented local usage record.",
        ),
        cost: absent(
            AbsenceKind::NoSuchData,
            "No supported local usage record is available.",
            "The agent provides a documented local usage record.",
        ),
        models: absent(
            AbsenceKind::NoSuchData,
            "No supported local usage record is available.",
            "The agent provides a documented local usage record.",
        ),
        attribution: Attribution {
            session: absent(
                AbsenceKind::NoSuchData,
                "No supported local usage record is available.",
                "The agent provides a documented local usage record.",
            ),
            project: absent(
                AbsenceKind::NoSuchData,
                "No supported local usage record is available.",
                "The agent provides a documented local usage record.",
            ),
        },
    },
    doc_url: "https://cursor.com/docs/context/skills",
    install_url: "https://cursor.com/docs/cli/installation",
    updates: &[],
    logo_id: "cursor",
};
