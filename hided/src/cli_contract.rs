//! The contract of the commands other tools call (`hide agent`, `ps`,
//! `request`, `inbox`, `watch`, `mission`, `task`, `automation`, `device`, `phone`, `pane`,
//! `bot`, `skill`, `mcp`, `checkout purpose`, `checkout remove`, `browser`, `file`, `diff`,
//! `view`, `links`, `session`, `memory`): each command's words, arguments and options, where its
//! answer sits in the line it prints, and the JSON Schema of that answer. The answers of
//! `browser`, `file`, `diff`, `view`, `links`, `session` (but `fold-ask`) and `memory` are not
//! in it yet: their commands do not share one shape (`docs/delivery/commands.md`).
//!
//! The table below is what the CLI admits: a verb or a flag of these topics
//! that the table does not name is refused before any parser reads it
//! (`admit`), so a command or option cannot reach a caller without reaching
//! the contract, and the tests below hold each parser to what the table says
//! it takes. The answer schemas come from the core's answer types
//! (`hide_core::delivery::answer`). `hide contract --json` prints the
//! document and `hide version --json` its digest, and `contracts/hide-cli.json`
//! is the committed copy a review sees change.

use hide_core::delivery::BODY_LIMIT;
use hide_shell::retired;
use serde_json::{Map, Value, json};

/// The document's own format; a caller that reads another refuses it.
pub const FORMAT: u32 = 2;

/// The `hide device` verbs one Hide runs on another machine's account while
/// they pair or connect, over SSH or `wsl.exe`. The CLI admits them and the
/// document marks them `hidden`: no person types them, `hide --help` does
/// not list them, and a calling tool does not offer them.
pub const BETWEEN_HIDES: &[&str] = &["look-ssh", "accept-ssh", "projects-ssh", "carry"];

/// Whether the document marks `spec` hidden: [`BETWEEN_HIDES`].
fn hidden(spec: &Spec) -> bool {
    matches!(spec.words, ["device", verb] if BETWEEN_HIDES.contains(verb))
}

/// What `hide wait pr|branch|mission|memory|run` can refuse (PRD core-wait
/// B10, B12, B14, B15, B19; `wait_memory_unread` and `wait_run_invalid`,
/// mission-151).
const WAIT_REFUSALS: &[&str] = &[
    "wait_target_invalid",
    "wait_deadline_invalid",
    "wait_agent_full",
    "wait_full",
    "wait_unsupported",
    "wait_self",
    "wait_mission_unknown",
    "wait_project_unknown",
    "wait_memory_unread",
    "wait_memory_above_total",
    "wait_run_invalid",
    "wait_run_folder_unknown",
    "wait_agent_unregistered",
];

/// The topics whose every command is in the table.
const TOPICS: &[&str] = &[
    "agent",
    "ps",
    "letter",
    "inbox",
    "watch",
    "mission",
    "task",
    "todo",
    "wait",
    "automation",
    "device",
    "phone",
    "pane",
    "bot",
    "skill",
    "mcp",
    "browser",
    "file",
    "diff",
    "view",
    "links",
    "session",
    "memory",
    "thread",
    "app",
];

/// What a value must be for the command's parser to take it.
#[derive(Clone, Copy)]
pub enum Input {
    /// Non-empty, without control characters, not starting with `--`.
    Text,
    /// An id, name or intent: non-empty, at most 256 bytes, without control
    /// characters, not starting with `-`.
    Key,
    /// A native session id or session file path: non-empty, at most
    /// `hide_core::delivery::SESSION_LIMIT` bytes, without control
    /// characters, not starting with `-`.
    Session,
    /// A letter body: not blank, at most `BODY_LIMIT` bytes.
    Body,
    /// A git commit: 7 to 64 hexadecimal digits.
    Commit,
    /// Two decimal integers as `<passed>/<total>`.
    Ratio,
    /// A span of whole minutes or hours, `30m` or `2h`.
    Span,
    /// A wait's deadline: whole minutes, hours or days from 1h to 30d,
    /// `90m`, `2h` or `3d` (PRD core-wait D-07).
    Deadline,
    /// A watch approval: not blank, at most 256 bytes, without control
    /// characters.
    Approval,
    /// A decimal integer from 0 to 2^64 - 1.
    Unsigned,
    /// A change request: its number above 0, written bare, with a registered
    /// host's label (`#12`, `!12`) or as its address
    /// (`hide_core::written_change_request`).
    ChangeRequest,
    /// A JSON document of the shape the command names.
    Json,
    /// Text that may also carry line breaks (LF, CR) and tabs, and no other
    /// control character: what `hide pane send --paste` admits.
    PasteText,
    /// A pairing link another Hide shares (`hide://pair#...`, at most
    /// `hide_peer::limits::MAX_LINK_BYTES` bytes), or a key.
    LinkOrKey,
    /// A socket address, `ip:port`.
    Address,
    OneOf(&'static [&'static str]),
    /// An element of a browser page as a snapshot names it: `@N`, or
    /// `@<tag>:N` in a cross-origin frame.
    Ref,
    /// A point of a browser page as `<x>,<y>`, two decimal numbers.
    Point,
    /// A finite number, which may be negative or written with an exponent
    /// (`-1.5`, `1e3`).
    Number,
    /// A size in GB of 2^30 bytes: above 0 with at most two decimals, then
    /// `GB` (`4GB`, `1.5GB`), as a wait on free memory names it.
    Size,
    /// A run wait's `--every` or `--timeout`: whole seconds, minutes or
    /// hours within its bounds, `30s`, `5m` or `1h`
    /// (`hide_core::waits::RUN_FORM`).
    RunSpan,
    /// An issue's number above 0, bare or as `#7`.
    Issue,
    /// A decimal integer from 0 to 2^32 - 1.
    Unsigned32,
    /// Any one word, empty or with line breaks and other control characters;
    /// one that starts with `--` goes after the command's `--`.
    Any,
    /// Any one word but an empty one, line breaks included; one that starts
    /// with `--` goes after the command's `--`.
    Filled,
    /// A Project Memory card: its number, bare or as `m12`.
    Card,
    /// A Hide Bot thread: its number above 0, bare or as `#12`.
    Thread,
    /// A question that waits on the operator, as Hide names it to the bot:
    /// its thread and its item there, `#12:4`, and the message that brought
    /// the name, `#12:4:57`.
    Question,
    /// A span of whole minutes, hours or days, `30m`, `2h` or `3d`.
    Period,
    /// One word, which may start with `-`: a path or a branch name taken as
    /// written, so admit never reads it as an option.
    Word,
    /// Free text: one or more words to the end of the line, any of them
    /// starting with `--` included, joined by spaces. Only a command's last
    /// argument.
    Words,
    /// Either of two values (`up`, `down` or an `@ref`).
    Either(&'static Input, &'static Input),
}

impl Input {
    fn name(self) -> &'static str {
        match self {
            Text => "text",
            Key => "key",
            Session => "session",
            Body => "body",
            Commit => "commit",
            Ratio => "ratio",
            Span => "span",
            Deadline => "deadline",
            Approval => "approval",
            Unsigned => "unsigned",
            ChangeRequest => "change_request",
            Json => "json",
            PasteText => "paste_text",
            LinkOrKey => "link_or_key",
            Address => "address",
            OneOf(_) => "one_of",
            Ref => "ref",
            Point => "point",
            Number => "number",
            Size => "size",
            RunSpan => "run_span",
            Issue => "issue",
            Unsigned32 => "unsigned32",
            Any => "any",
            Filled => "filled",
            Card => "card",
            Thread => "thread",
            Question => "question",
            Period => "period",
            Word => "word",
            Words => "words",
            Either(..) => "either",
        }
    }

    /// Whether a word that starts with `--` can be this value: admit reads it
    /// as the argument, not as an unknown option.
    fn takes_dashes(self) -> bool {
        matches!(self, Word | Words)
    }
}

pub struct Arg {
    pub name: &'static str,
    pub value: Input,
    /// False for an argument the command takes without; one left out
    /// leaves out every argument after it.
    pub required: bool,
    /// The option that widens the value it admits, and to what.
    pub value_with: Option<(&'static str, Input)>,
}

pub struct Opt {
    pub name: &'static str,
    /// None for a switch.
    pub value: Option<Input>,
    /// How many words the value is: two for `--xy <x> <y>`, one for any
    /// other option with a value.
    pub values: usize,
    pub required: bool,
    /// Options this one is refused without.
    pub requires: &'static [&'static str],
    /// Options this one cannot be combined with.
    pub conflicts: &'static [&'static str],
    /// For an option given more than once, at most how many times.
    pub repeats: Option<usize>,
}

/// What the words after a command's `--` are.
#[derive(Clone, Copy)]
pub enum Rest {
    /// Passed through unread to what the command starts (an agent's own
    /// arguments, a server's command).
    Passed(&'static str),
    /// The command's own arguments, read as written: a value that starts
    /// with `--` goes after it (`hide browser type <display> -- --x`).
    Arguments,
}

impl Rest {
    fn text(self) -> &'static str {
        match self {
            Rest::Passed(text) => text,
            Rest::Arguments => {
                "the command's own arguments: after --, a word that starts with -- is an argument"
            }
        }
    }
}

pub struct Spec {
    /// The words after `hide`, mode flags such as `agent ask-human --clear` included.
    pub words: &'static [&'static str],
    /// Positional arguments, in order.
    pub arguments: &'static [Arg],
    /// When the last argument repeats, at most how many times.
    pub repeats: Option<usize>,
    /// Arguments and options of which the command needs at least one, its
    /// forms; empty when it needs none of them in particular.
    pub needs_one_of: &'static [&'static str],
    pub options: &'static [Opt],
    /// What the words after `--` are, if the command takes it.
    pub rest: Option<Rest>,
    /// The answer schemas (`answers`) the command can return.
    pub answers: &'static [&'static str],
    /// The failure codes the contract declares for the command's own rule,
    /// beside those every command of its topic can answer (the daemon, the
    /// pane, the ledger). Not exhaustive; written only where declared.
    pub refusals: &'static [&'static str],
}

const fn required(name: &'static str, value: Input) -> Opt {
    Opt {
        name,
        value: Some(value),
        values: 1,
        required: true,
        requires: &[],
        conflicts: &[],
        repeats: None,
    }
}

const fn optional(name: &'static str, value: Input) -> Opt {
    Opt {
        name,
        value: Some(value),
        values: 1,
        required: false,
        requires: &[],
        conflicts: &[],
        repeats: None,
    }
}

/// A switch that cannot be combined with `conflicts`.
const fn exclusive(name: &'static str, conflicts: &'static [&'static str]) -> Opt {
    Opt {
        name,
        value: None,
        values: 0,
        required: false,
        requires: &[],
        conflicts,
        repeats: None,
    }
}

const fn switch(name: &'static str) -> Opt {
    Opt {
        name,
        value: None,
        values: 0,
        required: false,
        requires: &[],
        conflicts: &[],
        repeats: None,
    }
}

/// An option given up to `most` times.
const fn repeated(name: &'static str, value: Input, most: usize) -> Opt {
    Opt {
        name,
        value: Some(value),
        values: 1,
        required: false,
        requires: &[],
        conflicts: &[],
        repeats: Some(most),
    }
}

/// An option whose value can instead be cleared by another switch.
const fn cleared(name: &'static str, value: Input, conflicts: &'static [&'static str]) -> Opt {
    Opt {
        name,
        value: Some(value),
        values: 1,
        required: false,
        requires: &[],
        conflicts,
        repeats: None,
    }
}

/// An option whose value is `count` words (`--xy <x> <y>`).
const fn several(name: &'static str, value: Input, count: usize) -> Opt {
    Opt {
        name,
        value: Some(value),
        values: count,
        required: false,
        requires: &[],
        conflicts: &[],
        repeats: None,
    }
}

/// The switch that clears another option's value.
const fn clearing(name: &'static str, conflicts: &'static [&'static str]) -> Opt {
    Opt {
        name,
        value: None,
        values: 0,
        required: false,
        requires: &[],
        conflicts,
        repeats: None,
    }
}

/// A to-do as `hide todo list` prints it.
const TODO_ID: &[Arg] = &[Arg {
    name: "id",
    value: Text,
    required: true,
    value_with: None,
}];

/// Why a to-do command is refused, beside the start's own codes
/// (`worktree_create_*`, `agent_start_*`).
const TODO_REFUSALS: &[&str] = &[
    "todo_board_off",
    "todo_none_yours",
    "todo_unknown",
    "todo_ambiguous",
    "todo_project_unknown",
    "todo_project_needed",
    "todo_operators_words",
    "todo_criterion_written",
    "todo_criterion_needed",
    "todo_criterion_invalid",
    "todo_because_needed",
    "todo_spec_changed",
    "todo_waits_for_merge",
    "todo_operators_to_end",
    "todo_ended",
    "todo_open",
    "todo_yours",
    "todo_at_work",
    "todo_line_full",
    "todo_no_agent",
    "todo_no_change",
    "todo_kind_needed",
    "todo_kind_unknown",
    "todo_title_empty",
    "todo_title_multiline",
    "todo_title_too_long",
    "todo_body_too_long",
    "todo_words_too_long",
    "todo_issues_full",
    "todo_projects_full",
    "todo_store_unreadable",
    "todo_unavailable",
];

/// An automation named by its id or its exact name.
const AUTOMATION_ID: &[Arg] = &[Arg {
    name: "automation",
    value: Key,
    required: true,
    value_with: None,
}];

/// Why a schedule is refused: `schedule_unreadable` is the CLI's own, for
/// words that are none of the forms; the rest are the core's check.
const AUTOMATION_SCHEDULE_REFUSALS: &[&str] = &[
    "schedule_unreadable",
    "schedule_too_often",
    "schedule_minutes_out_of_range",
    "schedule_cron_invalid",
    "schedule_never",
    "schedule_time_invalid",
    "schedule_days_missing",
    "schedule_hours_out_of_range",
    "schedule_date_invalid",
    "schedule_once_past",
    "schedule_once_too_far",
];

/// Why an automation as written is refused (B7, B10).
pub(crate) const AUTOMATION_DRAFT_REFUSALS: &[&str] = &[
    "schedule_unreadable",
    "schedule_too_often",
    "schedule_minutes_out_of_range",
    "schedule_cron_invalid",
    "schedule_never",
    "schedule_time_invalid",
    "schedule_days_missing",
    "schedule_hours_out_of_range",
    "schedule_date_invalid",
    "schedule_once_past",
    "schedule_once_too_far",
    "automation_unknown",
    "automation_name_missing",
    "automation_name_invalid",
    "automation_name_taken",
    "automation_task_missing",
    "automation_task_too_long",
    "automation_agent_unknown",
    "automation_folder_unknown",
    "automation_folder_on_device",
    "automation_worktree_needs_git",
    "automation_home_unknown",
    "automation_cap",
    "automation_running",
    "automation_changed_unread",
    "automation_bot_unknown",
    "automation_bot_off",
    "automation_project_unknown",
    "automation_runs_bot",
    "automation_runs_agent",
    "automation_until_past",
    "automation_until_invalid",
    "automation_method_invalid",
    "automation_schedule_missing",
    "automation_draft_no_turn",
    "automation_draft_no_bot",
    "automation_drafts_full",
    "automation_wait_bot_only",
    "automation_wait_once",
    "wait_target_invalid",
    "wait_run_invalid",
    "wait_project_unknown",
    "wait_run_folder_unknown",
    "wait_mission_unknown",
    "wait_unsupported",
    "wait_full",
];

/// A bot automation's 언제 as a wait (mission-169), in place of
/// `--schedule`: one target, `hide wait`'s own (`--wait-pr <n> [--ci]`,
/// `--wait-branch`, `--wait-mission [--node]`, `--wait-run [--every]
/// [--timeout]`), and `--repeat` to wait again, which the core refuses for
/// anything but CI and a command (`automation_wait_once`).
const fn wait_target(name: &'static str, value: Input, conflicts: &'static [&'static str]) -> Opt {
    Opt {
        name,
        value: Some(value),
        values: 1,
        required: false,
        requires: &[],
        conflicts,
        repeats: None,
    }
}

/// What goes beside one wait target only (`--ci` beside `--wait-pr`), ruling
/// out the schedule and the other targets; listed after the targets, so a
/// line that names a target names it first.
const fn wait_beside(
    name: &'static str,
    value: Option<Input>,
    target: &'static [&'static str],
    conflicts: &'static [&'static str],
) -> Opt {
    Opt {
        name,
        value,
        values: if value.is_some() { 1 } else { 0 },
        required: false,
        requires: target,
        conflicts,
        repeats: None,
    }
}

/// A bot automation's notify, end and check method (round-3), each only
/// beside `--bot` on `automation add`, and on any `automation edit`, where
/// the core refuses them for an agent automation.
const fn bot_keep(name: &'static str, requires: &'static [&'static str]) -> Opt {
    Opt {
        name,
        value: Some(Text),
        values: 1,
        required: false,
        requires,
        conflicts: &[],
        repeats: None,
    }
}

/// A command on one automation and nothing else.
const fn automation_by_id(
    words: &'static [&'static str],
    answers: &'static [&'static str],
) -> Spec {
    Spec {
        words,
        arguments: AUTOMATION_ID,
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers,
        refusals: &["automation_unknown"],
    }
}

const fn spec(
    words: &'static [&'static str],
    arguments: &'static [Arg],
    options: &'static [Opt],
    answers: &'static [&'static str],
) -> Spec {
    Spec {
        words,
        arguments,
        repeats: None,
        needs_one_of: &[],
        options,
        rest: None,
        answers,
        refusals: &[],
    }
}

use Input::{
    Address, Any, Approval, Body, Card, ChangeRequest, Commit, Deadline, Either, Filled, Issue,
    Json, Key, LinkOrKey, Number, OneOf, PasteText, Period, Point, Question, Ratio, Ref, RunSpan,
    Session, Size, Span, Text, Thread, Unsigned, Unsigned32, Word, Words,
};

const ID: &[Arg] = &[Arg {
    name: "id",
    value: Key,
    required: true,
    value_with: None,
}];
const TARGET: &[Arg] = &[Arg {
    name: "target",
    value: Key,
    required: true,
    value_with: None,
}];
const AGENT_ID: &[Arg] = &[Arg {
    name: "id",
    value: Text,
    required: true,
    value_with: None,
}];

/// An agent profile's agent and name (PRD agent-profiles D-33).
const PROFILE: &[Arg] = &[
    Arg {
        name: "kind",
        value: Text,
        required: true,
        value_with: None,
    },
    Arg {
        name: "name",
        value: Text,
        required: true,
        value_with: None,
    },
];

/// The refusals every `hide agent profile` change can answer.
const PROFILE_REFUSALS: &[&str] = &[
    hide_core::agent_profiles::REFUSED,
    hide_core::agent_profiles::IN_USE,
    hide_core::agent_profiles::GONE,
    hide_core::agent_profiles::BUILT_IN,
    hide_core::agent_profiles::UNSUPPORTED,
    hide_core::agent_profiles::UNREAD,
    hide_core::agent_profiles::UNANSWERED,
    hide_core::agent_profiles::INVALID,
    hide_core::agent_profiles::BUSY,
    "machine_unknown",
    "machine_unavailable",
];

const fn profile_spec(
    words: &'static [&'static str],
    arguments: &'static [Arg],
    options: &'static [Opt],
    answers: &'static [&'static str],
) -> Spec {
    Spec {
        words,
        arguments,
        repeats: None,
        needs_one_of: &[],
        options,
        rest: None,
        answers,
        refusals: PROFILE_REFUSALS,
    }
}

/// A store item's name: `hide skill <verb> <name>`, `hide mcp <verb> <name>`.
const ITEM: &[Arg] = &[Arg {
    name: "name",
    value: Text,
    required: true,
    value_with: None,
}];

/// What every `hide skill` and `hide mcp` command can answer: the machine
/// it names, and the store's own refusals (`hide_core::store_command`).
const STORE_REFUSALS: &[&str] = &[
    "machine_unknown",
    hide_core::store_command::NOT_FOUND,
    hide_core::store_command::INVALID,
    hide_core::store_command::BUSY,
    hide_core::store_command::UNAVAILABLE,
    hide_core::store_command::REFUSED,
];

/// The refusals of a command that waits on the operator's confirm.
const CONFIRM_REFUSALS: &[&str] = &[
    "machine_unknown",
    hide_core::store_command::NOT_FOUND,
    hide_core::store_command::INVALID,
    hide_core::store_command::BUSY,
    hide_core::store_command::UNAVAILABLE,
    hide_core::store_command::REFUSED,
    hide_core::store_command::DECLINED,
    hide_core::store_command::UNANSWERED,
];

/// The options every store command takes.
const STORE_OPTIONS: &[Opt] = &[optional("--device", Text), switch("--json")];

/// A switch of one item, for every agent or one kind (`--kind`).
const STORE_SWITCH: &[Opt] = &[
    optional("--kind", Text),
    optional("--device", Text),
    switch("--json"),
];

/// How an MCP server is reached: a command after `--` with the names of its
/// variables, or an address with the names of its headers. A key's value is
/// never an option; the operator types it on the confirm (B33).
const MCP_REACH: &[Opt] = &[
    Opt {
        name: "--url",
        value: Some(Text),
        values: 1,
        required: false,
        requires: &[],
        conflicts: &["--env", REST],
        repeats: None,
    },
    Opt {
        name: "--sse",
        value: None,
        values: 0,
        required: false,
        requires: &["--url"],
        conflicts: &["--env", REST],
        repeats: None,
    },
    Opt {
        name: "--header",
        value: Some(Text),
        values: 1,
        required: false,
        requires: &["--url"],
        conflicts: &["--env", REST],
        repeats: Some(hide_agent_hooks::mcp::MAX_KEY_NAMES),
    },
    Opt {
        name: "--env",
        value: Some(Text),
        values: 1,
        required: false,
        requires: &[],
        conflicts: &["--url", "--sse", "--header"],
        repeats: Some(hide_agent_hooks::mcp::MAX_KEY_NAMES),
    },
    optional("--device", Text),
    switch("--json"),
];

/// What a `conflicts` entry names when an option cannot come with the words
/// after `--`.
pub const REST: &str = "--";

const fn store_spec(
    words: &'static [&'static str],
    arguments: &'static [Arg],
    options: &'static [Opt],
    answers: &'static [&'static str],
    refusals: &'static [&'static str],
) -> Spec {
    Spec {
        words,
        arguments,
        repeats: None,
        needs_one_of: &[],
        options,
        rest: None,
        answers,
        refusals,
    }
}

const fn mcp_reach_spec(words: &'static [&'static str]) -> Spec {
    Spec {
        words,
        arguments: ITEM,
        repeats: None,
        needs_one_of: &[],
        options: MCP_REACH,
        rest: Some(Rest::Passed(
            "a local server's command and its arguments, which --url replaces",
        )),
        answers: &["store_changed"],
        refusals: CONFIRM_REFUSALS,
    }
}

/// A browser display, by its View id.
const DISPLAY_ARG: Arg = Arg {
    name: "display",
    value: Key,
    required: true,
    value_with: None,
};

const DISPLAY: &[Arg] = &[DISPLAY_ARG];

/// A display and the element a command points at, which `--text` or `--xy`
/// can name instead.
const BROWSER_TARGET: &[Arg] = &[
    DISPLAY_ARG,
    Arg {
        name: "target",
        value: Ref,
        required: false,
        value_with: None,
    },
];

const UP_DOWN: Input = OneOf(&["up", "down"]);
/// Where a bot automation's finding goes (round-3 decision 6).
const NOTIFY: Input = OneOf(&["found", "collect", "call"]);
const UP_DOWN_OR_REF: Input = Either(&UP_DOWN, &Ref);
const DIRECTIONS: Input = OneOf(&["up", "down", "left", "right"]);
const DIRECTION_OR_REF: Input = Either(&DIRECTIONS, &Ref);
const APP_BASE_OPTIONS: &[Opt] = &[
    optional("--app", Text),
    optional("--window", Key),
    switch("--json"),
];
const APP_CLICK_OPTIONS: &[Opt] = &[
    Opt {
        conflicts: &["ref"],
        requires: &["--screenshot"],
        ..several("--xy", Number, 2)
    },
    Opt {
        conflicts: &["ref"],
        requires: &["--xy"],
        ..optional("--screenshot", Key)
    },
    Opt {
        conflicts: &["ref"],
        requires: &["--xy"],
        ..optional("--why", Text)
    },
    switch("--final"),
    optional("--app", Text),
    optional("--window", Key),
    switch("--json"),
];
const APP_PRESS_OPTIONS: &[Opt] = &[
    optional("--ref", Ref),
    switch("--final"),
    optional("--app", Text),
    optional("--window", Key),
    switch("--json"),
];
const APP_FILL_OPTIONS: &[Opt] = &[
    exclusive("--replace", &["--append"]),
    exclusive("--append", &["--replace"]),
    optional("--app", Text),
    optional("--window", Key),
    switch("--json"),
];
const APP_SCROLL_OPTIONS: &[Opt] = &[
    optional("--amount", Unsigned32),
    optional("--app", Text),
    optional("--window", Key),
    switch("--json"),
];
const APP_REF_OPTIONS: &[Opt] = &[
    optional("--ref", Ref),
    optional("--app", Text),
    optional("--window", Key),
    switch("--json"),
];
const APP_REF_ARG: Arg = Arg {
    name: "ref",
    value: Ref,
    required: true,
    value_with: None,
};
const REF_OR_POINT: Input = Either(&Ref, &Point);
const SPACE: Input = OneOf(&["css", "image"]);

/// How long an action on a page waits before it reports what changed, or
/// that it does not look.
const VERIFY: Opt = Opt {
    conflicts: &["--no-verify"],
    ..optional("--verify", Unsigned)
};
const NO_VERIFY: Opt = exclusive("--no-verify", &["--verify"]);

/// `--verify 300` on a command that reads a page: its parser took the value
/// equal to the default and refused every other, so it stays untaught and is
/// still read (`UNTAUGHT` in the usage test).
const KEPT_VERIFY: Opt = optional("--verify", OneOf(&["300"]));

const BROWSER_SNAPSHOT: &[Opt] = &[
    switch("--interactive"),
    exclusive("--diff", &["--grep"]),
    Opt {
        conflicts: &["--diff"],
        ..optional("--grep", Word)
    },
    KEPT_VERIFY,
    switch("--json"),
];

const BROWSER_CLICK: &[Opt] = &[
    Opt {
        conflicts: &["target", "--xy", "--space"],
        ..optional("--text", Word)
    },
    Opt {
        conflicts: &["target", "--text"],
        ..several("--xy", Number, 2)
    },
    Opt {
        requires: &["--xy"],
        conflicts: &["target", "--text"],
        ..optional("--space", SPACE)
    },
    VERIFY,
    NO_VERIFY,
];

const BROWSER_HOVER: &[Opt] = &[
    Opt {
        conflicts: &["target"],
        ..several("--xy", Number, 2)
    },
    Opt {
        requires: &["--xy"],
        conflicts: &["target"],
        ..optional("--space", SPACE)
    },
    VERIFY,
    NO_VERIFY,
];

const BROWSER_DRAG: &[Opt] = &[
    optional("--mode", OneOf(&["auto", "pointer", "html5"])),
    optional("--space", SPACE),
    VERIFY,
    NO_VERIFY,
];

const BROWSER_WAIT: &[Opt] = &[
    Opt {
        conflicts: &["--selector", "--gone"],
        ..optional("--text", Word)
    },
    Opt {
        conflicts: &["--text"],
        ..optional("--selector", Word)
    },
    Opt {
        requires: &["--selector"],
        conflicts: &["--text"],
        ..switch("--gone")
    },
    optional("--timeout", Unsigned),
    KEPT_VERIFY,
];

/// A `hide browser` command on one display: `--` ends its options, so a
/// value that starts with `--` goes after it.
const fn browser_spec(
    words: &'static [&'static str],
    arguments: &'static [Arg],
    needs_one_of: &'static [&'static str],
    options: &'static [Opt],
) -> Spec {
    Spec {
        words,
        arguments,
        repeats: None,
        needs_one_of,
        options,
        rest: Some(Rest::Arguments),
        answers: &[],
        refusals: &[],
    }
}

const PATH: &[Arg] = &[Arg {
    name: "path",
    value: Text,
    required: true,
    value_with: None,
}];

/// Where `file open` and `diff open` open, and the retry key.
const VIEW_OPEN: &[Opt] = &[optional("--repo", Text), optional("--request-id", Key)];

/// `file open`'s options: an HTML file's text in place of its page
/// (`--source`), and where it opens.
const FILE_OPEN: &[Opt] = &[
    switch("--source"),
    optional("--repo", Text),
    optional("--request-id", Key),
];

const VIEW_ID: &[Arg] = &[Arg {
    name: "view",
    value: Key,
    required: true,
    value_with: None,
}];

/// A Hide Bot thread by its number, bare or as `#12`.
const THREAD_ARG: Arg = Arg {
    name: "thread",
    value: Thread,
    required: true,
    value_with: None,
};

/// What refuses a connection's new post on its own rule (PRD
/// external-connections B6, B14, B17).
const SEND_REFUSALS: &[&str] = &[
    "access_from_pane",
    "access_bot_off",
    "access_bot_talk_only",
    "access_in_flight",
    "access_bot_unknown",
    "hide_offline",
    "relay_unreachable",
    "relay_certificate_untrusted",
    "relay_answer_lost",
    "relay_busy",
    "bot_invite_stale",
    "relay_version_mismatch",
    "bot_files_unsupported",
    "message_size",
    "file_unreadable",
    "too_large",
    "too_many_files",
];

/// What refuses a connection's reply on its own rule (B7, B13, B14, B17,
/// B29).
const REPLY_REFUSALS: &[&str] = &[
    "access_from_pane",
    "access_bot_off",
    "access_bot_deleted",
    "access_bot_talk_only",
    "access_approval_operator_only",
    "access_in_flight",
    "hide_offline",
    "relay_unreachable",
    "relay_certificate_untrusted",
    "relay_answer_lost",
    "relay_busy",
    "bot_invite_stale",
    "relay_version_mismatch",
    "bot_files_unsupported",
    "thread_not_found",
    "desk_queued_full",
    "message_size",
    "file_unreadable",
    "too_large",
    "too_many_files",
];

const CARD_ARG: Arg = Arg {
    name: "card",
    value: Card,
    required: true,
    value_with: None,
};

const CARD: &[Arg] = &[CARD_ARG];

const CARD_AND_REASON: &[Arg] = &[
    CARD_ARG,
    Arg {
        name: "reason",
        value: Words,
        required: true,
        value_with: None,
    },
];

const WORDS: &[Arg] = &[Arg {
    name: "words",
    value: Words,
    required: true,
    value_with: None,
}];

const TEXT: &[Arg] = &[Arg {
    name: "text",
    value: Words,
    required: true,
    value_with: None,
}];

pub const COMMANDS: &[Spec] = &[
    // `hide skill` and `hide mcp`: a machine's store, as Settings › Skills
    // and MCP changes it (PRD skill-mcp-manager B31-B33). `add` and
    // `update` wait on the operator's confirm; nothing skips it.
    store_spec(
        &["skill", "list"],
        &[],
        STORE_OPTIONS,
        &["store_list"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["skill", "show"],
        ITEM,
        STORE_OPTIONS,
        &["store_item"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["skill", "add"],
        &[Arg {
            name: "source",
            value: Text,
            required: true,
            value_with: None,
        }],
        &[
            repeated("--name", Text, hide_core::store_command::NAMES_LIMIT),
            optional("--device", Text),
            switch("--json"),
        ],
        &["store_changed"],
        CONFIRM_REFUSALS,
    ),
    store_spec(
        &["skill", "update"],
        ITEM,
        STORE_OPTIONS,
        &["store_changed"],
        CONFIRM_REFUSALS,
    ),
    store_spec(
        &["skill", "on"],
        ITEM,
        STORE_SWITCH,
        &["store_changed"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["skill", "off"],
        ITEM,
        STORE_SWITCH,
        &["store_changed"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["skill", "remove"],
        ITEM,
        STORE_OPTIONS,
        &["store_changed"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["mcp", "list"],
        &[],
        STORE_OPTIONS,
        &["store_list"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["mcp", "show"],
        ITEM,
        STORE_OPTIONS,
        &["store_item"],
        STORE_REFUSALS,
    ),
    mcp_reach_spec(&["mcp", "add"]),
    mcp_reach_spec(&["mcp", "edit"]),
    store_spec(
        &["mcp", "on"],
        ITEM,
        STORE_SWITCH,
        &["store_changed"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["mcp", "off"],
        ITEM,
        STORE_SWITCH,
        &["store_changed"],
        STORE_REFUSALS,
    ),
    store_spec(
        &["mcp", "remove"],
        ITEM,
        STORE_OPTIONS,
        &["store_changed"],
        STORE_REFUSALS,
    ),
    profile_spec(
        &["agent", "profile", "list"],
        &[],
        &[
            optional("--kind", Text),
            optional("--device", Text),
            switch("--json"),
        ],
        &["agent_profiles"],
    ),
    profile_spec(
        &["agent", "profile", "add"],
        PROFILE,
        &[
            optional("--account", Text),
            optional("--program", Text),
            repeated("--env", Text, 64),
            switch("--default"),
            optional("--device", Text),
            switch("--json"),
        ],
        &["agent_profile"],
    ),
    profile_spec(
        &["agent", "profile", "edit"],
        PROFILE,
        &[
            optional("--rename", Text),
            cleared("--program", Text, &["--no-program"]),
            clearing("--no-program", &["--program"]),
            repeated("--env", Text, 64),
            repeated("--unset-env", Text, 64),
            optional("--device", Text),
            switch("--json"),
        ],
        &["agent_profile"],
    ),
    profile_spec(
        &["agent", "profile", "default"],
        PROFILE,
        &[optional("--device", Text), switch("--json")],
        &["agent_profile"],
    ),
    profile_spec(
        &["agent", "profile", "remove"],
        PROFILE,
        &[optional("--device", Text), switch("--json")],
        &["agent_profile_removed"],
    ),
    profile_spec(
        &["agent", "profile", "reinstall"],
        PROFILE,
        &[optional("--device", Text), switch("--json")],
        &["agent_profile"],
    ),
    spec(
        &["agent", "register"],
        &[],
        &[
            switch("--check"),
            optional("--device", Text),
            required("--host-scope", Text),
            required("--session", Session),
            required("--instance", Text),
            required("--name", Text),
            required("--pane", Text),
            optional("--parent", Text),
            optional("--project", Text),
            switch("--json"),
        ],
        &["agent", "agent_register_check"],
    ),
    // The registrations not ended (running, asleep or closed), which
    // `--live` names, or with `--all` every one. With `--device`, the
    // registrations another machine's core keeps, asked of that core (PRD
    // device-connect-iroh D-72).
    Spec {
        words: &["agent", "list"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            exclusive("--live", &["--all"]),
            exclusive("--all", &["--live"]),
            optional("--device", Text),
            switch("--json"),
        ],
        rest: None,
        answers: &["agent_list"],
        refusals: &[
            "machine_unknown",
            "machine_not_permitted",
            "machine_unavailable",
        ],
    },
    // A registration by its id with its agent's state, or a spawn by its id
    // or the caller's intent: its child's registration once it has one, the
    // spawn and its pane's state until then; else a registration by its name
    // or pane, the live one, else the last that ended there. It reads only.
    Spec {
        words: &["agent", "show"],
        arguments: AGENT_ID,
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["agent_show", "spawn_show"],
        refusals: &[
            "agent_unavailable",
            "target_ambiguous",
            "machine_not_permitted",
            "machine_unavailable",
        ],
    },
    // The caller's own registration, by its attested pane, device and
    // session; only a pane-bound credential can ask.
    Spec {
        words: &["agent", "show", "here"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["agent_show"],
        refusals: &[
            "agent_pane_required",
            "caller_identity_conflict",
            "participant_unavailable",
            "participant_registering",
            "participant_ended",
            "participant_session_changed",
            "ambiguous_participant",
        ],
    },
    // The caller declares that its next step is one only a person can take
    // (PRD ask-human): its lineage root stands in the operator's Needs You
    // until the operator presses Done, which sends the caller a letter. The
    // kind is `auth` or `permission`; the core, not the parser, refuses any
    // other with `human_kind_unknown` and the next action (a letter to the
    // parent), so the parser takes it as text.
    Spec {
        words: &["agent", "ask-human"],
        arguments: &[
            Arg {
                name: "kind",
                value: Text,
                required: true,
                value_with: None,
            },
            Arg {
                name: "where",
                value: Text,
                required: true,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["ask_human"],
        refusals: &[
            "human_kind_unknown",
            "human_place_required",
            "human_place_too_long",
            "agent_pane_required",
            "participant_unavailable",
            "participant_registering",
            "participant_ended",
            "participant_session_changed",
            "ambiguous_participant",
        ],
    },
    // Takes the caller's declaration down; `nothing_to_clear` when there
    // is none, which is no failure.
    Spec {
        words: &["agent", "ask-human", "--clear"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["ask_human"],
        refusals: &[
            "agent_pane_required",
            "participant_unavailable",
            "participant_registering",
            "participant_ended",
            "participant_session_changed",
            "ambiguous_participant",
        ],
    },
    // Folds one of the caller's own session's open questions with the line
    // saying what settled it, as Hide AI folds one; `already_closed` for a
    // question no longer open, which is no failure.
    Spec {
        words: &["session", "fold-ask"],
        arguments: &[Arg {
            name: "id",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[required("--reason", Text), switch("--json")],
        rest: None,
        answers: &["fold_ask"],
        refusals: &[
            "ask_unknown",
            "ask_reopened",
            "ask_reason_invalid",
            "ask_session_unknown",
            "ask_unavailable",
            "agent_pane_required",
            "caller_context_changed",
        ],
    },
    // Takes over a live agent whose parent existed and has ended with no
    // agent after it; answers the updated registration.
    Spec {
        words: &["agent", "adopt"],
        arguments: AGENT_ID,
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["agent"],
        refusals: &[
            "agent_pane_required",
            "agent_unavailable",
            "agent_ended",
            "adopt_self_or_ancestor",
            "adopt_no_parent",
            "adopt_parent_alive",
            "adopt_mission_role",
            "adopt_other_project",
            "adopt_intent_taken",
            "mission_unavailable",
        ],
    },
    // The answer is the registration as it ended with what became of its
    // pane (`closed`, `kept`, `gone`, `other_agent`, `left`) and of its
    // conversation (`archived`, `archive_full`, `none`); `--keep-pane` ends
    // only the registration, as every end did before. A spawn's id ends
    // the agent it registered, or its start while none has.
    Spec {
        words: &["agent", "end"],
        arguments: AGENT_ID,
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--actor", Text),
            switch("--keep-pane"),
            switch("--json"),
        ],
        rest: None,
        // A spawn's id whose start has not registered ends the start:
        // `spawn_end`, its pane closed and its mission place free.
        answers: &["agent_end", "spawn_end"],
        refusals: &[
            "agent_unavailable",
            "parent_authority_required",
            "actor_identity_conflict",
            "machine_unavailable",
            "pane_close_failed",
            "desk_open_thread",
            "spawn_busy",
        ],
    },
    // The answer is `{id, state}`, state `ending` or `asleep`; asking again
    // answers the same (PRD mission-worker-sleep D-20).
    Spec {
        words: &["agent", "sleep"],
        arguments: AGENT_ID,
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--actor", Text), switch("--json")],
        rest: None,
        answers: &["agent"],
        refusals: &[
            "agent_pane_required",
            "agent_unavailable",
            "agent_ended",
            "parent_authority_required",
            "actor_identity_conflict",
            "agent_sleep_unsupported",
            "agent_sleep_core_machine_only",
            "agent_sleep_working",
            "agent_sleep_waiting_for_you",
            "agent_sleep_activity_unknown",
            "agent_sleep_no_conversation",
            "agent_sleep_on_screen",
            "agent_sleep_waking",
            "agent_sleep_unreachable",
            "agent_sleep_busy",
            "agent_sleep_not_started",
        ],
    },
    // The answer is `{id, state}` (with-hide/hide#3359): `switched` once the
    // conversation is open on the profile, or `switching` when that took
    // longer than the command waits. The same command again answers how it
    // stands, and starts nothing twice.
    Spec {
        words: &["agent", "switch"],
        arguments: AGENT_ID,
        repeats: None,
        needs_one_of: &[],
        options: &[
            required("--profile", Text),
            optional("--actor", Text),
            switch("--json"),
        ],
        rest: None,
        answers: &["agent"],
        refusals: &[
            "agent_pane_required",
            "agent_unavailable",
            "agent_ended",
            "parent_authority_required",
            "actor_identity_conflict",
            "agent_switch_unsupported",
            "agent_switch_working",
            "agent_switch_waiting_for_you",
            "agent_switch_activity_unknown",
            "agent_switch_no_conversation",
            "agent_switch_unsent_text",
            "agent_switch_waking",
            "agent_switch_running",
            "agent_switch_busy",
            "agent_switch_unreachable",
            "agent_switch_not_ended",
            "agent_switch_not_copied",
            "agent_switch_diverged",
            "agent_switch_not_resumed",
            "agent_switch_not_opened",
            "agent_switch_not_started",
            "agent_switch_folder_trust",
            "agent_switch_sign_in",
            "agent_switch_question",
            "profile_gone",
            "profile_refused",
            "profile_signed_out",
            "profile_invalid",
            "profiles_unread",
            "profile_unanswered",
            "profiles_unsupported",
        ],
    },
    // The answer is `{archived, pane_id}`: the archive has begun, its save
    // first and its closes after. A working session is refused
    // `archive_confirmation_required`, for the operator to confirm from
    // Hide's screen.
    Spec {
        words: &["agent", "archive"],
        arguments: AGENT_ID,
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--actor", Text), switch("--json")],
        rest: None,
        answers: &["agent_archived"],
        refusals: &[
            "agent_pane_required",
            "agent_unavailable",
            "agent_ended",
            "parent_authority_required",
            "actor_identity_conflict",
            "archive_confirmation_required",
            "archive_not_offered",
            "archive_delegated",
            "archive_device_disconnected",
            "archive_session_unknown",
            "archive_status_unknown",
            "archive_target_unknown",
            "archive_too_many",
            "archive_busy",
            "archive_context_unavailable",
            "archive_full",
        ],
    },
    Spec {
        words: &["agent", "spawn"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--parent", Text),
            optional("--device", Text),
            switch("--beside"),
            // What it cannot go with, `--beside` and `--parent`, the core
            // refuses with its reason, as it does `--beside` with `--parent`.
            optional("--group", Text),
            required("--name", Text),
            // One of the two: a plan step's intent is the core's to make.
            cleared("--intent", Text, &["--plan-node"]),
            cleared("--plan-node", Key, &["--intent"]),
            required("--kind", Text),
            // A plain folder's agent works in the folder itself, so both may
            // be left out; a Git project refuses that (`spawn_repo_required`).
            // A mission node's worker may name its branch alone: its node
            // names its repository (PRD mission-multi-repo B-6).
            optional("--repo", Text),
            optional("--branch", Text),
            Opt {
                requires: &["--branch"],
                ..optional("--path", Text)
            },
            optional("--profile", Text),
            optional("--model", Text),
            optional("--effort", Text),
            cleared("--brief", Text, &["--brief-file"]),
            cleared("--brief-file", Text, &["--brief"]),
            switch("--help"),
            switch("--json"),
        ],
        rest: Some(Rest::Passed("the agent's own arguments")),
        answers: &["agent"],
        refusals: &[
            "spawn_busy",
            "workspace_closing",
            "machine_unknown",
            "machine_not_permitted",
            "machine_unavailable",
            "repository_unavailable",
            "spawn_repo_required",
            "spawn_project_loading",
            "spawn_folder_unreadable",
            "spawn_folder_missing",
            "spawn_outside_home",
            "spawn_home_confirmation",
            "spawn_desk_folder",
            "project_open_busy",
            "project_open_rate_limited",
            "update_needed",
            "agent_not_installed",
            "agent_hook_off",
            "agent_not_set_up",
            "agent_hook_untrusted",
            "agent_hook_missing",
            "agent_too_old",
            "agent_hook_unconfirmed",
            "agent_hook_unchecked",
            "intent_conflict",
            "invalid_launch_choice",
            "shell_starting",
            "holder_cap",
            "pane_busy",
            "agent_not_started",
            "worktree_unconfirmed",
            "native_identity_unavailable",
            "identity_waits_full",
            "session_too_long",
            "sender_not_registered",
            "codex_capability_unknown",
            "invalid_brief",
            "mission_brief_too_long",
            "invalid_agent_name",
            "brief_not_submitted",
            "spawn_incomplete",
            "mission_brief_missing",
            "mission_spawn_parent_required",
            "mission_stopped",
            "mission_node_held",
            "mission_gate_before_start",
            "mission_machine_node_refused",
            "mission_other_repository",
            "mission_machine_unavailable",
            "mission_projects_loading",
            "mission_machine_no_repository",
            "beside_other_checkout",
            "beside_other_machine",
            "beside_needs_agent_pane",
            "beside_too_narrow",
            "beside_unmeasured",
            "beside_tab_busy",
            "beside_with_parent",
            "beside_pane_unavailable",
            "group_with_beside",
            "group_with_parent",
            "invalid_group_name",
            "group_limit",
            "plan_missing",
            "plan_node_unknown",
            "plan_node_finished",
            "plan_delegate_needs_parent",
            "plan_order_refused",
            "plan_review_pending",
            "plan_delegate_full",
            "plan_delegate_not_permitted",
            "plan_unavailable",
            "plan_session_unknown",
            "profile_gone",
            "profiles_unsupported",
            "profile_refused",
            "profile_unanswered",
            "profile_unconfirmed",
            "launch_records_full",
        ],
    },
    // Without --json it prints the same answer as a tree for a person.
    Spec {
        words: &["ps"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--all"), switch("--here"), switch("--json")],
        rest: None,
        answers: &["ps"],
        refusals: &["here_unavailable", "ps_answer_unreadable"],
    },
    // A connection's talk with Hide Bot's bots (PRD external-connections
    // D-20, B6-B10): the bots, a bot's threads, a thread, a new post and a
    // reply. `list` and `read` answer what `thread list` and `thread read`
    // answer (B32); `list` without a bot lists the bots, where it listed the
    // connections before (B33, the one contract change `hided/AGENTS.md`,
    // Renaming, records).
    Spec {
        words: &["bot", "list"],
        arguments: &[Arg {
            name: "bot",
            value: Text,
            required: false,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--limit", Unsigned32), switch("--json")],
        rest: None,
        // The bots without a bot, the bot's threads with one.
        answers: &["desk_bots", "desk_thread_list"],
        refusals: &[
            "access_from_pane",
            "access_bot_off",
            "access_bot_unknown",
            "access_bot_talk_only",
            "hide_offline",
            "relay_unreachable",
            "relay_certificate_untrusted",
            "relay_answer_lost",
            "relay_busy",
            "bot_invite_stale",
            "relay_version_mismatch",
        ],
    },
    Spec {
        words: &["bot", "send"],
        arguments: &[Arg {
            name: "bot",
            value: Text,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            required("--body", Body),
            optional("--from", Key),
            repeated("--file", Text, crate::attachments::MAX_FILES),
            required("--intent", Key),
            switch("--json"),
        ],
        rest: None,
        answers: &["desk_sent"],
        refusals: SEND_REFUSALS,
    },
    Spec {
        words: &["bot", "reply"],
        arguments: &[THREAD_ARG],
        repeats: None,
        needs_one_of: &[],
        options: &[
            required("--body", Body),
            optional("--from", Key),
            repeated("--file", Text, crate::attachments::MAX_FILES),
            required("--intent", Key),
            switch("--json"),
        ],
        rest: None,
        answers: &["desk_sent"],
        refusals: REPLY_REFUSALS,
    },
    Spec {
        words: &["bot", "read"],
        arguments: &[THREAD_ARG],
        repeats: None,
        needs_one_of: &[],
        options: &[
            Opt {
                conflicts: &["--before"],
                ..optional("--after", Unsigned)
            },
            Opt {
                conflicts: &["--after"],
                ..optional("--before", Unsigned)
            },
            switch("--wait"),
            switch("--json"),
        ],
        rest: None,
        answers: &[],
        refusals: &[
            "access_from_pane",
            "access_bot_off",
            "access_bot_deleted",
            "access_bot_talk_only",
            "access_in_flight",
            "hide_offline",
            "relay_unreachable",
            "relay_certificate_untrusted",
            "relay_answer_lost",
            "relay_busy",
            "bot_invite_stale",
            "relay_version_mismatch",
            "thread_not_found",
        ],
    },
    // A connection's own commands (PRD hide-external-control D-25), run
    // outside Hide's panes on the core's machine. Making a connection,
    // approving, refusing and disconnecting are the operator's, in Settings
    // › External connections and a bot's overview; no command does them
    // (B8).
    Spec {
        words: &["bot", "join"],
        arguments: &[Arg {
            name: "code",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["access_standing"],
        refusals: &[
            "access_from_pane",
            "access_code_invalid",
            "access_join_pending",
            "access_key_exists",
            "access_key_unreadable",
            "hide_offline",
            "relay_unreachable",
            "relay_certificate_untrusted",
            "relay_answer_lost",
            "relay_busy",
            "bot_invite_stale",
            "relay_version_mismatch",
        ],
    },
    Spec {
        words: &["bot", "request"],
        arguments: &[],
        repeats: None,
        // Retained spellings select the guidance to print, including when
        // an older caller passes a name or asks not to wait.
        needs_one_of: &["--bot", "--full"],
        options: &[
            optional("--name", Key),
            cleared("--bot", Text, &["--full"]),
            exclusive("--full", &["--bot"]),
            switch("--no-wait"),
            switch("--json"),
        ],
        rest: None,
        answers: &["access_standing"],
        refusals: &[
            "access_from_pane",
            "access_refused",
            "access_request_expired",
            "access_revoked",
            "access_limit",
            "access_name_taken",
            "access_key_unreadable",
            "access_mode_required",
            "access_bot_unknown",
            "access_bot_off",
        ],
    },
    // `--all` lists every connection and request, which `bot list` listed
    // before it listed bots (B33); a bot connection is refused it.
    Spec {
        words: &["bot", "status"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--all"), switch("--json")],
        rest: None,
        answers: &["access_standing", "access_list"],
        refusals: &[
            "access_from_pane",
            "access_ambiguous",
            "access_refused",
            "access_request_expired",
            "access_revoked",
            "access_key_unreadable",
            "access_not_connected",
            "access_bot_talk_only",
            "hide_offline",
            "relay_unreachable",
            "relay_certificate_untrusted",
            "relay_answer_lost",
            "relay_busy",
            "bot_invite_stale",
            "relay_version_mismatch",
        ],
    },
    Spec {
        words: &["bot", "leave"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["access_left"],
        refusals: &[
            "access_from_pane",
            "access_ambiguous",
            "access_not_connected",
            "access_key_unreadable",
            "hide_offline",
            "relay_unreachable",
            "relay_certificate_untrusted",
            "relay_answer_lost",
            "relay_busy",
            "bot_invite_stale",
            "relay_version_mismatch",
        ],
    },
    // The machines this one is connected to: the Hides it is paired with
    // (PRD device-connect-iroh) and its SSH devices. Only the core's own
    // machine may run these. Sharing this machine, adding a link, allowing a
    // request, resuming, asking back and naming an address are the
    // operator's, at a terminal outside Hide's panes: a pane or an external
    // tool is refused `device_from_pane` (B52).
    Spec {
        words: &["device", "list"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_list"],
        refusals: &["machine_not_permitted"],
    },
    // Prints a link that works once, asks about the machine that pastes it
    // at this terminal, and waits until that machine is let in or the link
    // ends; the link ends with the command. With --json the link is the
    // answer line, printed before the wait.
    Spec {
        words: &["device", "share"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_shared"],
        refusals: &["device_from_pane", "peer_unavailable", "pairing_ended"],
    },
    // A link pairs with the Hide that shared it: the command shows the four
    // words and takes the operator's yes or no at the terminal. An SSH alias
    // whose machine already runs its own Hide is paired over SSH and nothing
    // is installed there; one whose machine runs none and can take one is
    // added and switched with a Hide started there (`device_switched`); any
    // other alias, and any with --ssh, registers the core's SSH device.
    Spec {
        words: &["device", "add"],
        arguments: &[Arg {
            name: "link_or_ssh_alias",
            value: LinkOrKey,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--name", Text), switch("--ssh"), switch("--json")],
        rest: None,
        answers: &[
            "device_added",
            "device_joined",
            "device_paired",
            "device_switched",
        ],
        refusals: &[
            "machine_not_permitted",
            "device_invalid",
            "device_duplicate",
            "device_from_pane",
            "link_invalid",
            "link_newer",
            "link_own",
            "device_already_connected",
            "pairing_no_offer",
            "pairing_declined",
            "pairing_host_full",
            "pairing_full",
            "pairing_unanswered",
            "pairing_unreachable",
            "pairing_update_needed",
            "pairing_ended",
            "ssh_hide_absent",
            "ssh_update_there",
            "ssh_not_updated",
            "ssh_refused_there",
            "ssh_hide_not_running",
            "ssh_not_reached",
            "ssh_busy",
            "device_own",
            "device_limit",
            "peer_unavailable",
            "device_not_added",
            "added_not_connected",
            "device_unknown",
            "switch_running",
            "switch_not_connected",
            "switch_not_moved",
            "switch_cut",
            "ssh_core_not_started",
            "ssh_mac_from_mac_only",
            "ssh_mac_signed_out",
        ],
    },
    // Answers, at this terminal, the machines that wait for this machine's
    // operator: on a machine with no window to answer in.
    Spec {
        words: &["device", "allow"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_allowed"],
        refusals: &["device_from_pane"],
    },
    // A machine paired both ways has two directions, stopped and removed
    // apart: --outgoing is this machine opening the other, --incoming the
    // other opening this one.
    Spec {
        words: &["device", "pause"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            exclusive("--outgoing", &["--incoming", "--both"]),
            exclusive("--incoming", &["--outgoing", "--both"]),
            exclusive("--both", &["--outgoing", "--incoming"]),
            switch("--json"),
        ],
        rest: None,
        answers: &["device_changed"],
        refusals: &[
            "device_unknown",
            "device_ambiguous",
            "device_direction_needed",
        ],
    },
    Spec {
        words: &["device", "resume"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            exclusive("--outgoing", &["--incoming", "--both"]),
            exclusive("--incoming", &["--outgoing", "--both"]),
            exclusive("--both", &["--outgoing", "--incoming"]),
            switch("--json"),
        ],
        rest: None,
        answers: &["device_changed"],
        refusals: &[
            "device_from_pane",
            "device_unknown",
            "device_ambiguous",
            "device_direction_needed",
        ],
    },
    // A paired machine's direction, or an SSH device by its id or alias.
    Spec {
        words: &["device", "remove"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            exclusive("--outgoing", &["--incoming", "--both"]),
            exclusive("--incoming", &["--outgoing", "--both"]),
            exclusive("--both", &["--outgoing", "--incoming"]),
            switch("--json"),
        ],
        rest: None,
        answers: &["device_changed", "device_removed"],
        refusals: &[
            "machine_not_permitted",
            "device_unknown",
            "device_ambiguous",
            "device_direction_needed",
            "device_local_remove_denied",
            "device_files_open",
        ],
    },
    // What a desktop app that once ran on an SSH device, or here beside a
    // Hide that runs without it, left on the account: its command and hooks
    // (with-hide/hide#3848).
    Spec {
        words: &["device", "leftover", "show"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: false,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_leftover"],
        refusals: &[
            "machine_not_permitted",
            "device_unknown",
            "machine_unavailable",
            "device_keeps_its_own",
            "device_app_own",
        ],
    },
    Spec {
        words: &["device", "leftover", "remove"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: false,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_leftover_removed"],
        refusals: &[
            "machine_not_permitted",
            "device_unknown",
            "machine_unavailable",
            "device_keeps_its_own",
            "device_app_running",
            "device_app_own",
        ],
    },
    // Asks a machine this one is a guest of to let this machine open it
    // too; its operator answers there.
    Spec {
        words: &["device", "request"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_changed"],
        refusals: &[
            "device_from_pane",
            "device_unknown",
            "device_ambiguous",
            "device_not_a_guest",
            "device_already_connected",
            "request_waiting",
        ],
    },
    // Asks a machine this one opens to update itself to the official
    // release: one whose Hide is too old to connect, or, while the two are
    // connected, one whose Hide is older and whose app updates itself
    // (with-hide/hide#3786).
    Spec {
        words: &["device", "update"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_changed"],
        refusals: &[
            "device_from_pane",
            "device_unknown",
            "device_ambiguous",
            "update_not_asked",
        ],
    },
    // Names an address a paired machine is tried at first.
    Spec {
        words: &["device", "address"],
        arguments: &[
            Arg {
                name: "device",
                value: Key,
                required: true,
                value_with: None,
            },
            Arg {
                name: "address",
                value: Address,
                required: true,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_changed"],
        refusals: &["device_from_pane", "device_unknown", "device_ambiguous"],
    },
    // The name this machine shows a paired machine or an SSH or WSL device
    // under: on the rail, in its tabs and in Settings > Devices. A paired
    // machine is renamed in its pairing's records, any other device in the
    // core's; the machine itself keeps calling itself what it did.
    Spec {
        words: &["device", "rename"],
        arguments: &[
            Arg {
                name: "device",
                value: Key,
                required: true,
                value_with: None,
            },
            Arg {
                name: "name",
                value: Text,
                required: true,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["device_changed"],
        refusals: &[
            "machine_not_permitted",
            "device_unknown",
            "device_ambiguous",
            "name_invalid",
            "device_name_invalid",
            "device_paired",
        ],
    },
    // A paired machine is dialed again now. An SSH device starts its row's
    // Retry, an attempt that may ask the operator; with --wait it answers
    // the attempt's outcome. Nothing answers what the attempt asks: that is
    // the operator's, on the row.
    Spec {
        words: &["device", "retry"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--wait"), switch("--json")],
        rest: None,
        answers: &["device_changed", "device_retried"],
        refusals: &[
            "machine_not_permitted",
            "device_unknown",
            "device_ambiguous",
            "device_dials_in",
            "device_wait_timeout",
        ],
    },
    // Switches an SSH device to the connection of the Hide on its machine:
    // the two are paired over the device's SSH login, and the device keeps
    // its id, its name and its running terminals. The machine is read
    // first, and the answer carries what it said as `condition`: `left` is
    // one that is not switched (nobody logged in to a Mac, a Linux account
    // only an administrator can make linger, no systemd, Windows), and a
    // Mac that does not log in by itself is switched with that said. A
    // device another machine switched first is switched while this machine
    // runs no terminal there, and answers `held` with that machine's name
    // and the count while it does.
    // `install_needed` is a machine that runs no Hide of its own, where
    // `--install` starts one from this machine's helper build.
    Spec {
        words: &["device", "switch"],
        arguments: &[Arg {
            name: "device",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--install"), switch("--json")],
        rest: None,
        answers: &["device_switched"],
        refusals: &[
            "device_from_pane",
            "device_unknown",
            "switch_unsupported",
            "switch_running",
            "switch_not_connected",
            "switch_not_moved",
            "switch_cut",
            "ssh_core_not_started",
            "ssh_not_reached",
            "ssh_busy",
            "ssh_mac_from_mac_only",
            "ssh_mac_signed_out",
            "ssh_update_there",
            "ssh_not_updated",
            "ssh_refused_there",
            "ssh_hide_not_running",
            "wsl_not_reached",
            "wsl_unavailable",
            "device_already_connected",
        ],
    },
    // What a machine about to pair over SSH runs on its target first: it
    // changes nothing there and answers whether a Hide of that account's
    // own runs. A refusal carries the same `look`, with `core` false on an
    // account that never ran one.
    Spec {
        words: &["device", "look-ssh"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["device_looked"],
        refusals: &["hide_unavailable", "request_timeout"],
    },
    // What the PC of a WSL distribution runs in it through wsl.exe, and a
    // paired machine over its SSH login with `--ssh`: this command's input
    // and output become the carrier of the connection to this account's
    // core. It answers nothing: what it writes is the connection's bytes,
    // and a refusal is the code it ends with, over SSH also a JSON line on
    // its error output.
    Spec {
        words: &["device", "carry"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--ssh")],
        rest: None,
        answers: &[],
        refusals: &[
            "device_from_pane",
            "hide_unavailable",
            "request_timeout",
            "peer_unavailable",
            "hide_not_running",
            "ssh_update_there",
        ],
    },
    // What a machine pairing over SSH or wsl.exe runs on its target, with
    // the request it made: the target saves a grant that opens nothing
    // until that machine confirms it over the connection, and answers its
    // own ids and addresses. Run again with the same request, it answers
    // the same. With --grant, the grant the asking machine gives this one,
    // both are settled at once and this machine becomes that one's guest:
    // taken only from a machine this core already runs work for, the node
    // of a core moved here before 1.2.0 (PRD device-connect-iroh D-46).
    Spec {
        words: &["device", "accept-ssh"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            required("--request", Key),
            required("--key", Key),
            required("--device", Key),
            required("--name", Text),
            switch("--wsl"),
            optional("--helper", Text),
            optional("--grant", Key),
        ],
        rest: None,
        answers: &["device_accepted"],
        refusals: &[
            "device_from_pane",
            "invalid_request",
            "device_already_connected",
            "device_limit",
            "device_unknown",
            "hide_unavailable",
        ],
    },
    // What a machine that switched its device here runs once this machine
    // admitted it: each `--project` is a folder of the account that machine
    // had registered on its device, which this machine's own Hide then
    // lists as a project too. It answers how many it lists; a folder that
    // is gone, outside the account's home or refused is left out.
    Spec {
        words: &["device", "projects-ssh"],
        arguments: &[],
        repeats: None,
        needs_one_of: &["--project"],
        options: &[repeated("--project", Text, hide_core::SWITCHED_PROJECTS)],
        rest: None,
        answers: &["device_projects_listed"],
        refusals: &[],
    },
    // The phones paired with this computer (PRD device-connect-iroh D-70),
    // for a computer with no window to open Settings › Devices in. `pair`
    // draws the pairing QR for a person at a terminal outside Hide's panes
    // and waits until a phone scans it; it never prints the link the QR
    // holds, and says each line and refusal as one sentence in the
    // operator's interface language. A program in a pane may list and remove.
    Spec {
        words: &["phone", "pair"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["phone_paired"],
        refusals: &[
            "phone_pair_from_pane",
            "phone_pair_needs_terminal",
            "phone_window_small",
            "phone_limit",
            "phone_pair_ended",
            "mobile_unreachable",
            "relay_certificate_untrusted",
            "mobile_failed",
        ],
    },
    Spec {
        words: &["phone", "list"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["phone_list"],
        refusals: &[],
    },
    // The name this computer shows a phone under, kept beside the one it
    // was paired under; an empty name takes it back. A phone by its id or,
    // when only one phone has it, its name.
    Spec {
        words: &["phone", "rename"],
        arguments: &[
            Arg {
                name: "phone",
                value: Key,
                required: true,
                value_with: None,
            },
            Arg {
                name: "name",
                value: Text,
                required: true,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["phone_renamed"],
        refusals: &[
            "phone_unknown",
            "phone_ambiguous",
            "phone_name_invalid",
            "phone_rename_failed",
        ],
    },
    // A phone by its id or, when only one phone has it, its name.
    Spec {
        words: &["phone", "remove"],
        arguments: &[Arg {
            name: "phone",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &["phone_removed"],
        refusals: &["phone_unknown", "phone_ambiguous"],
    },
    // An agent's reads of and input to the panes of its machine, and its
    // checkout's purpose, instead of Herdr's own commands (PRD
    // engine-bundle-1 D-5, D-13). A read prints the pane's text unless
    // --json asks for the answer line.
    Spec {
        words: &["pane", "read"],
        arguments: &[Arg {
            name: "pane",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            Opt {
                conflicts: &["--source", "--format"],
                ..optional("--lines", Unsigned)
            },
            Opt {
                requires: &["--format"],
                conflicts: &["--lines"],
                ..optional("--source", OneOf(&["visible"]))
            },
            Opt {
                requires: &["--source"],
                conflicts: &["--lines"],
                ..optional("--format", OneOf(&["ansi"]))
            },
            switch("--json"),
        ],
        rest: None,
        answers: &["pane_read"],
        refusals: &[
            "pane_required",
            "lines_out_of_range",
            "pane_unavailable",
            "guest_pane_read",
            "machine_not_permitted",
            "machine_unavailable",
        ],
    },
    Spec {
        words: &["pane", "send"],
        arguments: &[
            Arg {
                name: "pane",
                value: Key,
                required: true,
                value_with: None,
            },
            // No control character, as a key the caller did not name; with
            // `--paste`, line breaks and tabs too.
            Arg {
                name: "text",
                value: Text,
                required: false,
                value_with: Some(("--paste", PasteText)),
            },
        ],
        repeats: None,
        // Text, keys or Enter: each key is pressed in order after the text,
        // then Enter.
        needs_one_of: &["text", "--key", "--enter"],
        options: &[
            repeated(
                "--key",
                OneOf(&hide_core::engine::keys::PaneKey::NAMES),
                hide_core::pane_command::KEYS_LIMIT,
            ),
            switch("--enter"),
            switch("--paste"),
        ],
        rest: None,
        answers: &["pane_sent"],
        refusals: &[
            "pane_required",
            "desk_pane_not_own",
            "nothing_to_send",
            "text_empty",
            "text_invalid",
            "text_too_long",
            "too_many_keys",
            "paste_unsupported",
            "pane_unavailable",
            "pane_asleep",
            "pane_mission_stopped",
            "composer_not_empty",
            "keys_not_sent",
            "send_unconfirmed",
            "operator_typing",
            "guest_pane_keys",
            "machine_not_permitted",
        ],
    },
    Spec {
        words: &["pane", "open"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            Opt {
                name: "--beside",
                value: None,
                values: 0,
                required: true,
                requires: &[],
                conflicts: &[],
                repeats: None,
            },
            switch("--focus"),
        ],
        rest: Some(Rest::Passed(
            "the command the new pane's shell runs, its words joined by spaces into one line",
        )),
        answers: &["pane_opened"],
        refusals: &[
            "pane_required",
            "command_invalid",
            "command_too_long",
            "pane_unavailable",
            "pane_open_unconfirmed",
            "pane_too_narrow",
            "pane_unmeasured",
            "pane_tab_busy",
            "shell_not_ready",
        ],
    },
    Spec {
        words: &["agent", "read"],
        arguments: &[Arg {
            name: "agent",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--lines", Unsigned), switch("--json")],
        rest: None,
        answers: &["pane_read"],
        refusals: &[
            "pane_required",
            "lines_out_of_range",
            "agent_unavailable",
            "target_ambiguous",
            "machine_not_permitted",
            "machine_unavailable",
        ],
    },
    Spec {
        words: &["checkout", "purpose"],
        arguments: &[Arg {
            name: "text",
            value: Text,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["purpose_set"],
        refusals: &[
            "pane_required",
            "purpose_invalid",
            "purpose_too_long",
            "purpose_no_workspace",
            "purpose_checkout_unlisted",
        ],
    },
    // The delete dialog's removal: --force accepts every loss the deletion
    // gate names, --delete-branch takes the local branch with the folder.
    Spec {
        words: &["checkout", "remove"],
        arguments: &[Arg {
            name: "path",
            value: Text,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--delete-branch"), switch("--force")],
        rest: None,
        answers: &["worktree_removed"],
        refusals: &[
            "worktree_remove_unknown",
            "worktree_remove_blocked",
            "worktree_remove_needs_force",
            "worktree_remove_desk_no_force",
            "worktree_remove_branch_unmerged",
            "worktree_remove_branch_kept",
            "worktree_remove_agent_working",
            "worktree_remove_own_checkout",
            "worktree_remove_busy",
            "worktree_remove_unavailable",
            "worktree_remove_stopped",
            "worktree_remove_still_running",
            "worktree_remove_pane_appeared",
            "worktree_remove_changed",
            "worktree_remove_close_failed",
            "worktree_remove_host_failed",
            "worktree_remove_result_unknown",
            "worktree_remove_pending",
        ],
    },
    // --force types the letter into the recipient's input now, even while
    // it works, and is refused, with nothing recorded or typed, while
    // someone's text shows there (PRD engine-bundle-1 D-14). The target
    // `parent` is refused `no_parent` for a sender no agent answers for, and
    // `participant_registering` for the seconds the spawn that started the
    // sender takes to register it. A recipient that moved its conversation
    // to its own background session is refused `target_in_background`.
    Spec {
        words: &["letter", "send"],
        arguments: TARGET,
        repeats: None,
        needs_one_of: &["--body", "--body-file"],
        options: &[
            required("--intent", Key),
            cleared("--body", Body, &["--body-file"]),
            cleared("--body-file", Text, &["--body"]),
            optional("--kind", OneOf(&["request", "block", "report", "progress"])),
            clearing("--now", &["--force"]),
            clearing("--force", &["--now"]),
        ],
        rest: None,
        answers: &["letter", "queued"],
        refusals: &[
            "composer_not_empty",
            "composer_unconfirmed",
            "desk_conversation_only",
            "desk_bot_other_device",
            "desk_not_running",
            "force_target_asleep",
            "machine_not_permitted",
            "no_parent",
            "outbox_full",
            "outbox_unavailable",
            "participant_registering",
            "recipient_not_agent",
            "sender_not_registered",
            "target_in_background",
        ],
    },
    Spec {
        needs_one_of: &["--body", "--body-file"],
        ..spec(
            &["letter", "reply"],
            ID,
            &[
                required("--intent", Key),
                cleared("--body", Body, &["--body-file"]),
                cleared("--body-file", Text, &["--body"]),
            ],
            &["letter"],
        )
    },
    spec(&["letter", "ack"], ID, &[], &["letter"]),
    spec(&["letter", "cancel"], ID, &[], &["letter"]),
    spec(&["letter", "show"], ID, &[], &["letter"]),
    spec(&["inbox"], &[], &[], &["inbox"]),
    spec(&["inbox", "ack"], ID, &[], &["acknowledged"]),
    spec(
        &["watch", "start"],
        TARGET,
        &[optional("--observer", Key), optional("--actor", Key)],
        &["watch"],
    ),
    spec(
        &["watch", "assign"],
        ID,
        &[
            required("--observer", Key),
            optional("--actor", Key),
            optional("--expected-generation", Unsigned),
            Opt {
                name: "--approval",
                value: Some(Approval),
                values: 1,
                required: false,
                requires: &["--expected-generation"],
                conflicts: &[],
                repeats: None,
            },
        ],
        &["watch"],
    ),
    spec(&["watch", "stop"], ID, &[], &["stopped"]),
    spec(&["watch", "list"], &[], &[], &["watch_list"]),
    spec(
        &["agent", "catalog"],
        &[],
        &[optional("--device", Text), switch("--json")],
        &["agent_catalog"],
    ),
    Spec {
        words: &["mission", "create"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            required("--title", Text),
            optional("--scope", OneOf(&["pr", "merge"])),
            optional("--cap", Unsigned),
            optional("--github", Text),
        ],
        rest: None,
        answers: &["mission_created"],
        refusals: &[
            "mission_already_conducting",
            "mission_full",
            "mission_projects_loading",
            "mission_project_unknown",
            "desk_open_thread",
            "mission_thread_project_unknown",
            "mission_thread_session",
            "mission_cap_out_of_range",
        ],
    },
    Spec {
        words: &["mission", "plan"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--mission", Key),
            Opt {
                name: "--file",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &[],
                conflicts: &["--inline"],
                repeats: None,
            },
            Opt {
                name: "--inline",
                value: Some(Json),
                values: 1,
                required: false,
                requires: &[],
                conflicts: &["--file"],
                repeats: None,
            },
            switch("--json"),
        ],
        rest: None,
        answers: &["mission_planned"],
        refusals: &[
            "mission_plan_invalid",
            "mission_not_conductor",
            "mission_closed",
            "mission_cancelled",
            "mission_too_many_nodes",
            "mission_node_in_progress",
            "mission_dependency_unknown",
            "mission_dependency_cycle",
            "mission_dependency_line_unknown",
            "mission_dependency_stack_split",
            "mission_merge_order_stack",
            "mission_paths_unordered",
            "mission_paths_in_other_mission",
            "mission_criteria_missing",
            "mission_criteria_too_many",
            "mission_steps_invalid",
            "mission_checkers_invalid",
            "mission_wait_invalid",
            "mission_destination_invalid",
            "mission_needs_git",
            "mission_repo_unknown",
            "mission_repo_key_invalid",
            "mission_repo_twice",
            "mission_repo_in_use",
            "mission_repos_too_many",
            "mission_operator_merge_invalid",
            "mission_preset_invalid",
            "mission_gate_node_started",
            "mission_gate_after_invalid",
            "mission_gate_operator_only",
            "mission_machine_node_refused",
            "mission_profile_unknown",
        ],
    },
    Spec {
        words: &["mission", "node"],
        arguments: &[Arg {
            name: "node",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--mission", Key),
            optional("--status", OneOf(crate::mission_cli::STATUSES)),
            cleared("--agent-id", Key, &["--no-agent-id"]),
            cleared("--pr", ChangeRequest, &["--no-pr"]),
            cleared("--base-pr", ChangeRequest, &["--no-base-pr"]),
            cleared("--branch", Text, &["--no-branch"]),
            optional("--attempts", Unsigned),
            cleared("--line", Text, &["--no-line"]),
            cleared("--change", Text, &["--no-change"]),
            cleared("--review", Text, &["--no-review"]),
            cleared("--commit", Commit, &["--no-commit"]),
            cleared("--verdict", OneOf(&["pass", "fail"]), &["--no-verdict"]),
            cleared("--checks", Ratio, &["--no-checks"]),
            clearing("--no-agent-id", &["--agent-id"]),
            clearing("--no-pr", &["--pr"]),
            clearing("--no-base-pr", &["--base-pr"]),
            clearing("--no-branch", &["--branch"]),
            clearing("--no-line", &["--line"]),
            clearing("--no-change", &["--change"]),
            clearing("--no-review", &["--review"]),
            clearing("--no-commit", &["--commit"]),
            clearing("--no-verdict", &["--verdict"]),
            clearing("--no-checks", &["--checks"]),
            optional("--reviewer", Key),
            optional("--verifier", Key),
            Opt {
                name: "--hold",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &["--for"],
                conflicts: &["--no-hold"],
                repeats: None,
            },
            Opt {
                name: "--for",
                value: Some(Span),
                values: 1,
                required: false,
                requires: &["--hold"],
                conflicts: &["--no-hold"],
                repeats: None,
            },
            clearing("--no-hold", &["--hold", "--for"]),
        ],
        rest: None,
        answers: &["mission"],
        refusals: &[
            "mission_node_held",
            "mission_node_started",
            "mission_node_finished",
            "mission_gate_before_start",
            "mission_node_unknown",
            "mission_not_conductor",
            "mission_ambiguous",
            "mission_closed",
            "mission_criteria_unmet",
            "mission_checker_is_worker",
            "mission_checker_unknown",
            "agent_ended",
            "agent_unavailable",
            "mission_wait_invalid",
            "mission_machine_node_refused",
            "mission_machine_unavailable",
            "mission_projects_loading",
            "mission_machine_no_repository",
            "mission_commit_invalid",
            "change_request_other_host",
            "change_request_other_repository",
            "change_request_project_unknown",
        ],
    },
    Spec {
        words: &["mission", "record"],
        arguments: &[
            Arg {
                name: "node",
                value: Key,
                required: true,
                value_with: None,
            },
            Arg {
                name: "line",
                value: Key,
                required: true,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--mission", Key),
            Opt {
                name: "--pass",
                value: None,
                values: 0,
                required: false,
                requires: &[],
                conflicts: &["--fail"],
                repeats: None,
            },
            Opt {
                name: "--fail",
                value: None,
                values: 0,
                required: false,
                requires: &[],
                conflicts: &["--pass"],
                repeats: None,
            },
            required("--evidence", Text),
            optional("--summary", Text),
            optional("--commit", Commit),
            switch("--rerun"),
        ],
        rest: None,
        answers: &["mission", "mission_recorded"],
        refusals: &[
            "mission_node_unknown",
            "mission_criterion_unknown",
            "mission_criterion_not_yours",
            "participant_session_changed",
            "participant_registering",
            "participant_unavailable",
            "ledger_unavailable",
            "mission_ambiguous",
            "mission_commit_required",
            "mission_commit_invalid",
            "mission_rerun_spent",
            "mission_relook_spent",
            "mission_evidence_missing",
            "mission_evidence_too_long",
            "mission_summary_invalid",
            "mission_checkout_unknown",
            "mission_closed",
        ],
    },
    Spec {
        words: &["mission", "skip"],
        arguments: &[
            Arg {
                name: "node",
                value: Key,
                required: true,
                value_with: None,
            },
            Arg {
                name: "line",
                value: Key,
                required: true,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--mission", Key),
            required("--reason", Text),
            optional("--decision", Unsigned),
            optional("--follow-up", Key),
        ],
        rest: None,
        answers: &["mission"],
        refusals: &[
            "mission_not_conductor",
            "mission_node_unknown",
            "mission_criterion_unknown",
            "mission_ambiguous",
            "mission_skip_reason_missing",
            "mission_criteria_protected",
            "mission_skip_follow_up_required",
            "mission_follow_up_invalid",
        ],
    },
    Spec {
        words: &["mission", "defect"],
        arguments: &[Arg {
            name: "node",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--mission", Key),
            required("--found-by", Key),
            required("--line", Text),
        ],
        rest: None,
        answers: &["mission"],
        refusals: &[
            "mission_not_conductor",
            "mission_node_unknown",
            "mission_wait_invalid",
            "mission_defects_too_many",
        ],
    },
    Spec {
        words: &["mission", "gate"],
        arguments: &[Arg {
            name: "node",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        // Relay the operator's answer, or show them the gate's screens.
        needs_one_of: &["--pass", "--fix", "--show"],
        options: &[
            optional("--mission", Key),
            Opt {
                name: "--pass",
                value: None,
                values: 0,
                required: false,
                requires: &["--said"],
                conflicts: &["--fix", "--show"],
                repeats: None,
            },
            Opt {
                name: "--fix",
                value: None,
                values: 0,
                required: false,
                requires: &["--said"],
                conflicts: &["--pass", "--show"],
                repeats: None,
            },
            cleared("--said", Text, &["--show"]),
            // A View id or a path the CLI opens as one, up to the core's
            // `missions::VIEW_LINK_LIMIT`.
            Opt {
                name: "--show",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &[],
                conflicts: &["--pass", "--fix", "--said"],
                repeats: Some(16),
            },
        ],
        rest: None,
        answers: &["mission"],
        refusals: &[
            "mission_not_conductor",
            "mission_node_unknown",
            "mission_gate_none",
            "mission_gate_not_open",
            "mission_gate_passed",
            "mission_gate_words_missing",
            "mission_gate_operator_only",
            "mission_closed",
        ],
    },
    spec(
        &["mission", "start"],
        &[],
        &[optional("--mission", Key)],
        &["mission"],
    ),
    spec(
        &["mission", "decide"],
        &[],
        &[
            optional("--mission", Key),
            cleared("--line", Text, &["--clear"]),
            clearing("--clear", &["--line", "--show"]),
            optional("--why", Text),
            optional("--option", Text),
            optional("--recommend", Unsigned),
            // Given more than once like `--option`: the first names the node
            // the decision stopped, the rest the other nodes it is about.
            optional("--node", Key),
            // A View id or a path the CLI opens as one; given more than once
            // like `--option`, up to the core's `missions::VIEW_LINK_LIMIT`.
            optional("--show", Text),
        ],
        &["mission"],
    ),
    spec(
        &["mission", "delay"],
        &[],
        &[
            optional("--mission", Key),
            cleared("--line", Text, &["--clear"]),
            cleared("--for", Span, &["--clear"]),
            clearing("--clear", &["--line", "--for"]),
        ],
        &["mission"],
    ),
    Spec {
        words: &["mission", "close"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--mission", Key),
            required("--as", OneOf(&["done", "merge_wait", "cancelled"])),
            cleared("--report", Text, &["--report-file"]),
            cleared("--report-file", Text, &["--report"]),
        ],
        rest: None,
        answers: &["mission"],
        refusals: &[
            "mission_nodes_unfinished",
            "mission_criteria_unmet",
            "mission_not_started",
            "mission_cancelled",
        ],
    },
    spec(
        &["mission", "reopen"],
        &[],
        &[optional("--mission", Key)],
        &["mission"],
    ),
    // A person's title for the mission, or with --node one of its nodes, on
    // every screen until a plan gives another; --clear goes back to the
    // plan's (with-hide/hide#3465).
    Spec {
        words: &["mission", "rename"],
        arguments: &[Arg {
            name: "title",
            value: Text,
            required: false,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &["title", "--clear"],
        options: &[
            optional("--mission", Key),
            optional("--node", Key),
            clearing("--clear", &["title"]),
        ],
        rest: None,
        answers: &["mission"],
        refusals: &[
            "mission_title_invalid",
            "mission_node_unknown",
            "mission_none",
            "mission_not_conductor",
            "mission_unknown",
            "mission_closed",
            "mission_cancelled",
        ],
    },
    Spec {
        words: &["mission", "take"],
        arguments: ID,
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--handover", Text)],
        rest: None,
        answers: &["mission"],
        refusals: &[
            "mission_conducted",
            "mission_cancelled",
            "mission_other_project",
            "mission_thread_session",
        ],
    },
    // The mission as text, or one node of it with its worker's newest
    // letters; --json prints the answer line (with-hide/hide-private#552).
    Spec {
        words: &["mission", "show"],
        arguments: &[Arg {
            name: "node",
            value: Key,
            required: false,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--mission", Key), switch("--json")],
        rest: None,
        answers: &["mission", "mission_node"],
        refusals: &["mission_node_unknown", "mission_ambiguous"],
    },
    spec(&["mission", "list"], &[], &[], &["mission_list"]),
    spec(&["mission", "settings"], &[], &[], &["mission_settings"]),
    Spec {
        words: &["automation", "add"],
        arguments: &[],
        repeats: None,
        // The agent each run starts, or the bot each time writes to (PRD bot-automation B7).
        needs_one_of: &["--kind", "--bot"],
        options: &[
            required("--name", Text),
            required("--brief", Body),
            // A wait (`--wait-…`) takes its place; the command refuses
            // neither.
            cleared(
                "--schedule",
                Text,
                &["--wait-pr", "--wait-branch", "--wait-mission", "--wait-run"],
            ),
            wait_target(
                "--wait-pr",
                Unsigned,
                &[
                    "--schedule",
                    "--wait-branch",
                    "--wait-mission",
                    "--wait-run",
                ],
            ),
            wait_target(
                "--wait-branch",
                Key,
                &["--schedule", "--wait-pr", "--wait-mission", "--wait-run"],
            ),
            wait_target(
                "--wait-mission",
                Key,
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-run"],
            ),
            wait_target(
                "--wait-run",
                Text,
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--ci",
                None,
                &["--wait-pr"],
                &[
                    "--schedule",
                    "--wait-branch",
                    "--wait-mission",
                    "--wait-run",
                ],
            ),
            wait_beside(
                "--node",
                Some(Key),
                &["--wait-mission"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-run"],
            ),
            wait_beside(
                "--every",
                Some(RunSpan),
                &["--wait-run"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--timeout",
                Some(RunSpan),
                &["--wait-run"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--repeat",
                None,
                &[],
                &["--schedule", "--wait-branch", "--wait-mission"],
            ),
            optional("--kind", Text),
            Opt {
                name: "--bot",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &[],
                conflicts: &["--worktree"],
                repeats: None,
            },
            // A bot automation's pick takes a profile too (mission-132).
            Opt {
                name: "--profile",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &["--kind"],
                conflicts: &[],
                repeats: None,
            },
            Opt {
                name: "--model",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &["--kind"],
                conflicts: &[],
                repeats: None,
            },
            Opt {
                name: "--effort",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &["--kind"],
                conflicts: &[],
                repeats: None,
            },
            optional("--repo", Text),
            Opt {
                name: "--worktree",
                value: None,
                values: 0,
                required: false,
                requires: &["--repo"],
                conflicts: &["--bot"],
                repeats: None,
            },
            switch("--run-now"),
            Opt {
                value: Some(NOTIFY),
                conflicts: &["--worktree"],
                ..bot_keep("--notify", &["--bot"])
            },
            Opt {
                conflicts: &["--until-done", "--worktree"],
                ..bot_keep("--until", &["--bot"])
            },
            Opt {
                conflicts: &["--until", "--worktree"],
                ..bot_keep("--until-done", &["--bot"])
            },
            Opt {
                conflicts: &["--worktree"],
                ..bot_keep("--method", &["--bot"])
            },
            Opt {
                repeats: Some(hide_core::automations::METHOD_STEPS_CAP),
                conflicts: &["--worktree"],
                ..bot_keep("--method-step", &["--method", "--bot"])
            },
            Opt {
                conflicts: &["--worktree"],
                ..bot_keep("--method-miss", &["--method", "--bot"])
            },
        ],
        rest: None,
        answers: &["automation"],
        refusals: AUTOMATION_DRAFT_REFUSALS,
    },
    // A bot's draft card on the reply it writes, which the operator
    // finishes with one press (round-3 카드): an add that may leave its
    // schedule out, made only from a bot's thread while its turn goes.
    Spec {
        words: &["automation", "draft"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            required("--name", Text),
            required("--brief", Body),
            required("--bot", Text),
            cleared(
                "--schedule",
                Text,
                &["--wait-pr", "--wait-branch", "--wait-mission", "--wait-run"],
            ),
            wait_target(
                "--wait-pr",
                Unsigned,
                &[
                    "--schedule",
                    "--wait-branch",
                    "--wait-mission",
                    "--wait-run",
                ],
            ),
            wait_target(
                "--wait-branch",
                Key,
                &["--schedule", "--wait-pr", "--wait-mission", "--wait-run"],
            ),
            wait_target(
                "--wait-mission",
                Key,
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-run"],
            ),
            wait_target(
                "--wait-run",
                Text,
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--ci",
                None,
                &["--wait-pr"],
                &[
                    "--schedule",
                    "--wait-branch",
                    "--wait-mission",
                    "--wait-run",
                ],
            ),
            wait_beside(
                "--node",
                Some(Key),
                &["--wait-mission"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-run"],
            ),
            wait_beside(
                "--every",
                Some(RunSpan),
                &["--wait-run"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--timeout",
                Some(RunSpan),
                &["--wait-run"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--repeat",
                None,
                &[],
                &["--schedule", "--wait-branch", "--wait-mission"],
            ),
            optional("--kind", Text),
            bot_keep("--profile", &["--kind"]),
            bot_keep("--model", &["--kind"]),
            bot_keep("--effort", &["--kind"]),
            optional("--repo", Text),
            Opt {
                value: Some(NOTIFY),
                ..bot_keep("--notify", &[])
            },
            Opt {
                conflicts: &["--until-done"],
                ..bot_keep("--until", &[])
            },
            Opt {
                conflicts: &["--until"],
                ..bot_keep("--until-done", &[])
            },
            bot_keep("--method", &[]),
            Opt {
                repeats: Some(hide_core::automations::METHOD_STEPS_CAP),
                ..bot_keep("--method-step", &["--method"])
            },
            bot_keep("--method-miss", &["--method"]),
        ],
        rest: None,
        answers: &["automation_draft"],
        refusals: AUTOMATION_DRAFT_REFUSALS,
    },
    spec(&["automation", "list"], &[], &[], &["automation_list"]),
    automation_by_id(&["automation", "show"], &["automation"]),
    Spec {
        refusals: &[
            "automation_unknown",
            "automation_running",
            "automation_changed_unread",
        ],
        ..automation_by_id(&["automation", "run"], &["automation"])
    },
    Spec {
        refusals: &[
            "automation_unknown",
            "automation_done",
            "automation_changed_unread",
        ],
        ..automation_by_id(&["automation", "pause"], &["automation"])
    },
    Spec {
        refusals: &["automation_unknown", "automation_changed_unread"],
        ..automation_by_id(&["automation", "resume"], &["automation"])
    },
    Spec {
        words: &["automation", "edit"],
        arguments: AUTOMATION_ID,
        repeats: None,
        needs_one_of: &[
            "--name",
            "--brief",
            "--schedule",
            "--kind",
            "--repo",
            "--no-repo",
            "--worktree",
            "--no-worktree",
            "--bot",
            "--no-bot",
            "--notify",
            "--until",
            "--until-done",
            "--no-until",
            "--method",
            "--no-method",
            "--wait-pr",
            "--wait-branch",
            "--wait-mission",
            "--wait-run",
        ],
        options: &[
            optional("--name", Text),
            optional("--brief", Body),
            cleared(
                "--schedule",
                Text,
                &["--wait-pr", "--wait-branch", "--wait-mission", "--wait-run"],
            ),
            wait_target(
                "--wait-pr",
                Unsigned,
                &[
                    "--schedule",
                    "--wait-branch",
                    "--wait-mission",
                    "--wait-run",
                ],
            ),
            wait_target(
                "--wait-branch",
                Key,
                &["--schedule", "--wait-pr", "--wait-mission", "--wait-run"],
            ),
            wait_target(
                "--wait-mission",
                Key,
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-run"],
            ),
            wait_target(
                "--wait-run",
                Text,
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--ci",
                None,
                &["--wait-pr"],
                &[
                    "--schedule",
                    "--wait-branch",
                    "--wait-mission",
                    "--wait-run",
                ],
            ),
            wait_beside(
                "--node",
                Some(Key),
                &["--wait-mission"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-run"],
            ),
            wait_beside(
                "--every",
                Some(RunSpan),
                &["--wait-run"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--timeout",
                Some(RunSpan),
                &["--wait-run"],
                &["--schedule", "--wait-pr", "--wait-branch", "--wait-mission"],
            ),
            wait_beside(
                "--repeat",
                None,
                &[],
                &["--schedule", "--wait-branch", "--wait-mission"],
            ),
            optional("--kind", Text),
            Opt {
                name: "--bot",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &[],
                conflicts: &["--no-bot", "--no-repo", "--worktree", "--no-worktree"],
                repeats: None,
            },
            Opt {
                name: "--no-bot",
                value: None,
                values: 0,
                required: false,
                requires: &["--kind"],
                conflicts: &["--bot"],
                repeats: None,
            },
            // A bot automation's pick takes a profile too (mission-132).
            Opt {
                name: "--profile",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &["--kind"],
                conflicts: &[],
                repeats: None,
            },
            Opt {
                name: "--model",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &["--kind"],
                conflicts: &[],
                repeats: None,
            },
            Opt {
                name: "--effort",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &["--kind"],
                conflicts: &[],
                repeats: None,
            },
            cleared("--repo", Text, &["--no-repo"]),
            clearing("--no-repo", &["--repo", "--bot"]),
            clearing("--worktree", &["--no-worktree", "--bot"]),
            clearing("--no-worktree", &["--worktree", "--bot"]),
            Opt {
                value: Some(NOTIFY),
                ..bot_keep("--notify", &[])
            },
            cleared("--until", Text, &["--until-done", "--no-until"]),
            cleared("--until-done", Text, &["--until", "--no-until"]),
            clearing("--no-until", &["--until", "--until-done"]),
            cleared("--method", Text, &["--no-method"]),
            Opt {
                repeats: Some(hide_core::automations::METHOD_STEPS_CAP),
                ..bot_keep("--method-step", &["--method"])
            },
            bot_keep("--method-miss", &["--method"]),
            clearing(
                "--no-method",
                &["--method", "--method-step", "--method-miss"],
            ),
        ],
        rest: None,
        answers: &["automation"],
        refusals: AUTOMATION_DRAFT_REFUSALS,
    },
    automation_by_id(&["automation", "remove"], &["automation_removed"]),
    // A bot run tells how it ended (round-3 decision 4): only an agent in
    // a bot's thread, whose run it is, makes it.
    Spec {
        words: &["automation", "report"],
        arguments: &[Arg {
            name: "outcome",
            value: OneOf(&["found", "nothing", "unchecked", "done"]),
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--note", Text)],
        rest: None,
        answers: &["automation"],
        refusals: &[
            "automation_report_no_run",
            "automation_report_not_until_done",
            "automation_note_invalid",
        ],
    },
    Spec {
        words: &["automation", "preview"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[required("--schedule", Text)],
        rest: None,
        answers: &["automation_preview"],
        refusals: AUTOMATION_SCHEDULE_REFUSALS,
    },
    Spec {
        words: &["wait", "pr"],
        arguments: &[Arg {
            name: "number",
            value: Unsigned,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--ci"), optional("--for", Deadline)],
        rest: None,
        answers: &["wait"],
        refusals: WAIT_REFUSALS,
    },
    Spec {
        words: &["wait", "branch"],
        arguments: &[Arg {
            name: "name",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--for", Deadline)],
        rest: None,
        answers: &["wait"],
        refusals: WAIT_REFUSALS,
    },
    Spec {
        words: &["wait", "mission"],
        arguments: &[Arg {
            name: "mission",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--node", Key), optional("--for", Deadline)],
        rest: None,
        answers: &["wait"],
        refusals: WAIT_REFUSALS,
    },
    Spec {
        words: &["wait", "memory"],
        arguments: &[Arg {
            name: "size",
            value: Size,
            required: false,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[optional("--for", Deadline)],
        rest: None,
        answers: &["wait"],
        refusals: WAIT_REFUSALS,
    },
    Spec {
        words: &["wait", "run"],
        arguments: &[Arg {
            name: "command",
            value: Text,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--every", RunSpan),
            optional("--timeout", RunSpan),
            optional("--for", Deadline),
        ],
        rest: None,
        answers: &["wait"],
        refusals: WAIT_REFUSALS,
    },
    Spec {
        words: &["wait", "list"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["wait_list"],
        refusals: &["wait_agent_unregistered"],
    },
    Spec {
        words: &["wait", "cancel"],
        arguments: &[Arg {
            name: "wait",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["wait_cancelled"],
        refusals: &["wait_unknown", "wait_not_yours", "wait_agent_unregistered"],
    },
    Spec {
        words: &["task", "set"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            Opt {
                name: "--file",
                value: Some(Text),
                values: 1,
                required: false,
                requires: &[],
                conflicts: &["--inline"],
                repeats: None,
            },
            Opt {
                name: "--inline",
                value: Some(Json),
                values: 1,
                required: false,
                requires: &[],
                conflicts: &["--file"],
                repeats: None,
            },
            // `--ask [why]`: the reason may follow as the next word.
            switch("--ask"),
            optional("--reason", Text),
            switch("--json"),
        ],
        rest: None,
        answers: &["plan"],
        refusals: &[
            "plan_invalid",
            "plan_order_refused",
            "plan_too_large",
            "plan_full",
            "plan_unavailable",
            "plan_session_unknown",
            "plan_evidence_missing",
            "plan_pr_not_yours",
            "plan_pr_unconfirmed",
            "plan_file_outside",
            "plan_file_missing",
            "plan_file_unconfirmed",
            "plan_report_missing",
        ],
    },
    Spec {
        words: &["task", "node"],
        arguments: &[Arg {
            name: "key",
            value: Key,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            // `done` first: the sample takes the first value, and --pr and
            // --file go with --status done only.
            optional(
                "--status",
                OneOf(&["done", "planned", "working", "dropped"]),
            ),
            optional("--line", Text),
            cleared("--pr", ChangeRequest, &["--file"]),
            cleared("--file", Text, &["--pr"]),
        ],
        rest: None,
        answers: &["plan"],
        refusals: &[
            "plan_missing",
            "plan_node_unknown",
            "plan_order_refused",
            "plan_evidence_missing",
            "plan_pr_not_yours",
            "plan_pr_unconfirmed",
            "plan_file_outside",
            "plan_file_missing",
            "plan_file_unconfirmed",
            "plan_report_missing",
            "change_request_other_host",
            "change_request_other_repository",
            "change_request_project_unknown",
        ],
    },
    Spec {
        words: &["task", "approve"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["plan"],
        refusals: &["plan_missing", "plan_not_yours", "plan_agent_unknown"],
    },
    Spec {
        words: &["task", "drop"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["plan"],
        refusals: &["plan_not_yours", "plan_agent_unknown"],
    },
    Spec {
        words: &["task", "show"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[],
        rest: None,
        answers: &["plan"],
        refusals: &["plan_agent_unknown"],
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(
            &["todo", "list"],
            &[],
            &[
                cleared("--repo", Text, &["--no-repo"]),
                clearing("--no-repo", &["--repo"]),
                switch("--json"),
            ],
            &["todo_list"],
        )
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(
            &["todo", "show"],
            &[Arg {
                name: "id",
                value: Text,
                required: false,
                value_with: None,
            }],
            &[switch("--json")],
            &["todo"],
        )
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(
            &["todo", "add"],
            &[Arg {
                name: "title",
                value: Text,
                required: true,
                value_with: None,
            }],
            &[
                cleared("--repo", Text, &["--no-repo"]),
                clearing("--no-repo", &["--repo"]),
                cleared("--work", Any, &["--work-file"]),
                cleared("--work-file", Text, &["--work"]),
                cleared("--memo", Any, &["--memo-file"]),
                cleared("--memo-file", Text, &["--memo"]),
                optional("--criterion", Any),
                switch("--json"),
            ],
            &["todo"],
        )
    },
    Spec {
        needs_one_of: &[
            "--title",
            "--repo",
            "--no-repo",
            "--work",
            "--work-file",
            "--memo",
            "--memo-file",
            "--criterion",
        ],
        refusals: TODO_REFUSALS,
        ..spec(
            &["todo", "edit"],
            TODO_ID,
            &[
                optional("--title", Text),
                cleared("--repo", Text, &["--no-repo"]),
                clearing("--no-repo", &["--repo"]),
                cleared("--work", Any, &["--work-file"]),
                cleared("--work-file", Text, &["--work"]),
                cleared("--memo", Any, &["--memo-file"]),
                cleared("--memo-file", Text, &["--memo"]),
                optional("--criterion", Any),
                switch("--json"),
            ],
            &["todo"],
        )
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(
            &["todo", "start"],
            TODO_ID,
            &[
                optional("--kind", Text),
                optional("--profile", Text),
                optional("--model", Text),
                optional("--effort", Text),
                cleared("--brief", Body, &["--brief-file"]),
                cleared("--brief-file", Text, &["--brief"]),
                switch("--no-worktree"),
                switch("--json"),
            ],
            &["todo"],
        )
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(&["todo", "stop"], TODO_ID, &[switch("--json")], &["todo"])
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(&["todo", "tell"], TODO_ID, &[switch("--json")], &["todo"])
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(
            &["todo", "criterion"],
            &[Arg {
                name: "line",
                value: Text,
                required: true,
                value_with: None,
            }],
            &[switch("--json")],
            &["todo"],
        )
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(
            &["todo", "done"],
            &[Arg {
                name: "id",
                value: Text,
                required: false,
                value_with: None,
            }],
            &[
                cleared("--because", Body, &["--because-file"]),
                cleared("--because-file", Text, &["--because"]),
                switch("--json"),
            ],
            &["todo"],
        )
    },
    Spec {
        refusals: TODO_REFUSALS,
        ..spec(&["todo", "reopen"], TODO_ID, &[switch("--json")], &["todo"])
    },
    // `browser`, `file`, `diff`, `view`, `links`, `session` and `memory`:
    // their words, arguments and options, and their topics' envelopes. They
    // name no answer schema yet (`docs/delivery/commands.md`).
    spec(
        &["browser", "open"],
        &[Arg {
            name: "url-or-path",
            value: Text,
            required: true,
            value_with: None,
        }],
        &[
            switch("--wait"),
            optional("--repo", Text),
            optional("--request-id", Key),
        ],
        &[],
    ),
    spec(
        &["browser", "connect"],
        &[],
        &[optional("--display", Key)],
        &[],
    ),
    browser_spec(&["browser", "snapshot"], DISPLAY, &[], BROWSER_SNAPSHOT),
    browser_spec(
        &["browser", "click"],
        BROWSER_TARGET,
        &["target", "--text", "--xy"],
        BROWSER_CLICK,
    ),
    browser_spec(
        &["browser", "fill"],
        &[
            DISPLAY_ARG,
            Arg {
                name: "ref",
                value: Ref,
                required: true,
                value_with: None,
            },
            Arg {
                name: "text",
                value: Any,
                required: true,
                value_with: None,
            },
        ],
        &[],
        &[VERIFY, NO_VERIFY],
    ),
    browser_spec(
        &["browser", "type"],
        &[
            DISPLAY_ARG,
            Arg {
                name: "text",
                value: Filled,
                required: true,
                value_with: None,
            },
        ],
        &[],
        &[VERIFY, NO_VERIFY],
    ),
    browser_spec(
        &["browser", "press"],
        &[
            DISPLAY_ARG,
            Arg {
                name: "key",
                value: Any,
                required: true,
                value_with: None,
            },
        ],
        &[],
        &[VERIFY, NO_VERIFY],
    ),
    browser_spec(
        &["browser", "hover"],
        BROWSER_TARGET,
        &["target", "--xy"],
        BROWSER_HOVER,
    ),
    browser_spec(
        &["browser", "drag"],
        &[
            DISPLAY_ARG,
            Arg {
                name: "from",
                value: REF_OR_POINT,
                required: true,
                value_with: None,
            },
            Arg {
                name: "to",
                value: REF_OR_POINT,
                required: true,
                value_with: None,
            },
        ],
        &[],
        BROWSER_DRAG,
    ),
    browser_spec(
        &["browser", "scroll"],
        &[
            DISPLAY_ARG,
            Arg {
                name: "target",
                value: UP_DOWN_OR_REF,
                required: true,
                value_with: None,
            },
        ],
        &[],
        &[VERIFY, NO_VERIFY],
    ),
    browser_spec(
        &["browser", "wait"],
        DISPLAY,
        &["--text", "--selector"],
        BROWSER_WAIT,
    ),
    browser_spec(
        &["browser", "screenshot"],
        &[
            DISPLAY_ARG,
            Arg {
                name: "path",
                value: Filled,
                required: true,
                value_with: None,
            },
        ],
        &[],
        &[optional("--ref", Ref), KEPT_VERIFY],
    ),
    browser_spec(
        &["browser", "eval"],
        &[
            DISPLAY_ARG,
            Arg {
                name: "expression",
                value: Filled,
                required: true,
                value_with: None,
            },
        ],
        &[],
        &[KEPT_VERIFY],
    ),
    browser_spec(
        &["browser", "console"],
        DISPLAY,
        &[],
        &[KEPT_VERIFY, switch("--json")],
    ),
    browser_spec(
        &["browser", "network"],
        DISPLAY,
        &[],
        &[KEPT_VERIFY, switch("--json")],
    ),
    spec(&["file", "open"], PATH, FILE_OPEN, &[]),
    spec(&["diff", "open"], PATH, VIEW_OPEN, &[]),
    spec(
        &["view", "list"],
        &[],
        &[optional("--session", Session)],
        &[],
    ),
    spec(&["view", "show"], VIEW_ID, &[], &[]),
    spec(
        &["view", "select"],
        VIEW_ID,
        &[optional("--request-id", Key)],
        &[],
    ),
    spec(
        &["view", "close"],
        VIEW_ID,
        &[optional("--request-id", Key)],
        &[],
    ),
    spec(
        &["view", "split"],
        VIEW_ID,
        &[
            required("--area", Key),
            required("--edge", OneOf(&["left", "right", "up", "down"])),
            optional("--request-id", Key),
        ],
        &[],
    ),
    spec(
        &["view", "move"],
        VIEW_ID,
        &[
            required("--area", Key),
            required("--index", Unsigned),
            optional("--request-id", Key),
        ],
        &[],
    ),
    spec(
        &["links", "pr"],
        &[Arg {
            name: "pr",
            value: ChangeRequest,
            required: true,
            value_with: None,
        }],
        &[switch("--all-projects")],
        &[],
    ),
    spec(
        &["links", "issue"],
        &[Arg {
            name: "issue",
            value: Issue,
            required: true,
            value_with: None,
        }],
        &[switch("--all-projects")],
        &[],
    ),
    spec(
        &["links", "branch"],
        &[Arg {
            name: "branch",
            value: Key,
            required: true,
            value_with: None,
        }],
        &[switch("--all-projects")],
        &[],
    ),
    spec(
        &["links", "session"],
        &[Arg {
            name: "session",
            value: Key,
            required: true,
            value_with: None,
        }],
        &[switch("--all-projects")],
        &[],
    ),
    spec(
        &["session", "list"],
        &[],
        &[
            optional("--since", Period),
            optional("--limit", Unsigned32),
            switch("--json"),
        ],
        &[],
    ),
    spec(&["session", "show"], ID, &[switch("--json")], &[]),
    Spec {
        words: &["session", "read"],
        arguments: ID,
        repeats: None,
        needs_one_of: &["--request", "--from", "--at"],
        options: &[
            Opt {
                conflicts: &["--from", "--at"],
                ..optional("--request", Unsigned32)
            },
            Opt {
                conflicts: &["--request", "--at"],
                ..optional("--from", Unsigned32)
            },
            Opt {
                conflicts: &["--request", "--from"],
                ..optional("--at", Unsigned)
            },
            optional("--events", Unsigned32),
            switch("--json"),
        ],
        rest: None,
        answers: &[],
        refusals: &[],
    },
    // The session's one name, as the operator's Rename… gives it, on every
    // screen that shows the session; `--clear` goes back to its automatic
    // name (`hide_core::session_names`).
    Spec {
        words: &["session", "rename"],
        arguments: &[
            Arg {
                name: "id",
                value: Key,
                required: true,
                value_with: None,
            },
            Arg {
                name: "name",
                value: Text,
                required: false,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &["name", "--clear"],
        options: &[clearing("--clear", &["name"]), switch("--json")],
        rest: None,
        answers: &[],
        refusals: &["name_too_long", "name_invalid", "names_full"],
    },
    spec(
        &["thread", "list"],
        &[],
        &[optional("--limit", Unsigned32), switch("--json")],
        &["desk_thread_list"],
    ),
    spec(
        &["thread", "search"],
        &[Arg {
            name: "words",
            value: Text,
            required: true,
            value_with: None,
        }],
        &[
            optional("--bot", Text),
            optional("--device", Text),
            optional("--cursor", Text),
            switch("--json"),
        ],
        &["desk_thread_search"],
    ),
    spec(
        &["thread", "read"],
        &[Arg {
            name: "thread",
            value: Thread,
            required: true,
            value_with: None,
        }],
        &[
            Opt {
                conflicts: &["--before"],
                ..optional("--after", Unsigned)
            },
            Opt {
                conflicts: &["--after"],
                ..optional("--before", Unsigned)
            },
            optional("--device", Text),
            switch("--json"),
        ],
        &[],
    ),
    Spec {
        words: &["thread", "open"],
        arguments: &[],
        repeats: None,
        needs_one_of: &[],
        options: &[
            required("--brief", Body),
            required("--intent", Key),
            switch("--json"),
        ],
        rest: None,
        answers: &[],
        refusals: &[
            "desk_conversation_only",
            "desk_not_running",
            "no_agent",
            "agent_not_ready",
            "desk_threads_unreadable",
            "desk_conversation_unreadable",
            "item_not_found",
            "intent_conflict",
            "desk_bot_posts_full",
            "desk_command_left_out",
            "message_size",
            "desk_posts_full",
            "desk_thread_unsaved",
        ],
    },
    Spec {
        words: &["thread", "stop"],
        arguments: &[Arg {
            name: "thread",
            value: Thread,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &[],
        refusals: &[
            "desk_conversation_only",
            "desk_not_running",
            "desk_thread_unsaved",
            "thread_not_found",
            "desk_thread_taken",
        ],
    },
    // A Hide Bot thread's agent asks the operator in its own thread: a card
    // there and one bot line in Needs You until they answer (PRD Hide Bot 2
    // B18); `--option` repeats like `mission decide`'s.
    Spec {
        words: &["thread", "ask"],
        arguments: &[Arg {
            name: "question",
            value: Body,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            repeated("--option", Text, hide_core::DESK_ASK_OPTIONS_MAX),
            optional("--pane", Text),
            optional("--thread", Thread),
            switch("--no-result"),
            switch("--json"),
        ],
        rest: None,
        answers: &[],
        refusals: &[
            "desk_ask_not_bot",
            "desk_ask_not_lead",
            "desk_pane_not_own",
            "desk_ask_unsaved",
            "desk_ask_full",
            "desk_ask_stands",
            "desk_ask_put_away",
            "desk_ask_not_waiting",
            "desk_ask_other_device",
            "thread_not_found",
        ],
    },
    // A bot's main conversation passes the operator's own words, those of
    // the message it answers now, to a question over their message box, by
    // the name that message gave it.
    Spec {
        words: &["thread", "answer"],
        arguments: &[Arg {
            name: "question",
            value: Question,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[switch("--json")],
        rest: None,
        answers: &[],
        refusals: &[
            "desk_conversation_only",
            "desk_not_running",
            "desk_answer_not_bot",
            "desk_answer_no_words",
            "desk_answer_on_card",
            "desk_ask_not_waiting",
            "desk_queued_full",
            "desk_thread_unsaved",
            "message_size",
            "thread_not_found",
            "no_agent",
            "agent_not_ready",
            "attachments",
            "mentions",
        ],
    },
    // A bot wakes another bot by its id with a message (PRD
    // bot-to-bot-talk): from its room conversation it opens a thread that
    // bot leads, or speaks in one that room opened (`--thread`); from a
    // thread's seat, in that thread. Each call costs one from the talk's
    // count, the same `--intent` once.
    Spec {
        words: &["thread", "call"],
        arguments: &[Arg {
            name: "bot",
            value: Text,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: &[
            optional("--device", Text),
            required("--body", Body),
            required("--intent", Key),
            optional("--thread", Thread),
            optional("--expect", Text),
            switch("--json"),
        ],
        rest: None,
        answers: &[],
        refusals: &[
            "desk_conversation_only",
            "desk_not_running",
            "desk_bot_unknown",
            "desk_call_self",
            "desk_call_not_lead",
            "desk_thread_bots_full",
            "desk_talk_off",
            "desk_talk_used_up",
            "desk_talk_none",
            "thread_not_found",
            "intent_conflict",
            "desk_bot_posts_full",
            "desk_posts_full",
            "desk_threads_unreadable",
            "desk_conversation_unreadable",
            "message_size",
            "desk_thread_unsaved",
            "machine_unavailable",
            "machine_not_permitted",
            "update_needed",
            "desk_call_third_device",
            "desk_queued_full",
        ],
    },
    spec(&["memory", "show"], CARD, &[switch("--json")], &[]),
    spec(&["memory", "search"], WORDS, &[], &[]),
    spec(&["memory", "add"], TEXT, &[], &[]),
    spec(&["memory", "forget"], CARD, &[switch("--json")], &[]),
    spec(&["memory", "undo"], CARD, &[switch("--json")], &[]),
    spec(
        &["memory", "placed"],
        &[
            CARD_ARG,
            Arg {
                name: "path",
                value: Word,
                required: true,
                value_with: None,
            },
        ],
        &[switch("--json")],
        &[],
    ),
    spec(
        &["memory", "building"],
        &[
            CARD_ARG,
            Arg {
                name: "branch",
                value: Word,
                required: true,
                value_with: None,
            },
            Arg {
                name: "path",
                value: Word,
                required: true,
                value_with: None,
            },
        ],
        &[switch("--json")],
        &[],
    ),
    spec(&["memory", "unbuilt"], CARD_AND_REASON, &[], &[]),
    spec(&["memory", "outdated"], CARD_AND_REASON, &[], &[]),
    spec(&["memory", "skipped"], CARD_AND_REASON, &[], &[]),
    spec(&["memory", "stale"], CARD_AND_REASON, &[], &[]),
    spec(&["memory", "release"], CARD, &[switch("--json")], &[]),
    spec(&["memory", "recheck"], CARD, &[switch("--json")], &[]),
    // `hide app`: read and act inside another desktop app's window through the
    // desktop host (mission-156 round 2).
    spec(&["app", "read"], &[], APP_BASE_OPTIONS, &[]),
    Spec {
        words: &["app", "fill"],
        arguments: &[
            APP_REF_ARG,
            Arg {
                name: "text",
                value: Any,
                required: true,
                value_with: None,
            },
        ],
        repeats: None,
        needs_one_of: &[],
        options: APP_FILL_OPTIONS,
        rest: Some(Rest::Arguments),
        answers: &[],
        refusals: &[],
    },
    Spec {
        words: &["app", "click"],
        arguments: &[Arg {
            name: "ref",
            value: Ref,
            required: false,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &["ref", "--xy"],
        options: APP_CLICK_OPTIONS,
        rest: None,
        answers: &[],
        refusals: &[],
    },
    spec(&["app", "screenshot"], &[], APP_BASE_OPTIONS, &[]),
    spec(
        &["app", "scroll"],
        &[Arg {
            name: "target",
            value: DIRECTION_OR_REF,
            required: true,
            value_with: None,
        }],
        APP_SCROLL_OPTIONS,
        &[],
    ),
    Spec {
        words: &["app", "type"],
        arguments: &[Arg {
            name: "text",
            value: Text,
            required: true,
            value_with: None,
        }],
        repeats: None,
        needs_one_of: &[],
        options: APP_REF_OPTIONS,
        rest: Some(Rest::Arguments),
        answers: &[],
        refusals: &[],
    },
    spec(
        &["app", "press"],
        &[Arg {
            name: "key",
            value: Text,
            required: true,
            value_with: None,
        }],
        APP_PRESS_OPTIONS,
        &[],
    ),
    spec(
        &["app", "note"],
        &[Arg {
            name: "line",
            value: Text,
            required: true,
            value_with: None,
        }],
        APP_BASE_OPTIONS,
        &[],
    ),
];

/// A topic inside a topic: its next word is the command's verb.
const SUBTOPICS: &[&[&str]] = &[&["agent", "profile"], &["device", "leftover"]];

/// What each verb of the table means, one line each: a command's verb is
/// the word after its topic (`SUBTOPICS`). A new verb adds its line here,
/// saying what none of the others says; reach first for `list`, `show`,
/// `add`, `edit`, `remove` and the pairs (`hided/AGENTS.md`, Shape). The
/// tests fail on a verb of the table that is not here and on a line no
/// command uses.
pub const VERBS: &[(&str, &str)] = &[
    (
        "accept-ssh",
        "between two Hides: take the asking machine's key over SSH",
    ),
    ("ack", "mark a letter read"),
    (
        "ask",
        "put a question to the operator and wait for their answer",
    ),
    ("answer", "pass the operator's own words to a question"),
    ("add", "add a thing to the topic's list"),
    ("address", "set the address a device is reached at"),
    ("adopt", "take over an agent whose parent has ended"),
    ("allow", "let a waiting device pair with this one"),
    ("approve", "approve a plan that waits for review"),
    ("archive", "close an ended agent's pane and keep its record"),
    (
        "ask-human",
        "ask the operator for a step only a person takes",
    ),
    ("assign", "give a watch to an observer"),
    ("branch", "wait for a branch, or read what links to one"),
    ("building", "say which branch builds a card's decision"),
    (
        "call",
        "wake another Hide Bot bot with a message, counted in its thread's talk",
    ),
    (
        "cancel",
        "withdraw a letter or a wait before it is answered",
    ),
    (
        "carry",
        "between two Hides: carry a call to the other machine",
    ),
    ("catalog", "list what can be started, for choosing"),
    (
        "click",
        "click an element or a point of a page or an app window",
    ),
    ("close", "end a mission with its outcome, or close a View"),
    ("connect", "attach a page's display for driving"),
    ("console", "show a page's console messages"),
    ("create", "create a mission"),
    (
        "criterion",
        "write when the to-do you were handed is done, where the operator left it blank",
    ),
    ("decide", "put a decision in front of the operator"),
    ("default", "make a profile the agent's default"),
    ("defect", "record a defect one node found in another"),
    ("delay", "say why a mission waits, and until when"),
    ("done", "say a thing is done, with what you saw"),
    (
        "drag",
        "drag from one element or point of a page to another",
    ),
    (
        "draft",
        "put a draft on a bot's reply for the operator to finish",
    ),
    ("drop", "drop a plan"),
    ("edit", "change fields of a thing"),
    ("end", "end an agent"),
    ("eval", "run an expression in a page"),
    ("fill", "put text in a field of a page or an app window"),
    ("fold-ask", "fold an ask that was answered elsewhere"),
    ("forget", "forget a card; undo brings it back"),
    ("gate", "record the operator's word on a node's gate"),
    (
        "hover",
        "move the pointer over an element or a point of a page",
    ),
    ("issue", "read what links to an issue"),
    ("join", "connect a program outside Hide's panes with a code"),
    ("leave", "disconnect a program outside Hide's panes"),
    ("list", "list the topic's things"),
    (
        "look-ssh",
        "between two Hides: read what the other machine has",
    ),
    ("memory", "wait for free memory on the machine"),
    ("mission", "wait for a mission or one of its nodes"),
    ("move", "move a View to another area"),
    ("network", "show a page's network requests"),
    ("node", "change one node or step of a plan"),
    (
        "note",
        "leave one line about an app for the next agent that works in it",
    ),
    ("off", "turn a store item off for agents"),
    ("on", "turn a store item on for agents"),
    (
        "open",
        "open a thread, a pane, or a file, a change or a page as a View",
    ),
    ("outdated", "say a card's text is outdated"),
    ("pair", "pair a phone"),
    ("pause", "stop a thing until it is resumed"),
    ("placed", "name the repository file a card was put in"),
    ("plan", "set a mission's plan"),
    ("pr", "wait for a pull request, or read what links to one"),
    ("press", "press a key in a page or an app window"),
    ("preview", "read a schedule without saving it"),
    (
        "projects-ssh",
        "between two Hides: list the other machine's projects",
    ),
    ("purpose", "set what the checkout is for"),
    (
        "read",
        "read a pane's screen, a few of a session's raw events, or a Hide Bot thread",
    ),
    ("recheck", "have a card checked again"),
    ("record", "record a node's finish line"),
    ("register", "register the agent of a pane"),
    ("reinstall", "install a profile's agent program again"),
    ("release", "end the hold a stale report put on a card"),
    ("remove", "remove a thing from the topic's list"),
    ("rename", "change a thing's name"),
    ("reopen", "open a closed mission or an ended to-do again"),
    ("reply", "answer a letter, or write on in a Hide Bot thread"),
    ("report", "tell how one run of an automation ended"),
    ("request", "ask to be let in"),
    ("resume", "start again what pause stopped"),
    ("retry", "try a failed connection again now"),
    ("run", "run an automation now"),
    (
        "screenshot",
        "save a picture of a page, an element or an app window",
    ),
    (
        "scroll",
        "scroll a page or an app window, or bring an element into view",
    ),
    ("search", "find things by words"),
    ("select", "bring a View to the front of its area"),
    ("send", "send a letter or keys, or post to a Hide Bot bot"),
    ("session", "read what links to a session"),
    ("set", "set a session's plan"),
    ("settings", "show a mission's settings"),
    ("share", "make a link another machine pairs with"),
    ("show", "show one thing"),
    ("skip", "skip a node's finish line, with its reason"),
    ("skipped", "say a card was not processed"),
    ("sleep", "put an agent to sleep"),
    (
        "snapshot",
        "read a page's elements, one line each with its ref",
    ),
    ("spawn", "start an agent"),
    ("split", "split a View area at an edge"),
    ("stale", "say what the operator says now contradicts a card"),
    ("start", "start a thing"),
    (
        "status",
        "show where a connection stands, or every connection",
    ),
    (
        "stop",
        "stop a watch or a thread, or take a to-do from its agent",
    ),
    (
        "switch",
        "move a thing to another of what it runs on: a device to another connection, an agent to another profile",
    ),
    ("take", "take a mission over as its Conductor"),
    ("tell", "tell a to-do's agent at once that it changed"),
    ("type", "type text into a page or an app window"),
    (
        "unbuilt",
        "say a card's decision is not built and nothing builds it",
    ),
    ("undo", "step a card back one change"),
    (
        "update",
        "fetch a newer version of the thing; mcp update replaces a server's reach",
    ),
    ("wait", "wait until a page shows a text or an element"),
];

/// The verb of `words`, the words after `hide`: the word after the topic
/// (`SUBTOPICS`), unless the command is its topic alone or a mode (`inbox
/// --ack`).
pub fn verb<'a>(words: &[&'a str]) -> Option<&'a str> {
    let topic = SUBTOPICS
        .iter()
        .find(|topic| words.starts_with(topic))
        .map_or(1, |topic| topic.len());
    words
        .get(topic)
        .copied()
        .filter(|word| !word.starts_with('-'))
}

/// The command `args` (the words after `hide`) name, by its longest words.
/// Whether `topic` is one whose every command the table names.
pub fn topic(topic: &str) -> bool {
    TOPICS.contains(&topic)
}

/// Whether the table names the command `args` start with.
pub fn names(args: &[String]) -> bool {
    find(args).is_some()
}

fn find(args: &[String]) -> Option<&'static Spec> {
    COMMANDS
        .iter()
        .filter(|spec| {
            spec.words.len() <= args.len()
                && spec.words.iter().zip(args).all(|(word, arg)| word == arg)
        })
        .max_by_key(|spec| spec.words.len())
}

/// Why [`admit`] refuses a command line.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A command, or an option of it, that the table does not name.
    Unknown(String),
    /// An option the command no longer takes ([`REMOVED`]): the refusal says
    /// how to run it without, and stands alone.
    Removed(&'static str),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Unknown(reason) => f.write_str(reason),
            Refusal::Removed(refusal) => f.write_str(refusal),
        }
    }
}

/// Refuses a command of the contract's topics that the table does not name,
/// and a flag the table does not give the command, before its parser reads
/// either. The parser still checks the values.
pub fn admit(args: &[String]) -> Result<(), Refusal> {
    let Some(spec) = find(args) else {
        return match args {
            [topic] if TOPICS.contains(&topic.as_str()) => {
                Err(Refusal::Unknown(format!("hide {topic} needs a subcommand")))
            }
            [topic, verb, ..] if TOPICS.contains(&topic.as_str()) => Err(Refusal::Unknown(
                format!("unknown command: hide {topic} {verb}"),
            )),
            _ => Ok(()),
        };
    };
    let mut rest = args[spec.words.len()..].iter();
    // The argument the next word that is no option would be.
    let mut position = 0;
    while let Some(arg) = rest.next() {
        if arg == "--" && spec.rest.is_some() {
            break;
        }
        let argument = spec.arguments.get(position).or(spec
            .repeats
            .and_then(|_| spec.arguments.last())
            .filter(|_| position >= spec.arguments.len()));
        // Free text runs to the end of the line, words that look like
        // options included (`hide memory add --json is text`).
        if argument.is_some_and(|argument| matches!(argument.value, Words)) {
            break;
        }
        if let Some(option) = arg
            .starts_with("--")
            .then(|| spec.options.iter().find(|option| option.name == arg))
            .flatten()
        {
            for _ in 0..option.values {
                rest.next();
            }
            continue;
        }
        if arg.starts_with("--") && !argument.is_some_and(|argument| argument.value.takes_dashes())
        {
            return Err(REMOVED
                .iter()
                .find(|(words, option, _)| *words == spec.words && option == arg)
                .map_or_else(
                    || {
                        Refusal::Unknown(format!(
                            "unknown flag for hide {}: {arg}",
                            spec.words.join(" ")
                        ))
                    },
                    |(_, _, refusal)| Refusal::Removed(refusal),
                ));
        }
        position += 1;
    }
    Ok(())
}

/// Options a command no longer takes, each with the refusal that says how
/// to run it without: an unknown flag would not. The contract lists none of
/// them.
const REMOVED: &[(&[&str], &str, &str)] = &[
    (&["file", "open"], "--beside", crate::cli::BESIDE_REMOVED),
    (&["diff", "open"], "--beside", crate::cli::BESIDE_REMOVED),
    (&["browser", "open"], "--beside", crate::cli::BESIDE_REMOVED),
];

fn value_json(value: Input) -> Value {
    match value {
        OneOf(values) => json!({"type": value.name(), "values": values}),
        Either(one, other) => {
            json!({"type": value.name(), "of": [value_json(*one), value_json(*other)]})
        }
        _ => json!({"type": value.name()}),
    }
}

fn command_json(spec: &Spec) -> Value {
    let mut command = json!({
        "command": spec.words.join(" "),
        "arguments": spec.arguments.iter().map(|argument| {
            let mut value = json!({
                "name": argument.name,
                "value": value_json(argument.value),
            });
            if !argument.required {
                value["required"] = json!(false);
            }
            if let Some((option, widened)) = argument.value_with {
                value["value_with"] = json!({option: value_json(widened)});
            }
            value
        }).collect::<Vec<_>>(),
        "repeats_at_most": spec.repeats,
        "options": spec.options.iter().map(|option| {
            let mut value = json!({
            "name": option.name,
            "value": option.value.map(value_json),
            "required": option.required,
            "requires": option.requires,
            });
            if !option.conflicts.is_empty() {
                value["conflicts"] = json!(option.conflicts);
            }
            if let Some(most) = option.repeats {
                value["repeats_at_most"] = json!(most);
            }
            if option.values > 1 {
                value["values"] = json!(option.values);
            }
            value
        }).collect::<Vec<_>>(),
        "rest": spec.rest.map(Rest::text),
        "answers": spec
            .answers
            .iter()
            .map(|name| crate::cli_answer::answer_name(name))
            .collect::<Vec<_>>(),
    });
    if !spec.refusals.is_empty() {
        command["refusals"] = json!(printed_codes(spec.refusals));
    }
    if !spec.needs_one_of.is_empty() {
        command["needs_one_of"] = json!(spec.needs_one_of);
    }
    command
}

/// `spec` as the contract lists it, with the options `table` retired from
/// it beside its own.
fn listed(spec: &Spec, table: &retired::Table) -> Value {
    let mut command = command_json(spec);
    if hidden(spec) {
        command["hidden"] = json!(true);
    }
    for flags in table
        .options
        .iter()
        .filter(|flags| flags.command == spec.words)
    {
        let renamed: Vec<&retired::Flag> = flags.renamed.iter().collect();
        // A list that names other options by "any of" names the old
        // spelling too, right before the option it is now.
        with_retired(command.get_mut("needs_one_of"), &renamed);
        // So does a conflict, unless the old spelling is also an option of
        // the command now (a bare `--json` beside the retired `--json
        // <plan>`): the retired entry lists its own conflicts, and the
        // current option takes the others.
        let current: Vec<&str> = spec.options.iter().map(|option| option.name).collect();
        let conflicting: Vec<&retired::Flag> = renamed
            .iter()
            .copied()
            .filter(|flag| !current.contains(&flag.old))
            .collect();
        for option in command["options"].as_array_mut().into_iter().flatten() {
            with_retired(option.get_mut("conflicts"), &conflicting);
        }
        // A retired option is listed as the option it is now, under its old
        // name: what a caller that types the old spelling reads stays as it
        // was.
        let options = command["options"]
            .as_array_mut()
            .expect("options are a list");
        for flag in renamed {
            let mut entry = options
                .iter()
                .find(|option| option["name"] == flag.now)
                .cloned()
                .unwrap_or_else(|| json!({"value": null, "required": false, "requires": []}));
            entry["name"] = json!(flag.old);
            entry["retired_for"] = json!(flag.now);
            options.push(entry);
        }
    }
    command
}

/// `names`, a list of option names, with the old spelling of each of
/// `renamed` right before the option it is now.
fn with_retired(names: Option<&mut Value>, renamed: &[&retired::Flag]) {
    if let Some(list) = names.and_then(Value::as_array_mut) {
        *list = std::mem::take(list)
            .into_iter()
            .flat_map(|name| {
                let old = renamed
                    .iter()
                    .find(|flag| name == flag.now)
                    .map(|flag| json!(flag.old));
                old.into_iter().chain([name])
            })
            .collect();
    }
}

/// The contract's commands: each command of the table, followed by each
/// retired spelling of it (`hide_shell::retired`) as an entry of its own
/// under its old words, marked with the command it is now. A calling tool
/// looks a command up by the words it types and refuses a Hide where they
/// are gone, so a renamed command keeps its entry for good
/// (`docs/delivery.md`, The contract a calling tool checks). An entry
/// follows its command, so two branches that each retire one add lines in
/// two places.
fn commands(table: &retired::Table) -> Vec<Value> {
    let mut commands = Vec::new();
    for spec in COMMANDS {
        commands.push(listed(spec, table));
        for old in retired_spellings(spec, table) {
            let mut command = listed(spec, table);
            command["command"] = json!(old.join(" "));
            command["retired_for"] = json!(spec.words.join(" "));
            commands.push(command);
        }
    }
    commands
}

/// The old spellings `table` reads as `spec`: by the rows whose words now
/// start the command most closely, so a topic's row gives no spelling to a
/// command a longer row renamed (`workspace info` to `checkout show` is not
/// also `workspace show`), and none that a longer row keeps as it is.
fn retired_spellings(spec: &Spec, table: &retired::Table) -> Vec<Vec<&'static str>> {
    let rows: Vec<&retired::Command> = table
        .commands
        .iter()
        .filter(|row| row.old != row.now && spec.words.starts_with(row.now))
        .collect();
    let closest = rows.iter().map(|row| row.now.len()).max().unwrap_or(0);
    rows.into_iter()
        .filter(|row| row.now.len() == closest)
        .map(|row| {
            row.old
                .iter()
                .chain(&spec.words[row.now.len()..])
                .copied()
                .collect::<Vec<_>>()
        })
        .filter(|old| table.current(old.as_slice()) == spec.words)
        .collect()
}

/// The topics whose printed line the contract describes. Format 2 prints
/// every one in the one shape (`cli_answer::line_for`).
const ENVELOPE_TOPICS: &[&str] = &[
    "agent",
    "ps",
    "letter",
    "inbox",
    "watch",
    "mission",
    "task",
    "todo",
    "automation",
    "device",
    "pane",
    "workspace",
    "checkout",
    "bot",
    "skill",
    "mcp",
    "browser",
    "file",
    "diff",
    "view",
    "links",
    "session",
    "memory",
    "thread",
    "app",
];

/// Where each topic's printed line carries the answer and, when the
/// command fails (a non-zero exit), the failure's code: the one shape,
/// `{"ok":true,"value":…}` or `{"ok":false,"error":{"code",…}}`, on every
/// topic; a retired topic word keeps its key beside the one it is now.
fn envelopes(table: &retired::Table) -> Value {
    let mut envelopes = Value::Object(
        ENVELOPE_TOPICS
            .iter()
            .map(|topic| {
                (
                    (*topic).to_owned(),
                    json!({"ok": "ok", "answer": "value", "code": "error.code"}),
                )
            })
            .collect(),
    );
    let map = envelopes
        .as_object_mut()
        .expect("the envelopes are an object");
    for row in table.commands {
        if let ([old], [now]) = (row.old, row.now)
            && old != now
            && let Some(envelope) = map.get(*now).cloned()
        {
            map.insert((*old).to_owned(), envelope);
        }
    }
    envelopes
}

/// The contract without its digest.
fn body() -> Value {
    json!({
        "format": FORMAT,
        "commands": commands(&retired::TABLE),
        // The retired-words table's command rows, kept ones included, so a
        // reader of text (`scripts/check-retired-spellings.py`) reads an old
        // spelling by the same longest row as the CLI.
        "retired_words": retired::TABLE
            .commands
            .iter()
            .map(|row| json!({"old": row.old, "now": row.now}))
            .collect::<Vec<_>>(),
        "value_types": {
            "text": "non-empty, no control characters, does not start with --",
            "key": "non-empty, at most 256 bytes, no control characters, does not start with -",
            "session": format!(
                "non-empty, at most {} bytes, no control characters, does not start with -",
                hide_core::delivery::SESSION_LIMIT
            ),
            "body": format!("not blank, at most {BODY_LIMIT} bytes"),
            "approval": "not blank, at most 256 bytes, no control characters",
            "commit": "7 to 64 hexadecimal digits",
            "ratio": "two decimal integers as <passed>/<total>, such as 6/6",
            "span": "whole minutes or hours, such as 30m or 2h",
            "deadline": "whole minutes, hours or days from 1h to 30d, such as 2h or 3d",
            "unsigned": "a decimal integer from 0 to 18446744073709551615",
            "change_request": "a change request's number above 0, bare, with its host's label (# or !) or as its address",
            "json": "a JSON document of the shape hide mission help or hide task help shows",
            "paste_text": format!(
                "non-empty, at most {} bytes, no control characters but line breaks (LF, CR) and tabs",
                hide_core::pane_command::TEXT_LIMIT
            ),
            "one_of": "one of the listed values",
            "ref": "an element of a browser page as a snapshot names it: @N, or @<tag>:N in a cross-origin frame",
            "point": "a point of a browser page as <x>,<y>, two decimal numbers",
            "number": "a finite number, which may be negative or written with an exponent, such as -1.5 or 1e3",
            "size": "a size in GB of 2^30 bytes, above 0 with at most two decimals, then GB, such as 4GB or 1.5GB",
            "issue": "an issue's number above 0, bare or as #7",
            "unsigned32": "a decimal integer from 0 to 4294967295",
            "any": "any one word, empty or with line breaks and other control characters; one that starts with -- goes after the command's --",
            "filled": "any one word but an empty one, line breaks included; one that starts with -- goes after the command's --",
            "card": "a Memory card: its number above 0, bare or as m12; show also takes a Hide Bot bot's own card as <bot>:m12, in that bot's threads",
            "thread": "a Hide Bot thread: its number above 0, bare or as #12",
            "question": "a question that waits on the operator, as Hide names it: its thread and its item there, such as #12:4, and the operator's message that brought the name, such as #12:4:57",
            "period": "whole minutes, hours or days, such as 30m, 2h or 3d",
            "word": "one word, taken as written even when it starts with -",
            "words": "free text: one or more words to the end of the line, joined by spaces, any of them starting with -- included",
            "either": "either of the values listed under of",
        },
        "envelopes": envelopes(&retired::TABLE),
        // Keep the historical modes for readers of the additive contract.
        // Only bot connections can be made or joined now.
        "bot": {
            "choose": crate::env::HIDE_BOT,
            "modes": ["bot", "full"],
            "current_modes": ["bot"],
            "refusals": crate::access::REFUSALS
                .iter()
                .map(|code| (
                    crate::cli_answer::code(code).to_owned(),
                    json!(crate::access::next_action(code).unwrap_or_default()),
                ))
                .collect::<Map<String, Value>>(),
        },
        // What format 1 called by another name, so a tool written against
        // it moves by this table: the command line's edge (`cli_answer`).
        "renamed": renamed(),
        // A pane of another Hide's work on this machine, while that Hide
        // is not connected: a letter is kept and answered `queued`, and any
        // other command above answers `owner_offline` (PRD
        // device-connect-iroh B12, B13).
        "away": {
            "refusals": crate::guest_node::away::REFUSALS
                .iter()
                .map(|code| (
                    (*code).to_owned(),
                    json!(crate::guest_node::away::next_action(code).unwrap_or_default()),
                ))
                .collect::<Map<String, Value>>(),
        },
        "answers": answers(),
    })
}

/// `codes`, which the table writes in the core's words, as the command line
/// prints them (`cli_answer`), once each: the core's `machine_unknown` and
/// `device_unknown` both print `device_unknown`.
fn printed_codes(codes: &[&'static str]) -> Vec<&'static str> {
    let mut printed: Vec<&'static str> = Vec::with_capacity(codes.len());
    for &code in codes {
        let code = crate::cli_answer::code(code);
        if !printed.contains(&code) {
            printed.push(code);
        }
    }
    printed
}

/// The old names format 2 prints by their new ones (`cli_answer`).
fn renamed() -> Value {
    let map = |table: &[(&str, &str)]| {
        table
            .iter()
            .map(|(old, new)| ((*old).to_owned(), json!(new)))
            .collect::<Map<String, Value>>()
    };
    json!({
        "codes": map(crate::cli_answer::CODES),
        "fields": map(crate::cli_answer::FIELDS),
        "answers": map(crate::cli_answer::ANSWERS),
        "variables": map(crate::cli_answer::VARIABLES),
        "sections": map(crate::cli_answer::SECTIONS),
    })
}

/// `schema` with each property [`crate::cli_answer::FIELDS`] renames under
/// its new name, in every object the schema describes: the answer schemas
/// come from the core's typed answers, whose own fields these are.
fn printed_fields(schema: &mut Value) {
    match schema {
        Value::Object(map) => {
            if let Some(Value::Object(properties)) = map.get_mut("properties") {
                *properties = std::mem::take(properties)
                    .into_iter()
                    .map(|(key, value)| (printed_field(&key), value))
                    .collect();
            }
            if let Some(Value::Array(required)) = map.get_mut("required") {
                for name in required.iter_mut() {
                    if let Some(key) = name.as_str() {
                        *name = json!(printed_field(key));
                    }
                }
            }
            for value in map.values_mut() {
                printed_fields(value);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(printed_fields),
        _ => {}
    }
}

fn printed_field(key: &str) -> String {
    crate::cli_answer::FIELDS
        .iter()
        .find(|(old, _)| *old == key)
        .map_or(key, |(_, new)| new)
        .to_owned()
}

/// The answer schemas: the delivery answers' own, and the mission
/// commands' envelopes, whose mission object is documented by `hide
/// mission help` and the snapshot it is drawn from.
fn answers() -> Value {
    let mut answers = core_answers();
    let map = answers.as_object_mut().expect("the answers are an object");
    // The schemas describe what the command line prints: each answer and
    // each owned field in its printed name.
    for (old, new) in crate::cli_answer::ANSWERS {
        if let Some(schema) = map.remove(*old) {
            map.insert((*new).into(), schema);
        }
    }
    printed_fields(&mut answers);
    answers
}

/// The answer schemas in the core's words, before the edge renames them.
fn core_answers() -> Value {
    let mut answers = hide_core::delivery::answer::answer_schemas();
    let object = json!({"type": "object"});
    let shape = |fields: &[&str]| {
        let properties: Map<String, Value> = fields
            .iter()
            .map(|field| ((*field).to_owned(), object.clone()))
            .collect();
        json!({"type": "object", "properties": properties, "required": fields})
    };
    let map = answers.as_object_mut().expect("the answers are an object");
    // A letter its sender's node keeps until the Hide it belongs to is
    // back (`away`).
    map.insert(
        "queued".into(),
        json!({
            "type": "object",
            "properties": {
                "queued": {"const": true},
                "intent": {"type": "string"},
            },
            "required": ["queued", "intent"],
        }),
    );
    map.insert("mission".into(), shape(&["mission"]));
    // A record that does not count now says why (`Runtime::not_counted`): the
    // commit it is for, the one the line is judged by, and what to do.
    map.insert(
        "mission_recorded".into(),
        json!({
            "type": "object",
            "properties": {
                "mission": object,
                "not_counted": {
                    "type": "object",
                    "properties": {
                        "line": {"type": "string"},
                        "commit": {"type": ["string", "null"]},
                        "judged_by": {"type": ["string", "null"]},
                        "next_action": {"type": "string"},
                    },
                    "required": ["line", "commit", "judged_by", "next_action"],
                },
            },
            "required": ["mission"],
        }),
    );
    map.insert("mission_created".into(), shape(&["mission", "settings"]));
    map.insert("mission_planned".into(), shape(&["mission", "overlaps"]));
    map.insert("mission_list".into(), shape(&["items"]));
    map.insert("mission_settings".into(), shape(&["settings"]));
    // One node of the mission and its worker's newest letters, null while
    // the ledger cannot be read.
    map.insert(
        "mission_node".into(),
        json!({
            "type": "object",
            "properties": {
                "mission_id": {"type": "string"},
                "node": object,
                "letters": {"type": ["array", "null"]},
            },
            "required": ["mission_id", "node", "letters"],
        }),
    );
    // The plan's own record and, for the caller's own plan, the summary its
    // hook keeps (`contracts/delivery-envelope.json`, `plan_context`).
    map.insert("plan".into(), shape(&["session", "plan"]));
    // The to-dos on the board and how many ended before today, and one whole
    // with its written parts and its runs.
    map.insert("todo_list".into(), shape(&["todos", "past"]));
    map.insert("todo".into(), shape(&["todo"]));
    // An agent's wait (PRD core-wait D-21): its id, target, the target in
    // words and its deadline; `existing` when the same wait was open,
    // `ended` when it ended at once, and `unread` for free memory on a
    // machine whose memory cannot be read now.
    map.insert(
        "wait".into(),
        shape(&["id", "target", "words", "until_unix_ms"]),
    );
    map.insert("wait_list".into(), shape(&["waits"]));
    map.insert("wait_cancelled".into(), shape(&["cancelled"]));
    // An automation as the core's `automations` section has it, worded for
    // an agent: what its schedule reads as, its next time on the machine's
    // wall clock and, stopped for a person, what to fix (`hide automation
    // help`).
    map.insert("automation".into(), shape(&["automation"]));
    map.insert("automation_list".into(), shape(&["items"]));
    map.insert("automation_removed".into(), shape(&["removed"]));
    // A draft card put on the bot's reply under way (`automation draft`,
    // round-3 카드): that reply's thread and item, and its place among the drafts.
    map.insert("automation_draft".into(), shape(&["draft"]));
    map.insert(
        "automation_preview".into(),
        json!({
            "type": "object",
            "properties": {
                "reads_as": object,
                "reads_as_text": {"type": ["string", "null"]},
                "next_run_at_unix_ms": {"type": ["integer", "null"]},
                "next_run_at": {"type": ["string", "null"]},
                "zone": {"type": ["string", "null"]},
            },
            "required": ["reads_as", "next_run_at_unix_ms", "next_run_at", "zone"],
        }),
    );
    map.insert(
        "agent_catalog".into(),
        shape(&["machine", "installed_known", "items"]),
    );
    map.insert("agent_archived".into(), shape(&["archived", "pane_id"]));
    map.insert(
        "fold_ask".into(),
        json!({
            "type": "object",
            "properties": {
                "id": {"type": "string"},
                "state": {"enum": ["folded", "already_closed"]},
            },
            "required": ["id", "state"],
        }),
    );
    map.insert("agent_profiles".into(), shape(&["machine", "profiles"]));
    map.insert("agent_profile".into(), shape(&["machine", "profile"]));
    map.insert(
        "agent_profile_removed".into(),
        shape(&["machine", "removed", "projects_back_to_default"]),
    );
    // Where a tool stands: not_connected, pending (with next_action) or
    // connected (with level); its leave; and the tools and requests.
    map.insert("access_standing".into(), shape(&["state"]));
    // The bots a connection talks with (B9), and where its post or reply
    // went (B6, B7, B10).
    map.insert("desk_bots".into(), shape(&["bots"]));
    // A bot's threads, or every bot's, the newest first (`bot list <bot>`,
    // `thread list`).
    map.insert("desk_thread_list".into(), shape(&["threads", "more"]));
    map.insert(
        "desk_thread_search".into(),
        shape(&["bot", "device_id", "hits", "unreadable", "next"]),
    );
    map.insert("desk_sent".into(), shape(&["thread"]));
    map.insert("access_left".into(), shape(&["state", "name"]));
    map.insert(
        "access_list".into(),
        shape(&["machine", "limit", "pending", "connections"]),
    );
    // The SSH devices; under `peers`, the Hides this machine is paired
    // with: who opens whom, and whether the two are connected; and under
    // `guest_panes`, the panes other machines' work runs in on this one.
    map.insert(
        "device_list".into(),
        shape(&["devices", "peers", "guest_panes"]),
    );
    // The phones paired with this computer, as Settings › Devices lists them.
    map.insert(
        "phone_list".into(),
        shape(&["enabled", "phones", "max_phones"]),
    );
    map.insert("phone_removed".into(), shape(&["phone_id", "name"]));
    map.insert("phone_renamed".into(), shape(&["phone_id", "name"]));
    map.insert("phone_paired".into(), shape(&["name"]));
    map.insert("device_added".into(), shape(&["device", "next_action"]));
    map.insert("device_removed".into(), shape(&["device_id"]));
    map.insert(
        "device_leftover".into(),
        shape(&["device_id", "running", "app_present", "pieces"]),
    );
    map.insert(
        "device_leftover_removed".into(),
        shape(&["device_id", "removed", "kept", "failed"]),
    );
    map.insert("device_shared".into(), shape(&["link", "expires_unix_ms"]));
    map.insert("device_joined".into(), shape(&["host", "name", "phase"]));
    map.insert("device_allowed".into(), shape(&["answered"]));
    map.insert("device_changed".into(), shape(&["device_id"]));
    map.insert("device_switched".into(), shape(&["device_id", "switch"]));
    map.insert("device_accepted".into(), shape(&["accepted"]));
    map.insert("device_looked".into(), shape(&["look"]));
    map.insert("device_projects_listed".into(), shape(&["projects"]));
    map.insert(
        "device_paired".into(),
        shape(&["device_id", "name", "paired"]),
    );
    map.insert(
        "device_retried".into(),
        hide_core::device_command::retried_schema(),
    );
    for (name, schema) in hide_core::pane_command::answer_schemas() {
        map.insert(name.into(), schema);
    }
    for (name, schema) in hide_core::worktree_command::answer_schemas() {
        map.insert(name.into(), schema);
    }
    for (name, schema) in hide_core::store_command::answer_schemas() {
        map.insert(name.into(), schema);
    }
    answers
}

/// `value` with every object's keys in order, so the digest does not depend
/// on whether a build orders JSON maps by insertion.
fn canonical(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, canonical(value)))
                    .collect::<Map<_, _>>(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(canonical).collect()),
        other => other,
    }
}

/// `sha256:<hex>` of the canonical contract body.
pub fn digest() -> String {
    digest_of(&canonical(body()))
}

fn digest_of(body: &Value) -> String {
    let bytes = serde_json::to_vec(body).expect("a JSON value serializes");
    format!(
        "sha256:{}",
        hex::encode(ring::digest::digest(&ring::digest::SHA256, &bytes))
    )
}

/// The document `hide contract --json` prints: the body and its digest.
pub fn document() -> Value {
    let body = canonical(body());
    let digest = digest_of(&body);
    let Value::Object(mut map) = body else {
        unreachable!("the body is an object")
    };
    map.insert("digest".to_owned(), Value::String(digest));
    canonical(Value::Object(map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{CommandKind, parse_args};

    /// A value the parser takes, and one the value type rules out.
    /// A value the parser takes, and one the value type rules out when it
    /// rules one out: any word is a `Word`, and any words `Words`.
    fn sample(value: Input) -> (String, Option<String>) {
        let (taken, refused) = match value {
            Text => ("some text", "--x"),
            Key => ("k1", "-x"),
            Session => ("/sessions/a.jsonl", "-x"),
            Body => ("multi\nline body", " "),
            Commit => ("abc1234", "xyz"),
            Ratio => ("3/4", "x/4"),
            Span => ("30m", "30"),
            Deadline => ("3d", "5m"),
            Approval => ("approved by the lead", " "),
            Unsigned => ("1", "-1"),
            ChangeRequest => ("!12", "12x"),
            Json => ("{\"nodes\": []}", "{nodes"),
            PasteText => ("line one\nline two\tend", "\u{1b}[201~"),
            LinkOrKey => ("k1", "-x"),
            Address => ("192.0.2.7:7842", "nowhere"),
            OneOf(values) => (values[0], "other"),
            Ref => ("@1", "1"),
            Point => ("10,-20.5", "10"),
            Number => ("-1.5", "x"),
            Size => ("1.5GB", "4"),
            RunSpan => ("30s", "2h"),
            Issue => ("#7", "!7"),
            Unsigned32 => ("4294967295", "4294967296"),
            Any => return ("line one\nline two".to_owned(), None),
            Filled => ("line one\nline two", ""),
            Card => ("m12", "x12"),
            Thread => ("#12", "x12"),
            Question => ("#12:4:57", "#12"),
            Period => ("3d", "3w"),
            Word => return ("--a-word".to_owned(), None),
            Words => return ("--json and some words".to_owned(), None),
            Either(one, _) => return (sample(*one).0, Some("other".to_owned())),
        };
        (taken.to_owned(), Some(refused.to_owned()))
    }

    /// The command line with every argument and option the contract names,
    /// less `leave_out` and an argument an option chosen rules out, with
    /// `refuse`'s value replaced by a refused one.
    fn argv(spec: &Spec, leave_out: &[&str], refuse: Option<&str>, repeat: usize) -> Vec<String> {
        let refused = |value: Input, name: &str| {
            sample(value)
                .1
                .unwrap_or_else(|| panic!("{name}: {} rules out no value", value.name()))
        };
        let mut options = Vec::new();
        let mut selected = Vec::new();
        for option in spec.options {
            // Help exits before delivery and has its own standalone argv.
            if option.name == "--help"
                || leave_out.contains(&option.name)
                || option.conflicts.iter().any(|name| selected.contains(name))
            {
                continue;
            }
            selected.push(option.name);
            options.push(option.name.to_owned());
            if let Some(value) = option.value {
                for word in 0..option.values {
                    options.push(if word == 0 && refuse == Some(option.name) {
                        refused(value, option.name)
                    } else {
                        sample(value).0
                    });
                }
            }
        }
        let mut argv = vec!["hide".to_owned()];
        argv.extend(spec.words.iter().map(|word| (*word).to_owned()));
        for (index, argument) in spec.arguments.iter().enumerate() {
            // An argument an option stands for (`click @ref | --text`).
            let ruled_out = spec.options.iter().any(|option| {
                selected.contains(&option.name) && option.conflicts.contains(&argument.name)
            });
            if leave_out.contains(&argument.name) || ruled_out {
                continue;
            }
            let value = if refuse == Some(argument.name) {
                refused(argument.value, argument.name)
            } else {
                sample(argument.value).0
            };
            let last = index + 1 == spec.arguments.len();
            for copy in 0..if last { repeat } else { 1 } {
                argv.push(format!(
                    "{value}{}",
                    if copy == 0 {
                        String::new()
                    } else {
                        copy.to_string()
                    }
                ));
            }
        }
        argv.extend(options);
        // The words after `--` come unless an option chosen rules them out.
        let rest_ruled_out = selected.iter().any(|name| {
            spec.options
                .iter()
                .any(|option| option.name == *name && option.conflicts.contains(&REST))
        });
        match spec.rest {
            Some(Rest::Passed(_)) if !leave_out.contains(&REST) && !rest_ruled_out => {
                argv.extend(["--".to_owned(), "--model".to_owned()]);
            }
            // Nothing follows: the command's own arguments came before it.
            Some(Rest::Arguments) => argv.push("--".to_owned()),
            _ => {}
        }
        argv
    }

    fn takes(argv: &[String]) -> bool {
        // A pane command's own check runs before anything is asked, as
        // `pane_cli::run` does: it refuses what the parser leaves to it.
        if let Ok(CommandKind::Pane(cli)) = parse_args(argv) {
            return cli.command.check().is_ok();
        }
        matches!(
            parse_args(argv),
            Ok(CommandKind::Delivery(_)
                | CommandKind::DeliveryTextFile { .. }
                | CommandKind::Mission(_)
                | CommandKind::Plan(_)
                | CommandKind::Todo(_)
                | CommandKind::Wait(_)
                | CommandKind::Automation(_)
                | CommandKind::AgentCatalog { .. }
                | CommandKind::AgentProfile(_)
                | CommandKind::Ps(_)
                | CommandKind::AgentSleep { .. }
                | CommandKind::AgentSwitch(_)
                | CommandKind::AgentArchive { .. }
                | CommandKind::FoldAsk { .. }
                | CommandKind::Device(_)
                | CommandKind::Phone(_)
                | CommandKind::Access(_)
                | CommandKind::Pane(_)
                | CommandKind::Store(_)
                | CommandKind::WorkspaceRemove(_)
                | CommandKind::BrowserOpen { .. }
                | CommandKind::BrowserConnect { .. }
                | CommandKind::BrowserPage(_)
                | CommandKind::WorkspaceAction { .. }
                | CommandKind::ViewList { .. }
                | CommandKind::ViewStatus { .. }
                | CommandKind::Links(_)
                | CommandKind::Session(_)
                | CommandKind::Thread(_)
                | CommandKind::App(_)
                | CommandKind::Memory { .. })
        )
    }

    /// Each command the contract names parses with everything it names, and
    /// refuses what the contract rules out: a required option left out, an
    /// option without the one it requires, a value outside its type, one
    /// repetition too many. A parser that drifts from the table fails here.
    #[test]
    fn each_command_takes_what_the_contract_names_and_nothing_it_rules_out() {
        for spec in COMMANDS {
            let command = spec.words.join(" ");
            if spec.options.iter().any(|option| option.name == "--help") {
                let mut help = vec!["hide".to_owned()];
                help.extend(spec.words.iter().map(|word| (*word).to_owned()));
                help.push("--help".to_owned());
                assert_eq!(parse_args(&help).unwrap(), CommandKind::AgentSpawnHelp);
            }
            let most = spec.repeats.unwrap_or(1);
            let full = argv(spec, &[], None, most);
            assert!(takes(&full), "hide {command}: {:?}", parse_args(&full));
            if spec.repeats.is_some() {
                assert!(
                    !takes(&argv(spec, &[], None, most + 1)),
                    "hide {command} repeated"
                );
            }
            for option in spec.options {
                // Exercise each side of an exclusive choice, not just the
                // first one the full sample selected.
                let allowed = argv(spec, option.conflicts, None, most);
                assert!(
                    takes(&allowed),
                    "hide {command} {}: {:?}",
                    option.name,
                    parse_args(&allowed)
                );
                for conflict in option.conflicts {
                    if *conflict == REST {
                        let mut both = allowed.clone();
                        both.extend(["--".to_owned(), "--model".to_owned()]);
                        assert!(
                            !takes(&both),
                            "hide {command} {} with words after --",
                            option.name
                        );
                        continue;
                    }
                    // The conflict goes before `--`: after it, every word
                    // is the agent's own, not an option of the command.
                    let mut both = allowed.clone();
                    let at = both
                        .iter()
                        .position(|word| word == "--")
                        .unwrap_or(both.len());
                    // An argument the option stands for (`click @ref |
                    // --text`) comes as its value.
                    let inserted = match spec.options.iter().find(|other| other.name == *conflict) {
                        Some(other) => std::iter::once(other.name.to_owned())
                            .chain(other.value.into_iter().flat_map(|value| {
                                std::iter::repeat_n(sample(value).0, other.values)
                            }))
                            .collect::<Vec<_>>(),
                        None => {
                            let argument = spec
                                .arguments
                                .iter()
                                .find(|argument| argument.name == *conflict)
                                .unwrap_or_else(|| {
                                    panic!("hide {command}: {conflict} is no option or argument")
                                });
                            vec![sample(argument.value).0]
                        }
                    };
                    both.splice(at..at, inserted);
                    assert!(
                        !takes(&both),
                        "hide {command} {} with {conflict}",
                        option.name
                    );
                }
                if option.required {
                    assert!(
                        !takes(&argv(spec, &[option.name], None, most)),
                        "hide {command} without {}",
                        option.name
                    );
                }
                if !option.requires.is_empty() {
                    let mut omitted = option.conflicts.to_vec();
                    omitted.extend_from_slice(option.requires);
                    assert!(
                        !takes(&argv(spec, &omitted, None, most)),
                        "hide {command} {} alone",
                        option.name
                    );
                }
                if option.value.is_some_and(|value| sample(value).1.is_some()) {
                    assert!(
                        !takes(&argv(spec, option.conflicts, Some(option.name), most)),
                        "hide {command} {} refused value",
                        option.name
                    );
                }
            }
            for argument in spec.arguments {
                if sample(argument.value).1.is_none() {
                    continue;
                }
                // The options that stand for the argument stay out.
                let standing_for: Vec<&str> = spec
                    .options
                    .iter()
                    .filter(|option| option.conflicts.contains(&argument.name))
                    .map(|option| option.name)
                    .collect();
                assert!(
                    !takes(&argv(spec, &standing_for, Some(argument.name), most)),
                    "hide {command} refused {}",
                    argument.name
                );
            }
        }
    }

    fn arguments_of(command: &Value) -> &Vec<Value> {
        command["arguments"].as_array().unwrap()
    }

    /// A value the exported grammar's value type admits.
    fn exported_sample(value: &Value) -> String {
        match value["type"].as_str().unwrap() {
            "one_of" => value["values"][0].as_str().unwrap().to_owned(),
            "key" => "k1".to_owned(),
            "text" => "some text".to_owned(),
            "body" => "multi\nline body".to_owned(),
            "paste_text" => "line one\nline two\tend".to_owned(),
            "unsigned" | "unsigned32" => "1".to_owned(),
            "thread" => "#12".to_owned(),
            "question" => "#12:4".to_owned(),
            "ref" => "@1".to_owned(),
            "number" => "-1.5".to_owned(),
            "size" => "1.5GB".to_owned(),
            "word" => "--a-word".to_owned(),
            "any" => "line one\nline two".to_owned(),
            "either" => exported_sample(&value["of"][0]),
            other => panic!("no sample for {other}"),
        }
    }

    /// The forms the exported grammar declares are the ones the CLI takes:
    /// each of a command's `needs_one_of` alone with its required
    /// arguments and the options it requires, and none of them refused; an argument marked not required
    /// left out; a repeated option up to its `repeats_at_most`, and not once
    /// more; an argument's `value_with` value taken with its option and
    /// refused without it.
    #[test]
    fn the_forms_the_exported_grammar_declares_are_the_ones_the_cli_takes() {
        let document = document();
        let mut checked = Vec::new();
        for command in document["commands"].as_array().unwrap() {
            let name = command["command"].as_str().unwrap();
            let forms = command["needs_one_of"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let options = command["options"].as_array().unwrap();
            let repeated: Vec<&Value> = options
                .iter()
                .filter(|option| option["repeats_at_most"].is_u64())
                .collect();
            let widened = arguments_of(command)
                .iter()
                .any(|argument| argument["value_with"].is_object());
            if forms.is_empty() && repeated.is_empty() && !widened {
                continue;
            }
            let mut base = vec!["hide".to_owned()];
            base.extend(name.split(' ').map(str::to_owned));
            let arguments = command["arguments"].as_array().unwrap();
            for argument in arguments
                .iter()
                .take_while(|argument| argument["required"] != false)
            {
                base.push(exported_sample(&argument["value"]));
            }
            // Every form comes with the options the command requires, each
            // once: a retired spelling is the same option (`--task` is `--brief`).
            for option in options
                .iter()
                .filter(|option| option["required"] == true && option["retired_for"].is_null())
            {
                base.push(option["name"].as_str().unwrap().to_owned());
                if !option["value"].is_null() {
                    base.push(exported_sample(&option["value"]));
                }
            }
            let with = |argv: &[String], form: &str| {
                let mut argv = argv.to_vec();
                if let Some(option) = options.iter().find(|option| option["name"] == form) {
                    argv.push(form.to_owned());
                    if !option["value"].is_null() {
                        // `--xy <x> <y>` takes two.
                        for _ in 0..option["values"].as_u64().unwrap_or(1) {
                            argv.push(exported_sample(&option["value"]));
                        }
                    }
                } else {
                    let argument = arguments
                        .iter()
                        .find(|argument| argument["name"] == form)
                        .unwrap_or_else(|| panic!("hide {name}: {form} is no argument or option"));
                    argv.push(exported_sample(&argument["value"]));
                }
                argv
            };
            if !forms.is_empty() {
                assert!(!takes(&base), "hide {name} with none of {forms:?}");
            }
            for form in &forms {
                let mut argv = with(&base, form.as_str().unwrap());
                // A form's own `requires` come with it (`gate --pass --said`).
                let needs = options
                    .iter()
                    .find(|option| option["name"] == *form)
                    .and_then(|option| option["requires"].as_array());
                for need in needs.into_iter().flatten() {
                    argv = with(&argv, need.as_str().unwrap());
                }
                assert!(takes(&argv), "hide {name} {form}: {:?}", parse_args(&argv));
            }
            for option in repeated {
                let flag = option["name"].as_str().unwrap();
                let most = option["repeats_at_most"].as_u64().unwrap() as usize;
                // The option comes with the ones it requires, and with the
                // words after `--` unless it rules them out (`hide mcp add`'s
                // `--env` with its command, `--header` with `--url`).
                let rest = !command["rest"].is_null()
                    && !option["conflicts"]
                        .as_array()
                        .is_some_and(|conflicts| conflicts.iter().any(|name| name == REST));
                let repeat = |times: usize| {
                    let mut argv = base.clone();
                    for need in option["requires"].as_array().into_iter().flatten() {
                        argv = with(&argv, need.as_str().unwrap());
                    }
                    for _ in 0..times {
                        argv = with(&argv, flag);
                    }
                    if rest {
                        argv.extend(["--".to_owned(), "--model".to_owned()]);
                    }
                    argv
                };
                assert!(takes(&repeat(most)), "hide {name} {flag} x{most}");
                assert!(
                    !takes(&repeat(most + 1)),
                    "hide {name} {flag} x{}",
                    most + 1
                );
            }
            for argument in arguments {
                let Some(widening) = argument["value_with"].as_object() else {
                    continue;
                };
                for (flag, value) in widening {
                    let mut plain = base.clone();
                    plain.push(exported_sample(value));
                    assert!(
                        !takes(&plain),
                        "hide {name} {} without {flag}",
                        argument["name"]
                    );
                    let widened = with(&plain, flag);
                    assert!(
                        takes(&widened),
                        "hide {name} {} with {flag}: {:?}",
                        argument["name"],
                        parse_args(&widened)
                    );
                }
            }
            checked.push(name.to_owned());
        }
        assert!(checked.contains(&"pane send".to_owned()), "{checked:?}");
    }

    /// The flags `hide mission`'s parser reads for each verb are the ones
    /// the contract names for it, values and switches alike, and every flag
    /// its usage and guides show for a mission command is among them: a flag
    /// added to one and not the other is refused before the parser sees it.
    #[test]
    fn each_mission_flag_the_parser_reads_is_one_the_contract_names() {
        let missions: Vec<&Spec> = COMMANDS
            .iter()
            .filter(|spec| spec.words.first() == Some(&"mission"))
            .collect();
        let spec_of = |verb: &str| {
            missions
                .iter()
                .find(|spec| spec.words.get(1) == Some(&verb))
                .copied()
        };
        for (verb, valued, switches) in crate::mission_cli::FLAGS {
            let spec = spec_of(verb).unwrap_or_else(|| panic!("hide mission {verb} has no spec"));
            let read: std::collections::BTreeSet<(&str, bool)> = valued
                .iter()
                .map(|flag| (*flag, true))
                .chain(switches.iter().map(|flag| (*flag, false)))
                .collect();
            let named: std::collections::BTreeSet<(&str, bool)> = spec
                .options
                .iter()
                .map(|option| (option.name, option.value.is_some()))
                .collect();
            assert_eq!(read, named, "hide mission {verb}");
        }
        for spec in &missions {
            assert!(
                crate::mission_cli::FLAGS
                    .iter()
                    .any(|(verb, ..)| spec.words.get(1) == Some(verb)),
                "hide {} is not read by the parser",
                spec.words.join(" ")
            );
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut documents = vec![("usage".to_owned(), crate::mission_cli::USAGE.to_owned())];
        documents.push((
            "mission help all".to_owned(),
            crate::mission_cli::HELP.to_owned(),
        ));
        let mut paths = vec!["assets/guide.md".to_owned()];
        // A split document is its table of contents and the pieces in its folder.
        for document in ["delivery", "agent-hooks"] {
            paths.push(format!("../docs/{document}.md"));
            let mut pieces: Vec<String> =
                std::fs::read_dir(root.join(format!("../docs/{document}")))
                    .unwrap()
                    .map(|piece| {
                        format!(
                            "../docs/{document}/{}",
                            piece.unwrap().file_name().to_string_lossy()
                        )
                    })
                    .collect();
            pieces.sort();
            paths.extend(pieces);
        }
        for path in &paths {
            documents.push((
                path.clone(),
                std::fs::read_to_string(root.join(path)).unwrap(),
            ));
        }
        let mut shown = 0;
        for (name, text) in &documents {
            // A usage line the help wraps goes on indented, from `[--`.
            let mut last: Option<&str> = None;
            for line in text.lines() {
                let mut commands: Vec<(&str, &str)> = Vec::new();
                for (at, _) in line.match_indices("hide mission ") {
                    let command = &line[at + "hide mission ".len()..];
                    let command = command.split('`').next().unwrap_or_default();
                    if let Some(verb) = command.split_whitespace().next() {
                        commands.push((verb, command));
                    }
                }
                match (commands.last(), last) {
                    (Some((verb, _)), _) => last = Some(verb),
                    (None, Some(verb)) if line.trim_start().starts_with("[--") => {
                        commands.push((verb, line));
                    }
                    (None, _) => last = None,
                }
                for (verb, command) in commands {
                    if verb == "help" {
                        continue;
                    }
                    let spec = spec_of(verb)
                        .unwrap_or_else(|| panic!("{name} shows hide mission {verb}: {line}"));
                    for word in command.split(|c: char| !(c.is_ascii_lowercase() || c == '-')) {
                        if word.starts_with("--") && word.len() > 2 {
                            shown += 1;
                            assert!(
                                spec.options.iter().any(|option| option.name == word),
                                "{name} shows hide mission {verb} {word}, which the contract refuses: {line}"
                            );
                        }
                    }
                }
            }
        }
        assert!(shown > 50, "the documents show {shown} mission flags");
    }

    /// The flags `hide automation`'s parser reads for each verb are the
    /// ones the contract names for it, and every verb the contract names is
    /// one the parser reads: a flag added to one and not the other is
    /// refused before the parser sees it.
    #[test]
    fn each_automation_flag_the_parser_reads_is_one_the_contract_names() {
        let automations: Vec<&Spec> = COMMANDS
            .iter()
            .filter(|spec| spec.words.first() == Some(&"automation"))
            .collect();
        for (verb, valued, switches) in crate::automation_cli::FLAGS {
            let spec = automations
                .iter()
                .find(|spec| spec.words.get(1) == Some(verb))
                .unwrap_or_else(|| panic!("hide automation {verb} has no spec"));
            let read: std::collections::BTreeSet<(&str, bool)> = valued
                .iter()
                .map(|flag| (*flag, true))
                .chain(switches.iter().map(|flag| (*flag, false)))
                .collect();
            let named: std::collections::BTreeSet<(&str, bool)> = spec
                .options
                .iter()
                .map(|option| (option.name, option.value.is_some()))
                .collect();
            assert_eq!(read, named, "hide automation {verb}");
        }
        assert_eq!(automations.len(), crate::automation_cli::FLAGS.len());
        // The usage and the guide show only flags the contract takes.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let help = std::fs::read_to_string(root.join("assets/automation/help.md")).unwrap();
        for (name, text) in [
            ("usage", crate::automation_cli::USAGE),
            ("help", help.as_str()),
        ] {
            for line in text.lines() {
                // Each command runs to the next one on its line.
                for command in line.split("hide automation ").skip(1) {
                    let command = command.split('`').next().unwrap_or_default();
                    let Some(verb) = command.split_whitespace().next() else {
                        continue;
                    };
                    if verb == "help" {
                        continue;
                    }
                    let spec = automations
                        .iter()
                        .find(|spec| spec.words.get(1) == Some(&verb))
                        .unwrap_or_else(|| panic!("{name} shows hide automation {verb}: {line}"));
                    for word in command.split(|c: char| !(c.is_ascii_lowercase() || c == '-')) {
                        if word.starts_with("--") && word.len() > 2 {
                            assert!(
                                spec.options.iter().any(|option| option.name == word),
                                "{name} shows hide automation {verb} {word}: {line}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The commands the mission guide teaches pass the flag check and the
    /// parser together, as `hide` runs them.
    #[test]
    fn the_mission_commands_the_guide_teaches_parse_whole() {
        let line = |words: &[&str]| {
            std::iter::once("hide")
                .chain(words.iter().copied())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        for words in [
            &[
                "mission",
                "decide",
                "--line",
                "Skip the check?",
                "--why",
                "fails on main",
                "--option",
                "skip",
                "--option",
                "fix",
                "--recommend",
                "1",
                "--node",
                "fix",
                "--show",
                "view-1",
                "--show",
                "report.html",
            ][..],
            &["mission", "decide", "--clear"],
            &[
                "mission",
                "node",
                "branch",
                "--branch",
                "x",
                "--commit",
                "abc1234",
                "--verdict",
                "pass",
                "--checks",
                "3/4",
            ],
            &[
                "mission",
                "node",
                "branch",
                "--no-commit",
                "--no-verdict",
                "--no-checks",
            ],
            &[
                "mission",
                "record",
                "core",
                "check",
                "--pass",
                "--evidence",
                "cargo test passed",
                "--commit",
                "abc1234",
            ],
        ] {
            assert!(
                takes(&line(words)),
                "{words:?}: {:?}",
                parse_args(&line(words))
            );
        }
        assert!(!takes(&line(&[
            "mission", "node", "branch", "--commit", "main"
        ])));
    }

    #[test]
    fn a_command_or_flag_the_contract_does_not_name_is_refused() {
        let args = |line: &[&str]| {
            line.iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        assert!(admit(&args(&["agent", "resume", "a1"])).is_err());
        assert!(admit(&args(&["watch", "pause", "w1"])).is_err());
        assert!(admit(&args(&["factory", "status"])).is_ok());
        assert!(admit(&args(&["letter", "send", "t", "--wait"])).is_err());
        assert!(parse_args(&args(&["hide", "watch", "stop", "w1", "--observer", "o"])).is_err());
        // A value that looks like a flag is a value.
        assert!(admit(&args(&["letter", "send", "t", "--body", "--wait"])).is_ok());
        // What `--` passes through is the agent's own.
        assert!(admit(&args(&["agent", "spawn", "--", "--model", "x"])).is_ok());
        assert!(admit(&args(&["inbox", "--prompt-digest", "d"])).is_err());
        // Free text runs to the end of the line, and a word may start with
        // dashes where the argument takes any word.
        assert!(admit(&args(&["memory", "add", "--json", "is", "text"])).is_ok());
        assert!(admit(&args(&["memory", "stale", "m3", "--reason", "x"])).is_ok());
        assert!(admit(&args(&["memory", "placed", "m3", "--x"])).is_ok());
        assert!(admit(&args(&["memory", "show", "--x"])).is_err());
        // An option's value of two words.
        assert!(admit(&args(&["browser", "click", "d", "--xy", "1", "--2"])).is_ok());
        // `--` ends a browser command's options.
        assert!(admit(&args(&["browser", "type", "d", "--", "--x"])).is_ok());
        assert!(admit(&args(&["browser", "type", "d", "--x"])).is_err());
        // An option a command no longer takes says how to run it without.
        for topic in ["file", "diff", "browser"] {
            assert_eq!(
                admit(&args(&[topic, "open", "a.md", "--beside"])),
                Err(Refusal::Removed(crate::cli::BESIDE_REMOVED)),
                "{topic}"
            );
        }
    }

    /// The value types of the seven topics hold at the edges of what their
    /// parsers take: an empty `any` and a `filled` with line breaks, a
    /// number with an exponent, an issue written `#7`, the largest
    /// `unsigned32` and one past it.
    #[test]
    fn the_seven_topics_value_types_hold_at_their_edges() {
        let line = |words: &[&str]| hide_line(words);
        for taken in [
            &["browser", "fill", "d1", "@2", ""][..],
            &["browser", "press", "d1", ""],
            &["browser", "type", "d1", "line one\nline two"],
            &["browser", "click", "d1", "--xy", "1e3", "-2"],
            &["links", "issue", "#7"],
            &["session", "list", "--limit", "4294967295"],
        ] {
            assert!(
                takes(&line(taken)),
                "{taken:?}: {:?}",
                parse_args(&line(taken))
            );
        }
        for refused in [
            &["browser", "type", "d1", ""][..],
            &["links", "issue", "!7"],
            &["session", "list", "--limit", "4294967296"],
            &["session", "read", "s1", "--from", "4294967296"],
        ] {
            assert!(!takes(&line(refused)), "{refused:?}");
        }
    }

    /// The verbs one Hide runs on another machine's account are marked
    /// hidden in the document and the CLI still admits them; every verb a
    /// person types, pairing included, is listed.
    #[test]
    fn the_document_marks_only_the_verbs_between_hides_hidden() {
        let args = |line: &[&str]| {
            line.iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let document = document();
        let device: Vec<(&str, bool)> = document["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|command| {
                let name = command["command"].as_str().unwrap();
                let verb = name.strip_prefix("device ")?;
                Some((verb, command["hidden"] == true))
            })
            .collect();
        for verb in BETWEEN_HIDES {
            assert!(
                device.contains(&(*verb, true)),
                "device {verb} is not marked hidden"
            );
            assert!(admit(&args(&["device", verb])).is_ok(), "device {verb}");
        }
        for kept in [
            "list", "add", "remove", "retry", "share", "allow", "pause", "resume", "request",
            "update", "address", "switch",
        ] {
            assert!(
                device.contains(&(kept, false)),
                "device {kept} is not listed"
            );
        }
    }

    /// The option names that take more than one value type across the
    /// table, each with why it stays: changing either side changes a value
    /// type of the contract, which a calling tool matches exactly
    /// (`docs/delivery.md`, The contract a calling tool checks), so each
    /// waits for a release that changes the contract's format unless its
    /// reason says it is by design.
    const VALUE_TYPE_EXCEPTIONS: &[(&str, &str)] = &[
        (
            "--actor",
            "text on agent end|sleep|archive (any name an agent goes by), key on watch start|assign (an agent id); one type changes the contract",
        ),
        (
            "--brief",
            "by design: text on agent spawn, whose brief is typed as the first prompt and cannot carry a line break; body on automation add|edit, whose brief is kept and may span lines",
        ),
        (
            "--for",
            "by design: span (minutes or hours) for a mission's hold and delay, deadline (1h to 30d) for a wait",
        ),
        (
            "--timeout",
            "by design: a number on browser wait, a span with its unit (10s, 5m, 1h) on wait run, as --for is a span on a wait",
        ),
        (
            "--intent",
            "text on agent spawn, key on letter send|reply; a calling tool (sasu) matches both types",
        ),
        (
            "--key",
            "by design: a key's name on pane send, the asking machine's public key on device accept-ssh, which another Hide sends",
        ),
        (
            "--kind",
            "by design: a letter's kind (one_of) on letter send, an agent's kind (text) elsewhere",
        ),
        (
            "--request",
            "by design: the asking machine's request id (key) on device accept-ssh, which another Hide sends; a request's number (unsigned32) on session read",
        ),
        (
            "--source",
            "by design: which screen pane read takes (visible), and on file open a switch asking for an HTML file's text in place of its page, the View's Source",
        ),
        (
            "--verify",
            "unsigned on the commands that act on a page; one_of 300 on those that read one, which took only the default (KEPT_VERIFY)",
        ),
        (
            "--status",
            "by design: a mission node's status (working, done, dropped) and a plan step's, which can also go back to planned",
        ),
        (
            "--from",
            "a program name on bot send and reply, a starting position on session read",
        ),
        (
            "--name",
            "key on bot request (a bot's name), text elsewhere; one type changes the contract",
        ),
        (
            "--device",
            "text on every command that acts on a device (it was --machine, text), key on device accept-ssh, the asking machine's id, which another Hide sends",
        ),
        (
            "--json",
            "switch, and the retired plan document (json) on mission plan and task set, read as --inline only when a value follows it",
        ),
    ];

    /// The option names of `commands` that take more than one value type,
    /// with each retired option as the contract lists it (the value type of
    /// the option it is now, under its old name), less the `allowed` ones,
    /// and an allowed one that no longer does.
    fn value_type_problems(
        commands: &[Spec],
        table: &retired::Table,
        allowed: &[(&str, &str)],
    ) -> Vec<String> {
        // `one_of` with other values is another type: `--status` of a
        // mission node is not a plan step's.
        let kind = |value: Option<Input>| match value {
            None => "switch".to_owned(),
            Some(OneOf(values)) => {
                let mut values = values.to_vec();
                values.sort_unstable();
                format!("one_of[{}]", values.join(","))
            }
            Some(value) => value.name().to_owned(),
        };
        let mut types: std::collections::BTreeMap<&str, std::collections::BTreeSet<String>> =
            std::collections::BTreeMap::new();
        for spec in commands {
            for option in spec.options {
                types
                    .entry(option.name)
                    .or_default()
                    .insert(kind(option.value));
            }
            for flags in table
                .options
                .iter()
                .filter(|flags| flags.command == spec.words)
            {
                for flag in flags.renamed {
                    if let Some(now) = spec.options.iter().find(|option| option.name == flag.now) {
                        types.entry(flag.old).or_default().insert(kind(now.value));
                    }
                }
            }
        }
        let mut problems = Vec::new();
        for (name, kinds) in &types {
            if kinds.len() > 1 && !allowed.iter().any(|(allowed, _)| allowed == name) {
                problems.push(format!(
                    "{name} takes {kinds:?}; give it one value type or list it with its reason"
                ));
            }
        }
        for (name, _) in allowed {
            if types.get(name).is_none_or(|kinds| kinds.len() < 2) {
                problems.push(format!(
                    "{name} takes one value type now; drop its exception"
                ));
            }
        }
        problems
    }

    /// An option name takes one value type across the table, but for the
    /// exceptions with their reasons (`hided/AGENTS.md`, Options).
    #[test]
    fn an_option_name_takes_one_value_type_across_the_table() {
        assert_eq!(
            value_type_problems(COMMANDS, &retired::TABLE, VALUE_TYPE_EXCEPTIONS),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_value_type_guard_catches_a_second_type_and_a_stale_exception() {
        const WRONG: &[Spec] = &[
            spec(&["x", "add"], &[], &[optional("--depth", Text)], &[]),
            spec(&["x", "list"], &[], &[optional("--depth", Unsigned)], &[]),
            spec(&["x", "show"], &[], &[optional("--for", Span)], &[]),
            spec(
                &["x", "a"],
                &[],
                &[optional("--mode", OneOf(&["a", "b"]))],
                &[],
            ),
            spec(
                &["x", "b"],
                &[],
                &[optional("--mode", OneOf(&["a", "c"]))],
                &[],
            ),
        ];
        let empty = retired::Table {
            commands: &[],
            options: &[],
        };
        let problems = value_type_problems(WRONG, &empty, &[("--for", "two ranges")]).join("\n");
        assert!(problems.contains("--depth takes"), "{problems}");
        assert!(problems.contains("--mode takes"), "{problems}");
        assert!(
            problems.contains("--for takes one value type now"),
            "{problems}"
        );
    }

    /// The verbs of `commands` with no line in `registry`, and a line no
    /// command uses.
    fn verb_problems(commands: &[Spec], registry: &[(&str, &str)]) -> Vec<String> {
        let used: std::collections::BTreeSet<&str> = commands
            .iter()
            .filter_map(|spec| verb(spec.words))
            .collect();
        let mut problems = Vec::new();
        for verb in &used {
            match registry.iter().find(|(name, _)| name == verb) {
                None => problems.push(format!(
                    "hide … {verb} has no line in VERBS; add what it means, or use a verb that is there"
                )),
                Some((_, meaning)) if meaning.trim().is_empty() => {
                    problems.push(format!("{verb} has an empty line in VERBS"))
                }
                Some(_) => {}
            }
        }
        for (verb, _) in registry {
            if !used.contains(verb) {
                problems.push(format!("no command uses {verb}; drop its line from VERBS"));
            }
        }
        problems
    }

    /// Every verb of the table has its one line of meaning (`VERBS`).
    #[test]
    fn every_verb_of_the_table_is_in_the_registry() {
        assert_eq!(verb_problems(COMMANDS, VERBS), Vec::<String>::new());
        assert_eq!(verb(&["agent", "profile", "add"]), Some("add"));
        assert_eq!(verb(&["agent", "show", "here"]), Some("show"));
        assert_eq!(verb(&["inbox", "--hook"]), None);
        assert_eq!(verb(&["ps"]), None);
    }

    /// Every refusal `hide agent switch` lists tells its caller what to do
    /// about that one, never the words an unknown code gets.
    #[test]
    fn every_refusal_of_agent_switch_says_what_to_do_about_it() {
        use hide_core::coordination::switch_next_action;
        let switch = COMMANDS
            .iter()
            .find(|spec| spec.words == ["agent", "switch"])
            .unwrap();
        for code in switch.refusals {
            assert_ne!(switch_next_action(code), switch_next_action("?"), "{code}");
        }
    }

    #[test]
    fn the_verb_guard_catches_a_new_verb_and_an_unused_line() {
        const WRONG: &[Spec] = &[spec(&["x", "frobnicate"], &[], &[], &[])];
        let problems = verb_problems(WRONG, &[("list", "list things")]).join("\n");
        assert!(problems.contains("frobnicate has no line"), "{problems}");
        assert!(problems.contains("no command uses list"), "{problems}");
    }

    /// One `hide` line of a usage: the commands its leading words name
    /// (`ack|cancel|show` names three), the alternatives of the placeholder
    /// after them (`<id|name|pane|here>`), and the options it shows.
    struct UsageLine {
        commands: Vec<Vec<String>>,
        subjects: Vec<String>,
        options: std::collections::BTreeSet<String>,
        text: String,
    }

    fn usage_lines(text: &str) -> Vec<UsageLine> {
        let mut lines = Vec::new();
        for line in text.lines() {
            let line = line.trim().trim_start_matches("usage: ");
            let Some(rest) = line.strip_prefix("hide ") else {
                continue;
            };
            let mut commands: Vec<Vec<String>> = vec![Vec::new()];
            let mut words = rest.split_whitespace().peekable();
            while let Some(word) = words.peek() {
                let named = word.split('|').all(|alternative| {
                    alternative.starts_with(|c: char| c.is_ascii_lowercase())
                        && alternative
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                });
                if !named {
                    break;
                }
                commands = commands
                    .iter()
                    .flat_map(|command| {
                        word.split('|').map(move |alternative| {
                            let mut command = command.clone();
                            command.push(alternative.to_owned());
                            command
                        })
                    })
                    .collect();
                words.next();
            }
            let subjects = words
                .next()
                .and_then(|word| word.strip_prefix('<'))
                .and_then(|word| word.strip_suffix('>'))
                .map(|word| word.split('|').map(str::to_owned).collect())
                .unwrap_or_default();
            let options = line
                .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
                .filter(|word| word.starts_with("--") && word.len() > 2 && *word != "--help")
                .map(str::to_owned)
                .collect();
            lines.push(UsageLine {
                commands,
                subjects,
                options,
                text: line.to_owned(),
            });
        }
        lines
    }

    /// Commands of the table the usage leaves out, each with why: a program
    /// calls them and no person or agent types them. None today: the last,
    /// `inbox --confirm`, went with the hook-only commands, and `workspace
    /// bootstrap`, which a live check runs, is outside the table.
    const PROGRAM_ONLY: &[(&str, &str)] = &[];

    /// Options of the table the usage leaves out, each with why: a spelling
    /// a parser took by accident, kept so it still runs, and taught nowhere.
    const UNTAUGHT: &[(&str, &str)] = &[(
        "--verify",
        "browser snapshot, wait, screenshot, eval, console and network took --verify 300, the default, and refused every other value",
    )];

    /// Where the usage and the table disagree, both ways: a command of the
    /// table that `usage_of` (its `--help`) does not show, with every option
    /// the table gives it but `--json`, which a command that always prints
    /// JSON takes too; and a `hide` line of one of `usages` that names a
    /// command or an option the table does not have. A line of a topic
    /// outside the table is read only where the table names its command.
    fn usage_problems(
        commands: &[Spec],
        usage_of: &dyn Fn(&Spec) -> String,
        usages: &[(String, String)],
    ) -> Vec<String> {
        let mut problems = Vec::new();
        for spec in commands {
            let name = spec.words.join(" ");
            if hidden(spec) || PROGRAM_ONLY.iter().any(|(command, _)| *command == name) {
                continue;
            }
            let plain: Vec<&str> = spec
                .words
                .iter()
                .copied()
                .filter(|word| !word.starts_with('-'))
                .collect();
            let modes: Vec<&str> = spec
                .words
                .iter()
                .copied()
                .filter(|word| word.starts_with('-'))
                .collect();
            let text = usage_of(spec);
            let lines: Vec<UsageLine> = usage_lines(&text)
                .into_iter()
                .filter(|line| {
                    let named = line.commands.iter().any(|command| command == &plain)
                        || plain.split_last().is_some_and(|(subject, command)| {
                            line.commands.iter().any(|named| named == command)
                                && line
                                    .subjects
                                    .iter()
                                    .any(|alternative| alternative == subject)
                        });
                    named && modes.iter().all(|mode| line.options.contains(*mode))
                })
                .collect();
            if lines.is_empty() {
                problems.push(format!("hide {name} is not in its --help:\n{text}"));
                continue;
            }
            for option in spec.options {
                if option.name == "--help"
                    || (option.name == "--json" && option.value.is_none())
                    || (UNTAUGHT.iter().any(|(name, _)| *name == option.name)
                        && matches!(option.value, Some(OneOf(["300"]))))
                {
                    continue;
                }
                if !lines.iter().any(|line| line.options.contains(option.name)) {
                    problems.push(format!("hide {name} {} is not in its --help", option.name));
                }
            }
        }
        for (topic, text) in usages {
            for line in usage_lines(text) {
                for command in &line.commands {
                    if command.last().is_some_and(|word| word == "help") {
                        continue;
                    }
                    let named: Vec<&Spec> = commands
                        .iter()
                        .filter(|spec| {
                            spec.words
                                .iter()
                                .copied()
                                .filter(|word| !word.starts_with('-'))
                                .eq(command.iter().map(String::as_str))
                        })
                        .collect();
                    if named.is_empty() {
                        if command
                            .first()
                            .is_some_and(|word| TOPICS.contains(&word.as_str()))
                        {
                            problems.push(format!(
                                "the {topic} usage shows hide {}, which the table does not name: {}",
                                command.join(" "),
                                line.text
                            ));
                        }
                        continue;
                    }
                    for option in &line.options {
                        let known = named.iter().any(|spec| {
                            spec.words.contains(&option.as_str())
                                || spec
                                    .options
                                    .iter()
                                    .any(|known| known.name == option.as_str())
                        });
                        if !known {
                            problems.push(format!(
                                "the {topic} usage shows hide {} {option}, which the table does not give it",
                                command.join(" ")
                            ));
                        }
                    }
                }
            }
        }
        problems
    }

    /// What `hide <command> --help` prints.
    fn help_of(spec: &Spec) -> String {
        let mut line = hide_line(spec.words);
        line.push("--help".to_owned());
        match parse_args(&line) {
            Ok(CommandKind::Usage(text)) => text,
            Ok(CommandKind::AgentSpawnHelp) => crate::agent_cli::SPAWN_HELP.to_owned(),
            other => panic!("hide {} --help: {other:?}", spec.words.join(" ")),
        }
    }

    /// The usage of each topic a command of the table is under, and of the
    /// topics inside one.
    fn topic_usages() -> Vec<(String, String)> {
        // Every topic a command of the table is under, `checkout` and
        // `session` among them.
        let topics: std::collections::BTreeSet<&str> =
            COMMANDS.iter().map(|spec| spec.words[0]).collect();
        topics
            .into_iter()
            .map(|topic| (topic, None))
            .chain(SUBTOPICS.iter().map(|words| (words[0], Some(words[1]))))
            .map(|(topic, verb)| {
                let text = crate::cli::command_usage(topic, verb)
                    .unwrap_or_else(|| panic!("hide {topic} has no usage"));
                (
                    verb.map_or(topic.to_owned(), |verb| format!("{topic} {verb}")),
                    text,
                )
            })
            .collect()
    }

    /// Every topic a command of the table is under is a topic of
    /// `cli::TOPICS`: the one list the first screen, its `--help` and
    /// `hide help <topic>` read.
    #[test]
    fn every_topic_of_the_table_is_a_help_topic() {
        for spec in COMMANDS {
            let topic = spec.words[0];
            assert!(
                crate::cli::TOPICS.iter().any(|known| known.word == topic),
                "hide {topic} is in the contract table and not in cli::TOPICS"
            );
        }
    }

    /// Every command and option of the table is in its topic's `--help`,
    /// and every `hide` line and option of a usage is in the table
    /// (`hided/AGENTS.md`, Help).
    #[test]
    fn the_usage_and_the_table_name_the_same_commands_and_options() {
        assert_eq!(
            usage_problems(COMMANDS, &help_of, &topic_usages()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_usage_guard_catches_a_drift_either_way() {
        const TABLE: &[Spec] = &[
            spec(&["mission", "list"], &[], &[optional("--since", Span)], &[]),
            spec(&["mission", "show"], &[], &[], &[]),
        ];
        let usage = |_: &Spec| "usage:\n  hide mission list\n  hide mission settings".to_owned();
        let usages = [(
            "mission".to_owned(),
            "hide mission list [--limit <n>]\nhide mission take <id>".to_owned(),
        )];
        let problems = usage_problems(TABLE, &usage, &usages).join("\n");
        for caught in [
            "hide mission list --since is not in its --help",
            "hide mission show is not in its --help",
            "shows hide mission list --limit",
            "shows hide mission take, which the table does not name",
        ] {
            assert!(problems.contains(caught), "{caught} not in:\n{problems}");
        }
    }

    /// `hide` and `words`, as a command line.
    fn hide_line<S: AsRef<str>>(words: &[S]) -> Vec<String> {
        std::iter::once("hide")
            .chain(words.iter().map(AsRef::as_ref))
            .map(str::to_owned)
            .collect()
    }

    /// What is wrong with a retired-words table: an old spelling the parser
    /// reads otherwise than the command it is now, a retired (command, word)
    /// a current command uses, an option row whose command, option or
    /// values the contract table does not have.
    fn retired_problems(table: &retired::Table) -> Vec<String> {
        let mut problems = Vec::new();
        for row in table.commands.iter().filter(|row| row.old != row.now) {
            let old = row.old.join(" ");
            if let Some(spec) = COMMANDS.iter().find(|spec| spec.words.starts_with(row.old)) {
                problems.push(format!(
                    "retired hide {old} is used by hide {}",
                    spec.words.join(" ")
                ));
            }
            if let [topic] = row.old
                && TOPICS.contains(topic)
            {
                problems.push(format!("retired hide {old} is a topic of the table"));
            }
            let mut lines: Vec<Vec<String>> = COMMANDS
                .iter()
                .filter(|spec| spec.words.starts_with(row.now))
                .map(|spec| argv(spec, &[], None, spec.repeats.unwrap_or(1)))
                .collect();
            // A command outside the table is read by its words alone, or
            // with one subject after them (`session show <id>`), and must
            // be one: the parser reads both lines through the table, so a
            // row whose words now name nothing reads the same either way.
            if lines.is_empty() {
                let bare = hide_line(row.now);
                let mut subject = bare.clone();
                subject.push("probe-1".to_owned());
                let command = |line: &Vec<String>| {
                    !matches!(
                        parse_args(line),
                        Err(_) | Ok(CommandKind::Open | CommandKind::OpenPath { .. })
                    )
                };
                match [bare, subject].into_iter().find(command) {
                    Some(now) => lines.push(now),
                    None => {
                        problems.push(format!(
                            "hide {} names no command; the row would read hide {old} as nothing",
                            row.now.join(" ")
                        ));
                        lines.push(hide_line(row.now));
                    }
                }
            }
            // A topic of the table keeps its retired word's envelope.
            if let ([old_topic], [now_topic]) = (row.old, row.now)
                && TOPICS.contains(now_topic)
            {
                let envelopes = envelopes(table);
                if envelopes.get(*old_topic).is_none() || envelopes.get(*now_topic).is_none() {
                    problems.push(format!(
                        "the contract's envelopes have no {old_topic} beside {now_topic}"
                    ));
                }
            }
            for now in lines {
                let mut then = hide_line(row.old);
                then.extend_from_slice(&now[1 + row.now.len()..]);
                if parse_args(&then) != parse_args(&now) {
                    problems.push(format!(
                        "{} is not read as {}",
                        then.join(" "),
                        now.join(" ")
                    ));
                }
            }
        }
        for flags in table.options {
            let command = flags.command.join(" ");
            let Some(spec) = COMMANDS.iter().find(|spec| spec.words == flags.command) else {
                problems.push(format!("hide {command} is no command of the table"));
                continue;
            };
            let valued: std::collections::BTreeSet<&str> = spec
                .options
                .iter()
                .filter(|option| option.value.is_some())
                .map(|option| option.name)
                .collect();
            if valued != flags.valued.iter().copied().collect() {
                problems.push(format!(
                    "hide {command} takes a value for {valued:?}, the row says {:?}",
                    flags.valued
                ));
            }
            for flag in flags.renamed {
                let Some(now) = spec.options.iter().find(|option| option.name == flag.now) else {
                    problems.push(format!("hide {command} has no {}", flag.now));
                    continue;
                };
                if now.value.is_some() != (flag.arity > 0) {
                    problems.push(format!(
                        "hide {command} {} takes {} values",
                        flag.old, flag.arity
                    ));
                }
                // The old name stays in the contract as the retired option,
                // with the value type it had; a current option of the same
                // name would change that type, unless the old spelling is
                // the one with a value and the current one the switch of the
                // same name (`--json <plan>` beside a bare `--json`).
                if spec.options.iter().any(|option| {
                    option.name == flag.old && !(flag.only_with_value && option.value.is_none())
                }) {
                    problems.push(format!("retired hide {command} {} is used", flag.old));
                }
                let now_line = argv(spec, now.conflicts, None, spec.repeats.unwrap_or(1));
                let mut then = now_line.clone();
                if let Some(at) = then.iter().position(|word| word == flag.now) {
                    then[at] = flag.old.to_owned();
                }
                if parse_args(&then) != parse_args(&now_line) {
                    problems.push(format!(
                        "{} is not read as {}",
                        then.join(" "),
                        now_line.join(" ")
                    ));
                }
            }
        }
        problems
    }

    /// Every retired spelling reads as the command it is now, and no
    /// current command uses one (`hided/AGENTS.md`, Renaming).
    #[test]
    fn each_retired_spelling_parses_as_the_command_it_is_now() {
        assert_eq!(retired_problems(&retired::TABLE), Vec::<String>::new());
        assert_eq!(
            parse_args(&hide_line(&["plan", "set", "--json", "{\"nodes\": []}"])),
            parse_args(&hide_line(&["task", "set", "--inline", "{\"nodes\": []}"]))
        );
        // A bare `--json` is the switch every other command has, and
        // `--json <plan>` stays the retired spelling of `--inline`
        // (`design.md` D8), on both commands and in both orders.
        let plan = "{\"nodes\": []}";
        for (bare, inline) in [
            (
                vec!["mission", "plan", "--json", "--inline", plan],
                vec!["mission", "plan", "--inline", plan],
            ),
            (
                vec!["mission", "plan", "--inline", plan, "--json"],
                vec!["mission", "plan", "--inline", plan],
            ),
            (
                vec!["task", "set", "--json", "--file", "p.json"],
                vec!["task", "set", "--file", "p.json"],
            ),
            (
                vec!["task", "set", "--inline", plan, "--json"],
                vec!["task", "set", "--inline", plan],
            ),
            (
                vec!["mission", "plan", "--json", plan],
                vec!["mission", "plan", "--inline", plan],
            ),
            (
                vec!["task", "set", "--json", plan],
                vec!["task", "set", "--inline", plan],
            ),
        ] {
            let (bare, inline) = (hide_line(&bare), hide_line(&inline));
            assert!(admit(&bare[1..]).is_ok(), "{bare:?}");
            assert!(parse_args(&inline).is_ok(), "{inline:?}");
            assert_eq!(parse_args(&bare), parse_args(&inline), "{bare:?}");
        }
        assert!(matches!(
            parse_args(&hide_line(&["plan", "show"])),
            Ok(CommandKind::Plan(_))
        ));
    }

    /// A malformed line of a renamed Workspace command is refused in the
    /// same form under both spellings: JSON a program reads, not text.
    #[test]
    fn a_refused_old_spelling_answers_in_the_form_of_the_command_it_is_now() {
        for (old, now) in [
            ("workspace purpose", "checkout purpose"),
            ("workspace info extra", "checkout show extra"),
            ("workspace remove", "checkout remove"),
            ("workspace remove p --bogus", "checkout remove p --bogus"),
            ("view status", "view show"),
        ] {
            let (old, now) = (hide_line(&shell_words(old)), hide_line(&shell_words(now)));
            assert!(parse_args(&now).is_err(), "{now:?}");
            assert_eq!(parse_args(&old), parse_args(&now), "{old:?}");
            assert!(crate::cli::refuses_as_json(&now), "{now:?}");
            assert!(crate::cli::refuses_as_json(&old), "{old:?}");
        }
        for command in retired::TABLE.commands {
            assert_eq!(
                crate::cli::refuses_as_json(&hide_line(command.old)),
                crate::cli::refuses_as_json(&hide_line(command.now)),
                "{:?}",
                command.old
            );
        }
    }

    /// An old spelling of the second batch of names (`hided/AGENTS.md`, One
    /// name per thing) parses as the command it is now, and the rewrite
    /// leaves an option's value and the words after `--` as they are.
    #[test]
    fn an_old_spelling_keeps_its_values_and_the_words_after_dashes() {
        let parse = |line: &str| parse_args(&hide_line(&shell_words(line)));
        let same = |old: &str, now: &str| {
            let (then, today) = (parse(old), parse(now));
            assert!(today.is_ok(), "{now}: {today:?}");
            assert_eq!(then, today, "{old}");
            format!("{today:?}")
        };
        assert!(matches!(
            parse("workspace info"),
            Ok(CommandKind::WorkspaceInfo)
        ));
        assert!(matches!(
            parse("checkout show"),
            Ok(CommandKind::WorkspaceInfo)
        ));
        same(
            "workspace purpose 'fix login'",
            "checkout purpose 'fix login'",
        );
        same(
            "workspace remove ../w --force",
            "checkout remove ../w --force",
        );
        same(
            "inbox --ack letter-2~0123456789ab",
            "inbox ack letter-2~0123456789ab",
        );
        same("session record agent-7", "session show agent-7");
        same("view status browser-3", "view show browser-3");
        same(
            "skill on archify --agent codex",
            "skill on archify --kind codex",
        );
        same("mcp off github --agent pi", "mcp off github --kind pi");
        same(
            "mission plan --json '{\"nodes\": []}'",
            "mission plan --inline '{\"nodes\": []}'",
        );
        same(
            "plan set --json '{\"nodes\": []}'",
            "task set --inline '{\"nodes\": []}'",
        );
        same(
            "automation edit a1 --own-folder --task 'Say hi'",
            "automation edit a1 --no-repo --brief 'Say hi'",
        );
        // The value of a retired option that looks like one is its value.
        let added = same(
            "automation add --name n --task --folder --schedule 'daily 09:00' --kind claude",
            "automation add --name n --brief --folder --schedule 'daily 09:00' --kind claude",
        );
        assert!(
            added.contains("task: \"--folder\"") && added.contains("folder: None"),
            "{added}"
        );
        // The words after `--` are the server's.
        let edited = same(
            "mcp update fs -- server --agent codex --task t",
            "mcp edit fs -- server --agent codex --task t",
        );
        assert!(
            edited.contains("\"--agent\", \"codex\", \"--task\""),
            "{edited}"
        );
    }

    /// A bare `--json` on `mission plan` and `task set` is the switch, so
    /// `--file` conflicts with `--inline` and not with it; the retired
    /// `--json <plan>` names its own conflict with `--file` (`design.md` D8).
    #[test]
    fn a_bare_json_beside_file_is_no_conflict() {
        let document = document();
        for command in ["mission plan", "task set"] {
            let options = document["commands"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["command"] == command)
                .unwrap()["options"]
                .as_array()
                .unwrap();
            let file = options
                .iter()
                .find(|option| option["name"] == "--file")
                .unwrap();
            assert_eq!(file["conflicts"], json!(["--inline"]), "{command}");
            let retired = options
                .iter()
                .find(|option| option["name"] == "--json" && option["retired_for"] == "--inline")
                .unwrap();
            assert_eq!(retired["conflicts"], json!(["--file"]), "{command}");
        }
    }

    /// The commands only a hook once ran are gone (`design.md` D11): each
    /// answers with its usage, as a word that names no command does, and
    /// `workspace bootstrap`, which a program still runs, stays.
    #[test]
    fn the_hook_only_commands_are_gone() {
        let parse = |line: &str| parse_args(&hide_line(&shell_words(line)));
        for gone in [
            "workspace info --hook",
            "workspace status --hook",
            "workspace memory --event SessionStart --runtime claude --session s-1",
        ] {
            assert!(parse(gone).is_err(), "{gone}");
            assert!(!names(&shell_words(gone)), "{gone}");
        }
        assert!(matches!(
            parse("workspace bootstrap"),
            Ok(CommandKind::WorkspaceBootstrap)
        ));
    }

    /// `line` split as a POSIX shell splits it.
    fn shell_words(line: &str) -> Vec<String> {
        hide_shell::shell_line(line, hide_shell::Syntax::Posix)
            .commands
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    /// The retired-words guard catches a row the parser reads otherwise, a
    /// retired word a current command uses, and an option row that does
    /// not match the table.
    #[test]
    fn the_retired_words_guard_catches_a_wrong_row() {
        use retired::{Command, Flag, Flags, Table};
        const WRONG: Table = Table {
            commands: &[
                // Read as `task`, not as `agent`.
                Command {
                    old: &["plan"],
                    now: &["agent"],
                },
                // `ps` is a current command.
                Command {
                    old: &["ps"],
                    now: &["task"],
                },
                // A misspelt new word names nothing.
                Command {
                    old: &["letters"],
                    now: &["lettr"],
                },
                // `wait` has no envelope to keep beside `waits`.
                Command {
                    old: &["waits"],
                    now: &["wait"],
                },
            ],
            options: &[Flags {
                command: &["task", "node"],
                valued: &["--status"],
                renamed: &[Flag {
                    // `--line` is a current option of `task node`.
                    old: "--line",
                    now: "--pr",
                    arity: 1,
                    only_with_value: false,
                }],
            }],
        };
        let problems = retired_problems(&WRONG).join("\n");
        for caught in [
            "is not read as hide agent ",
            "retired hide ps is used by hide ps",
            "retired hide ps is a topic of the table",
            "hide task node takes a value for",
            "retired hide task node --line is used",
            "is not read as hide task node",
            "hide lettr names no command",
            "the contract's envelopes have no waits beside wait",
        ] {
            assert!(problems.contains(caught), "{caught} not in:\n{problems}");
        }
    }

    /// A retired command keeps its entry, the current one's own under its
    /// old words and marked with the command it is now, and a retired topic
    /// word keeps its envelope beside the new one: a calling tool that looks
    /// a command up by the words it types still finds it.
    #[test]
    fn a_retired_command_keeps_its_entry_and_its_envelope() {
        let document = document();
        let commands = document["commands"].as_array().unwrap();
        let entry = |name: &str| {
            let found: Vec<&Value> = commands
                .iter()
                .filter(|command| command["command"] == name)
                .collect();
            assert_eq!(found.len(), 1, "{name} is listed {} times", found.len());
            found[0].clone()
        };
        let names: Vec<&str> = commands
            .iter()
            .map(|command| command["command"].as_str().unwrap())
            .collect();
        for name in [
            "plan set",
            "plan node",
            "plan approve",
            "plan drop",
            "plan show",
            "request send",
            "request reply",
            "request show",
            "request cancel",
            "request ack",
        ] {
            assert!(names.contains(&name), "{name} is not listed");
        }
        // A calling tool written against `request` (sasu) finds its
        // arguments by the names it knows.
        assert_eq!(entry("request send")["arguments"][0]["name"], "target");
        assert_eq!(entry("request reply")["arguments"][0]["name"], "id");
        // Every row's spellings, each right after the command it is now.
        let mut retired = 0;
        for spec in COMMANDS {
            let now = spec.words.join(" ");
            for old in retired_spellings(spec, &retired::TABLE) {
                let old = old.join(" ");
                let mut then = entry(&old);
                assert_eq!(then["retired_for"], now.as_str());
                let mut current = entry(&now);
                assert!(current.get("retired_for").is_none());
                let follows = names.iter().position(|name| *name == old).unwrap()
                    > names.iter().position(|name| *name == now).unwrap();
                assert!(follows, "{old} comes before {now}");
                for value in [&mut then, &mut current] {
                    let map = value.as_object_mut().unwrap();
                    map.remove("command");
                    map.remove("retired_for");
                }
                assert_eq!(then, current, "{old}");
                retired += 1;
            }
        }
        assert_eq!(retired, names.len() - COMMANDS.len());
        assert_eq!(
            document["retired_words"],
            json!(
                retired::TABLE
                    .commands
                    .iter()
                    .map(|row| json!({"old": row.old, "now": row.now}))
                    .collect::<Vec<_>>()
            )
        );
        assert_eq!(
            document["retired_words"][0],
            json!({"old": ["plan"], "now": ["task"]})
        );
        assert_eq!(document["envelopes"]["plan"], document["envelopes"]["task"]);
        assert_eq!(
            document["envelopes"]["request"],
            document["envelopes"]["letter"]
        );
        // Every key, a retired topic's among them, says the one shape
        // (`changes.md` K2).
        let one = json!({"ok": "ok", "answer": "value", "code": "error.code"});
        for (topic, envelope) in document["envelopes"].as_object().expect("envelopes") {
            assert_eq!(envelope, &one, "{topic}");
        }
        for topic in [
            "browser", "file", "diff", "view", "links", "session", "memory",
        ] {
            assert!(document["envelopes"].get(topic).is_some(), "{topic}");
        }
    }

    /// The forms a later rename writes: an option row lists the old option
    /// beside the new one with its value and the option it is now, and a
    /// longer row that keeps an old spelling gives it no retired entry.
    #[test]
    fn a_retired_option_and_a_kept_spelling_are_listed_as_the_table_says() {
        use retired::{Command, Flag, Flags, Table};
        const TABLE: Table = Table {
            commands: &[
                Command {
                    old: &["plan"],
                    now: &["task"],
                },
                Command {
                    old: &["plan", "show"],
                    now: &["plan", "show"],
                },
                Command {
                    old: &["steps"],
                    now: &["task"],
                },
                Command {
                    old: &["steps", "peek"],
                    now: &["task", "show"],
                },
            ],
            options: &[Flags {
                command: &["task", "node"],
                valued: &["--status", "--line", "--pr", "--file"],
                renamed: &[Flag {
                    old: "--state",
                    now: "--status",
                    arity: 1,
                    only_with_value: false,
                }],
            }],
        };
        let commands = commands(&TABLE);
        let names: Vec<&str> = commands
            .iter()
            .map(|command| command["command"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"plan set") && !names.contains(&"plan show"));
        // The closest row alone spells `task show`: no `steps show`.
        assert!(names.contains(&"steps set") && names.contains(&"steps peek"));
        assert!(!names.contains(&"steps show"));
        for name in ["task node", "plan node"] {
            let node = commands
                .iter()
                .find(|command| command["command"] == name)
                .unwrap();
            let options = node["options"].as_array().unwrap();
            let status = options
                .iter()
                .find(|option| option["name"] == "--status")
                .unwrap();
            let state = options
                .iter()
                .find(|option| option["name"] == "--state")
                .unwrap();
            assert_eq!(state["retired_for"], "--status");
            assert_eq!(state["value"], status["value"]);
            assert_eq!(state["required"], false);
        }
    }

    /// Each command renames exactly the objects of its answer that carry an
    /// owned field (`cli_answer::RENAMES`, keyed by the command's words):
    /// every path a command lists is in its own answer's schema, in the
    /// core's words, and every object of that answer carrying `machine`,
    /// `machine_label` or `parent_machine` is listed, so a path the answer
    /// does not have and an answer the table misses both fail. A mission's
    /// and an automation's answers have no typed schema here (their
    /// `mission` and `automation` name their top keys only); a real answer
    /// of the real `hide` checks their paths (`web/e2e/mission-letters.spec.ts`,
    /// `hided/tests/it/automations.rs`).
    #[test]
    fn each_command_renames_exactly_the_paths_its_answer_has() {
        fn flat<'a>(root: &'a Value, schema: &'a Value) -> Vec<&'a Value> {
            let schema = match schema["$ref"].as_str() {
                Some(reference) => &root["definitions"][reference.rsplit('/').next().unwrap()],
                None => schema,
            };
            let mut all = vec![schema];
            for key in ["anyOf", "oneOf", "allOf"] {
                for inner in schema[key].as_array().into_iter().flatten() {
                    all.extend(flat(root, inner));
                }
            }
            all
        }
        /// Each path under `schema` whose object carries an owned field.
        fn owned(root: &Value, schema: &Value, path: &str, depth: usize, found: &mut Vec<String>) {
            if depth > 6 {
                return;
            }
            for object in flat(root, schema) {
                let Some(properties) = object["properties"].as_object() else {
                    continue;
                };
                if crate::cli_answer::FIELDS
                    .iter()
                    .any(|(old, _)| properties.contains_key(*old))
                    && !found.iter().any(|seen| seen == path)
                {
                    found.push(path.to_owned());
                }
                for (key, inner) in properties {
                    let step = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    for inner in flat(root, inner) {
                        if let Some(items) = inner.get("items") {
                            owned(root, items, &format!("{step}[]"), depth + 1, found);
                        } else if inner.get("properties").is_some() {
                            owned(root, inner, &step, depth + 1, found);
                        }
                    }
                }
            }
        }
        let untyped = |words: &[&str]| matches!(words.first(), Some(&"mission" | &"automation"));
        let schemas = core_answers();
        let document = document();
        let mut rows_used = Vec::new();
        for command in document["commands"].as_array().unwrap() {
            if command.get("retired_for").is_some() {
                continue;
            }
            let words: Vec<&str> = command["command"].as_str().unwrap().split(' ').collect();
            if untyped(&words) {
                continue;
            }
            let mut found = Vec::new();
            for printed in command["answers"].as_array().into_iter().flatten() {
                let printed = printed.as_str().unwrap();
                let name = crate::cli_answer::ANSWERS
                    .iter()
                    .find(|(_, new)| *new == printed)
                    .map_or(printed, |(old, _)| old);
                let schema = &schemas[name];
                owned(schema, schema, "", 0, &mut found);
            }
            let row = crate::cli_answer::RENAMES
                .iter()
                .filter(|row| words.starts_with(row.command))
                .max_by_key(|row| row.command.len());
            let listed: Vec<String> = row
                .map(|row| row.fields.iter().map(|path| (*path).to_owned()).collect())
                .unwrap_or_default();
            found.sort();
            let mut sorted = listed.clone();
            sorted.sort();
            assert_eq!(
                sorted,
                found,
                "hide {}: the paths its answer carries an owned field at",
                words.join(" ")
            );
            if let Some(row) = row {
                rows_used.push(row.command);
            }
        }
        // Every row names a command of the contract, by its exact words.
        for row in crate::cli_answer::RENAMES {
            let exact = document["commands"]
                .as_array()
                .unwrap()
                .iter()
                .any(|command| {
                    command["command"]
                        .as_str()
                        .unwrap()
                        .split(' ')
                        .eq(row.command.iter().copied())
                });
            assert!(exact, "{:?} is no command of the contract", row.command);
            if !untyped(row.command) && !row.fields.is_empty() {
                assert!(
                    rows_used.contains(&row.command),
                    "{:?} is no command's row",
                    row.command
                );
            }
        }
    }

    /// The contract says what the command line prints (format 2): every
    /// code a command declares, its answer names, the answer schemas' fields,
    /// the bot section and the variable are the edge's current spellings, and
    /// `renamed` maps each old one to them (`cli_answer`).
    #[test]
    fn the_contract_names_only_what_the_command_line_prints() {
        let document = document();
        let old = |table: &[(&str, &str)], word: &str| table.iter().any(|(from, _)| *from == word);
        for command in document["commands"].as_array().unwrap() {
            for code in command["refusals"].as_array().into_iter().flatten() {
                let code = code.as_str().unwrap();
                assert!(
                    !old(crate::cli_answer::CODES, code),
                    "{}: {code}",
                    command["command"]
                );
            }
            for answer in command["answers"].as_array().into_iter().flatten() {
                let answer = answer.as_str().unwrap();
                assert!(
                    !old(crate::cli_answer::ANSWERS, answer),
                    "{}: {answer}",
                    command["command"]
                );
            }
        }
        for code in document["bot"]["refusals"].as_object().unwrap().keys() {
            assert!(!old(crate::cli_answer::CODES, code), "bot: {code}");
        }
        assert_eq!(document["bot"]["choose"], crate::env::HIDE_BOT);
        assert!(document.get("access").is_none());
        for (name, _) in crate::cli_answer::ANSWERS {
            assert!(document["answers"].get(*name).is_none(), "{name}");
        }
        let schemas = document["answers"].to_string();
        for (field, _) in crate::cli_answer::FIELDS {
            assert!(!schemas.contains(&format!("\"{field}\"")), "{field}");
        }
        assert_eq!(
            document["answers"]["agent"]["properties"]["device_id"]["type"],
            "string"
        );
        assert_eq!(
            document["renamed"]["codes"]["machine_unknown"],
            "device_unknown"
        );
        assert_eq!(document["renamed"]["variables"]["HIDE_ACCESS"], "HIDE_BOT");
        // The topic's first word keeps its commands and envelope for good.
        for verb in ["join", "request", "status", "leave", "list"] {
            let entry = document["commands"]
                .as_array()
                .unwrap()
                .iter()
                .find(|command| command["command"] == format!("access {verb}"))
                .unwrap_or_else(|| panic!("access {verb}"));
            assert_eq!(entry["retired_for"], format!("bot {verb}"));
        }
        assert_eq!(
            document["envelopes"]["access"],
            document["envelopes"]["bot"]
        );
        // `--machine` stays on each command that took it, as `--device`'s
        // retired spelling.
        let spawn = document["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|command| command["command"] == "agent spawn")
            .unwrap();
        let machine = spawn["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|option| option["name"] == "--machine")
            .unwrap();
        assert_eq!(machine["retired_for"], "--device");
        assert_eq!(machine["value"]["type"], "text");
    }

    /// The committed copy is the contract this build exports, so a change to
    /// a command's options or answer fields shows in review as a change to
    /// `contracts/hide-cli.json`. Regenerate it with
    /// `target/debug/hide contract --json | python3 -m json.tool > contracts/hide-cli.json`.
    #[test]
    fn the_committed_contract_is_the_exported_one() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../contracts/hide-cli.json");
        let committed: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(
            committed == document(),
            "contracts/hide-cli.json differs from the exported contract; regenerate it as this test's comment says"
        );
    }
}
