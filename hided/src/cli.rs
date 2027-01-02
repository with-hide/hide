#![allow(clippy::disallowed_macros)] // the terminal is this command's output: it prints to the operator's own terminal and holds no lock

use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use hide_core::workspace_control::{Action, Edge};
use hide_platform::process;

use crate::env::{self, Env};
use crate::spawn::spawn_owned;
use crate::state_file::{self, DaemonState};

#[derive(Debug, Eq, PartialEq)]
pub enum CommandKind {
    Delivery(hide_core::delivery::Command),
    /// `hide import herdr [--yes]`: what this machine's Herdr session would
    /// bring into Hide's own engine, and with `--yes` the move (PRD
    /// engine-bundle-4-herdr-removal B17).
    ImportHerdr {
        yes: bool,
    },
    /// `hide agent spawn … --brief-file <path>` and `hide letter send|reply
    /// … --body-file <path>`: the command, whose text is read from `path` in
    /// the caller's account when it runs.
    DeliveryTextFile {
        command: hide_core::delivery::Command,
        path: String,
    },
    /// `hide mission …`: a Conductor's mission (PRD software-factory-conductor).
    Mission(crate::mission_cli::MissionCli),
    Plan(crate::plan_cli::PlanCli),
    /// `hide todo …`: the operator's to-dos on the task board.
    Todo(Box<crate::todo_cli::Parsed>),
    /// `hide wait …`: an agent's own wait (PRD core-wait D-21).
    Wait(crate::wait_cli::WaitCli),
    /// `hide automation …` (PRD automations B9, B10).
    Automation(crate::automation_cli::AutomationCli),
    /// `hide agent profile …` (PRD agent-profiles D-33).
    AgentProfile(hide_core::agent_profiles::ProfileCommand),
    /// `hide skill …` / `hide mcp …` (PRD skill-mcp-manager D-19).
    Store(hide_core::store_command::StoreCommand),
    /// `hide agent catalog [--device <id>]`.
    AgentCatalog {
        machine: Option<String>,
    },
    /// `hide ps [--all] [--here] [--json]`.
    Ps(crate::ps_cli::Options),
    /// `hide agent sleep <id> [--actor <id>]`.
    AgentSleep {
        id: String,
        actor: Option<String>,
    },
    /// `hide agent switch <id> --profile <name> [--actor <id>]`.
    AgentSwitch(crate::agent_cli::SwitchCli),
    /// `hide checkout remove <path> [--delete-branch] [--force]`.
    WorkspaceRemove(crate::worktree_cli::RemoveCli),
    /// `hide agent archive <id> [--actor <id>]`.
    AgentArchive {
        id: String,
        actor: Option<String>,
    },
    /// `hide session fold-ask <id> --reason <text>`: one of the caller's
    /// session's open questions, folded with its reason.
    FoldAsk {
        id: String,
        reason: String,
    },
    Device(crate::device_cli::DeviceCli),
    /// `hide phone pair|list|rename|remove`: the phones paired with this computer.
    Phone(crate::phone_cli::PhoneCli),
    /// `hide always-on …`: a paired machine's login item and firewall rules.
    AlwaysOn(crate::always_on::cli::Command),
    /// `hide bot request|status|leave|list`: an external tool's own
    /// connection.
    Access(crate::access_cli::AccessCli),
    /// `hide pane …`, `hide agent read` and `hide checkout purpose`.
    Pane(crate::pane_cli::PaneCli),
    Help,
    AgentSpawnHelp,
    /// `hide <command> … --help`: that command's usage, printed to stdout.
    Usage(String),
    /// `hide version [--json]`: this build's version, commit and contract.
    Version {
        json: bool,
    },
    /// `hide contract --json`: the contract of the commands tools call.
    Contract,
    Open,
    /// `hide <path>`, `hide .` or `hide open <path>`: the folder at `path`,
    /// as typed, opened as a project (`open_path`).
    OpenPath {
        path: String,
    },
    /// `hide connect`: `open` without the browser, answered as one JSON line
    /// for a host that loads the shell itself (the desktop app).
    Connect,
    Status {
        json: bool,
    },
    Stop {
        /// End the bots at work too, which otherwise work on in their rooms.
        bots: bool,
    },
    /// `hide restart --daemon <pid> --started <start>`: `stop`, then
    /// `connect`, for the daemon with that pid and start time only. A daemon runs it for itself when its pane holders
    /// died without saying why (`holder_restart`), so the start finds and
    /// settles them; it is not listed, as `connect` is not.
    Restart {
        daemon: u32,
        started: u64,
    },
    /// `hide runtime prepare`: the folder this package's runtime runs from,
    /// made first on Windows (`hide_kit::runtime`), as one JSON line for the
    /// desktop host.
    RuntimePrepare,
    Serve {
        keep_alive: bool,
    },
    Dev,
    BrowserOpen {
        target: String,
        wait: bool,
        request_id: Option<String>,
        /// `--repo <folder>`: the project to open in (D-57).
        repo: Option<String>,
    },
    BrowserConnect {
        display_id: Option<String>,
    },
    /// `hide browser <verb> <display> ...`: read or act on a page.
    BrowserPage(crate::browser_page::Command),
    /// `hide browser help`: the agent guide for the page commands.
    BrowserHelp,
    /// `hide guide [<topic>]`: the agent's guide to Hide (`crate::guide`),
    /// or the one section a topic names, as it prints.
    Guide(Option<String>),
    /// `hide issue help`: the guide for reporting a bug in Hide itself.
    IssueHelp,
    /// `hide workspace bootstrap`: the reference a program outside Hide's
    /// hooks registers this pane's checkout with, as `value.reference`.
    WorkspaceBootstrap,
    WorkspaceInfo,
    /// `hide view list [--session <id|here>]`: the checkout's Views, or
    /// the ones one session opened (PRD session-files D-31).
    ViewList {
        session: Option<String>,
    },
    ViewStatus {
        view_id: String,
    },
    WorkspaceAction {
        action: Action,
        request_id: Option<String>,
        /// `--repo <folder>` of `hide file open` and `hide diff open`: the
        /// project to open in (D-57); none for every other action.
        repo: Option<String>,
    },
    /// `hide links`: a read of the link record (PRD link-graph D-19).
    Links(hide_core::links::query::LinksQuery),
    /// `hide session list|record|read`: the Project's sessions, narrowed in
    /// three steps (PRD agent-session-read D-01).
    Session(crate::session_cli::Cli),
    /// `hide thread list|read`: Hide Bot's threads, read as `Session` is
    /// (PRD hide-bot-threads D-05).
    Thread(crate::thread_cli::Cli),
    /// `hide app read|fill|click|scroll|type|press|note|screenshot`: read and act inside
    /// another desktop app's window through the desktop host, and leave a line
    /// about how it works.
    App(crate::app_cli::Cli),
    /// `hide memory show|search|add|forget|undo|placed|building|unbuilt|outdated|skipped|stale|release`
    /// (PRD project-memory-v2 D-03, D-11; PRD memory-stale-cards).
    /// `hide memory …`; `json` asks for the answer as the one JSON line
    /// instead of its text, on the verbs whose words are not free text.
    Memory {
        command: hide_core::memory_command::MemoryCommand,
        json: bool,
    },
}

const LINKS_USAGE: &str = "hide links pr <number|#number|!number|address> [--all-projects]\nhide links issue <number> [--all-projects]\nhide links branch <name> [--all-projects]\nhide links session <id> [--all-projects]";

const MEMORY_USAGE: &str = "hide memory show|forget|undo|release|recheck <card> [--json]\nhide memory search <words>\nhide memory add <text>\nhide memory placed <card> <path> [--json]\nhide memory building <card> <branch> <path> [--json]\nhide memory unbuilt|outdated|skipped|stale <card> <reason>";

/// `hide browser`'s own commands; the page commands' lines follow them
/// ([`browser_usage`]).
const BROWSER_USAGE: &str = "hide browser open <url-or-path> [--wait] [--repo <path>] [--request-id <id>]\nhide browser connect [--display <id>]\nhide browser help";

/// Every `hide browser` command's line: its own, then each page command's.
fn browser_usage() -> String {
    std::iter::once(BROWSER_USAGE)
        .chain(
            crate::browser_page::VERBS
                .iter()
                .map(|verb| crate::browser_page::line(verb)),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

/// What an open with the `--beside` it no longer takes answers (PRD
/// unseen-agent-views D-24, B27): an agent's open is always a tab of the
/// active View area, and only the operator splits the areas.
pub(crate) const BESIDE_REMOVED: &str = "open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views";

/// `hide checkout …`: the checkout the caller's pane works in. A hook's
/// own `hide workspace …` commands are not listed.
const CHECKOUT_USAGE: &str = "hide checkout show\nhide checkout purpose <text>\nhide checkout remove <path> [--delete-branch] [--force]";

const FILE_USAGE: &str = "hide file open <path> [--source] [--repo <path>] [--request-id <id>]";

const DIFF_USAGE: &str = "hide diff open <path> [--repo <path>] [--request-id <id>]";

const OPEN_USAGE: &str = "usage: hide [open] [<path>]";

const IMPORT_USAGE: &str = "usage: hide import herdr [--yes]";

/// `hide connect` takes no word: the desktop host runs it alone, and a word
/// after it was ignored and the address printed (PRD external-connections
/// D-32, D-39), so a program that meant `hide bot` is refused instead.
const CONNECT_USAGE: &str = "usage: hide connect\n\
     Run hide directly on this computer. To talk with one bot, see hide bot --help.";

const VIEW_USAGE: &str = "hide view list [--session <id|here>]\nhide view show <view-id>\nhide view select|close <view-id> [--request-id <id>]\nhide view split <view-id> --area <area-id> --edge left|right|up|down [--request-id <id>]\nhide view move <view-id> --area <area-id> --index <n> [--request-id <id>]";

/// What `hide open --help` says past its line.
const OPEN_NOTE: &str = "A command's name wins over a folder of the same name: hide status is the command, hide ./status opens the folder status.\nOn a connected device, hide <path> works in a Hide pane there or in a plain ssh shell as the account Hide connects with, and brings Hide's window to that device's folder.";

/// What the help of `file`, `diff`, `view` and `browser` says past their
/// lines.
const SCREEN_NOTE: &str = "These commands act on the operator's screen: they need Hide's window open and a pane or shell inside a registered checkout, and never start Hide.";

/// What `hide links --help` says past its line.
const LINKS_NOTE: &str = "These commands need only a pane or shell inside a registered checkout and a running Hide, and read the project it is in unless --all-projects is given.";

/// What `hide session --help` says past its lines.
const SESSION_NOTE: &str = "These commands need a pane or shell inside a registered checkout and a running Hide, and read the sessions of the project it is in and of the connected devices' checkouts of its repository, as each checkout's origin names it (Desk, and a bot outside every checkout, read every project): list to scan one line per session, show to read one as its session record shows it, read for a few raw events around one request, rename to give one the name every screen calls it by (--clear goes back to its automatic name).";

/// What `hide memory --help` says past its line.
const MEMORY_NOTE: &str = "These commands read, add to and forget from the Project Memory of the project the pane or shell is in, which Hide keeps for the projects of its own device and of every linked device with a Memory reader.\nrelease ends a hold that an agent's stale report put on a card.\nrecheck has a card checked again, out of every hook until the check ends; an agent may ask only for a card its conversation was given. Run in a Hide shell pane with no agent, it also lets that card's text be reported stale once more.";

/// A topic's command lines as a wrong command or `--help` prints them: one
/// `usage:` line, then each form indented under it.
pub(crate) fn usage(lines: &str) -> String {
    let mut text = String::from("usage:");
    for line in lines.lines() {
        text.push_str("\n  ");
        text.push_str(line);
    }
    text
}

/// A refusal of `hide agent`'s parser as it is printed. The parser names no
/// reason with its own lines (`agent_cli::USAGE`), which are printed once.
fn wrong_agent(reason: String) -> String {
    if reason == crate::agent_cli::USAGE {
        usage(crate::agent_cli::USAGE)
    } else {
        format!("{reason}\n{}", usage(crate::agent_cli::USAGE))
    }
}

/// A parse refusal as it is printed: the reason when the parser named one,
/// then the topic's usage.
fn wrong(reason: String, lines: &str) -> String {
    if reason == lines {
        usage(lines)
    } else {
        format!("{reason}\n{}", usage(lines))
    }
}

/// Admits `args`, the words after `hide`, by the contract table
/// (`cli_contract::admit`): a refusal is printed with the topic's `lines`,
/// but for an option the command no longer takes, whose refusal says how to
/// run it without and stands alone.
fn admitted(args: &[String], lines: &str) -> Result<(), String> {
    crate::cli_contract::admit(args).map_err(|refusal| match refusal {
        crate::cli_contract::Refusal::Removed(refusal) => refusal.to_owned(),
        crate::cli_contract::Refusal::Unknown(reason) => format!("{reason}\n{}", usage(lines)),
    })
}

/// What `hide bot --help` says of a bot before it points at the guide.
const ACCESS_NOTE: &str = "Outside Hide's panes on this computer, run hide directly as the operator. Add --from <name> to send or reply to show the program's name. To connect to just one bot, get a code from the bot overview and run hide bot join <code>. The old request command only prints guidance.";

/// Where `hide bot --help` sends a connection for what each kind may do;
/// the guide holds `access_cli::USAGE` itself, so the pointer is added here.
const ACCESS_GUIDE_POINTER: &str = "For examples and connection limits, see hide guide bots.";

/// The usage `hide <topic> <verb> … --help` prints: the one of the parser
/// that reads the command, which for `agent profile` is not the `agent`
/// topic's own.
pub(crate) fn command_usage(topic: &str, verb: Option<&str>) -> Option<String> {
    match (topic, verb) {
        ("agent", Some("profile")) => Some(usage(crate::profile_cli::USAGE)),
        // `workspace` stays the word of a hook's own commands only
        // (`hided/AGENTS.md`, One name per thing); a person who asks for its
        // help is shown the topic it became.
        ("workspace", Some("--help" | "-h")) => topic_usage("checkout"),
        _ => topic_usage(topic),
    }
}

/// The usage `hide <topic> … --help` prints, for every topic of [`TOPICS`].
fn topic_usage(word: &str) -> Option<String> {
    TOPICS
        .iter()
        .find(|topic| topic.word == word)
        .map(|topic| (topic.usage)())
}

/// Where `hide --help` shows a topic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Shown {
    /// A row of the screen: the topic's group, then what it is for.
    Row(&'static str, &'static str),
    /// Named by the screen's first or last lines (`hide [open] [<path>]`,
    /// `hide guide`).
    Around,
    /// Left off the screen, for the reason given: no person or agent types
    /// it in their work.
    Off(&'static str),
}

/// A word that starts a command a person or an agent types, and what
/// `hide --help`, `hide <topic> --help` and `hide help <topic>` print for
/// it. A hook's and the host's own commands (`workspace`, `connect`,
/// `serve`, `dev`, `runtime`, `restart`) are not topics.
pub(crate) struct Topic {
    pub(crate) word: &'static str,
    pub(crate) shown: Shown,
    usage: fn() -> String,
}

/// Every topic, in the order `hide --help` lists them: the one list the
/// first screen, `hide <topic> --help`, `hide help <topic>` and the guide's
/// test of what an agent is taught read. A change of the first screen's
/// wording or grouping is an edit of this list (`hided/AGENTS.md`, Help).
pub(crate) const TOPICS: &[Topic] = &[
    Topic {
        word: "agent",
        shown: Shown::Row(
            "Agents",
            "spawn, list, show, read and end agents; their profiles",
        ),
        usage: || usage(crate::agent_cli::USAGE),
    },
    Topic {
        word: "ps",
        shown: Shown::Row("Agents", "the panes and agents running now, as a tree"),
        usage: || usage(crate::ps_cli::USAGE),
    },
    Topic {
        word: "pane",
        shown: Shown::Row(
            "Agents",
            "read a pane's screen, type into it, open one beside",
        ),
        usage: || usage(crate::pane_cli::USAGE),
    },
    Topic {
        word: "letter",
        shown: Shown::Row(
            "Letters",
            "send another agent a letter, answer one, show one",
        ),
        usage: || usage(crate::delivery_cli::LETTER_USAGE),
    },
    Topic {
        word: "inbox",
        shown: Shown::Row("Letters", "the letters that came to you"),
        usage: || usage(crate::delivery_cli::INBOX_USAGE),
    },
    Topic {
        word: "watch",
        shown: Shown::Row("Waiting", "watch an agent and be told when it goes quiet"),
        usage: || usage(crate::delivery_cli::WATCH_USAGE),
    },
    Topic {
        word: "wait",
        shown: Shown::Row(
            "Waiting",
            "wake when a pull request, a branch or a mission moves",
        ),
        usage: || usage(crate::wait_cli::USAGE),
    },
    Topic {
        word: "mission",
        shown: Shown::Row(
            "Missions",
            "plan and run agents that carry pull requests together",
        ),
        usage: || {
            format!(
                "{}\nHow a Conductor runs a mission: hide mission help.",
                usage(crate::mission_cli::USAGE)
            )
        },
    },
    Topic {
        word: "task",
        shown: Shown::Row("Missions", "your own plan's steps, drawn beside your pane"),
        usage: || {
            format!(
                "{}\nHow to keep your own plan: hide task help.",
                usage(crate::plan_cli::USAGE)
            )
        },
    },
    Topic {
        word: "todo",
        shown: Shown::Row(
            "Missions",
            "the operator's to-dos, and the one you were handed",
        ),
        usage: || {
            format!(
                "{}\n{}",
                usage(crate::todo_cli::USAGE),
                crate::todo_cli::NOTE
            )
        },
    },
    Topic {
        word: "automation",
        shown: Shown::Row("Missions", "agents that start on a schedule"),
        usage: || {
            format!(
                "{}\nHow to schedule an agent: hide automation help.",
                usage(crate::automation_cli::USAGE)
            )
        },
    },
    Topic {
        word: "checkout",
        shown: Shown::Row(
            "Project",
            "this pane's checkout: show, name its purpose, remove",
        ),
        usage: || usage(CHECKOUT_USAGE),
    },
    Topic {
        word: "session",
        shown: Shown::Row(
            "Project",
            "this project's past sessions: list, show, read, rename",
        ),
        usage: || format!("{}\n{SESSION_NOTE}", usage(crate::session_cli::USAGE)),
    },
    Topic {
        word: "memory",
        shown: Shown::Row(
            "Project",
            "Project Memory: what agents learned in this project",
        ),
        usage: || format!("{}\n{MEMORY_NOTE}", usage(MEMORY_USAGE)),
    },
    Topic {
        word: "links",
        shown: Shown::Row(
            "Project",
            "what links to a pull request, issue, branch or session",
        ),
        usage: || format!("{}\n{LINKS_NOTE}", usage(LINKS_USAGE)),
    },
    Topic {
        word: "file",
        shown: Shown::Row("Views", "open a file beside the pane, in Hide's window"),
        usage: || format!("{}\n{SCREEN_NOTE}", usage(FILE_USAGE)),
    },
    Topic {
        word: "diff",
        shown: Shown::Row("Views", "open a change beside the pane"),
        usage: || format!("{}\n{SCREEN_NOTE}", usage(DIFF_USAGE)),
    },
    Topic {
        word: "view",
        shown: Shown::Row(
            "Views",
            "list, select, split, move and close the open Views",
        ),
        usage: || format!("{}\n{SCREEN_NOTE}", usage(VIEW_USAGE)),
    },
    Topic {
        word: "browser",
        shown: Shown::Row(
            "Views",
            "open a page beside the pane, then read or drive it",
        ),
        usage: || format!("{}\n{SCREEN_NOTE}", usage(&browser_usage())),
    },
    Topic {
        word: "app",
        shown: Shown::Row("Views", "read and act inside another app's window"),
        usage: || format!("{}\n{}", usage(crate::app_cli::USAGE), crate::app_cli::NOTE),
    },
    Topic {
        word: "device",
        shown: Shown::Row("Devices", "connect the machines this Hide works on"),
        usage: || usage(crate::device_cli::USAGE),
    },
    Topic {
        word: "phone",
        shown: Shown::Row(
            "Devices",
            "pair a phone with this computer, list and remove them",
        ),
        usage: || usage(crate::phone_cli::USAGE),
    },
    Topic {
        word: "bot",
        shown: Shown::Row("Bots", "talk with a bot, or connect, from outside Hide"),
        usage: || {
            usage(&format!(
                "{}\n{ACCESS_NOTE}\n{ACCESS_GUIDE_POINTER}",
                crate::access_cli::USAGE
            ))
        },
    },
    Topic {
        word: "skill",
        shown: Shown::Row("Tools", "the skills Hide gives every agent"),
        usage: || usage(crate::store_cli::SKILL_USAGE),
    },
    Topic {
        word: "mcp",
        shown: Shown::Row("Tools", "the MCP servers Hide gives every agent"),
        usage: || usage(crate::store_cli::MCP_USAGE),
    },
    Topic {
        word: "thread",
        shown: Shown::Row(
            "Hide",
            "Hide Bot's threads: list, search, read, open, stop, ask",
        ),
        usage: || usage(crate::thread_cli::USAGE),
    },
    Topic {
        word: "status",
        shown: Shown::Row("Hide", "whether Hide is running"),
        usage: || "usage: hide status [--json]".to_owned(),
    },
    Topic {
        word: "stop",
        shown: Shown::Row("Hide", "stop Hide's background service"),
        usage: || STOP_USAGE.to_owned(),
    },
    Topic {
        word: "version",
        shown: Shown::Row("Hide", "this build's version"),
        usage: || "usage: hide version [--json]".to_owned(),
    },
    Topic {
        word: "guide",
        shown: Shown::Around,
        usage: || crate::guide::USAGE.to_owned(),
    },
    Topic {
        word: "issue",
        shown: Shown::Row("Hide", "how to report a bug in Hide itself"),
        usage: || usage(crate::issue_cli::USAGE),
    },
    Topic {
        word: "contract",
        shown: Shown::Row("Hide", "the commands tools call, as JSON"),
        usage: || "usage: hide contract --json".to_owned(),
    },
    Topic {
        word: "open",
        shown: Shown::Around,
        usage: || format!("{OPEN_USAGE}\n{OPEN_NOTE}"),
    },
    Topic {
        word: "import",
        shown: Shown::Off("a person's one-time move from the engine Hide ran before"),
        usage: || IMPORT_USAGE.to_owned(),
    },
    Topic {
        word: "always-on",
        shown: Shown::Off(
            "the desktop host and a pairing call it; docs/INSTALL.md gives the one line a person types, at uninstall",
        ),
        usage: || crate::always_on::cli::USAGE.to_owned(),
    },
];

/// The first screen's lines above its topics.
const SCREEN_TOP: &str = "usage: hide [open] [<path>]       open Hide, or a folder in it as a project\n       hide <topic> [<verb>] ...  run one of a topic's commands\n\n";

/// The first screen's lines below its topics.
const SCREEN_END: &str = "\nA topic's commands: hide <topic> --help, or hide help <topic>.\nThe guide to working in Hide: hide guide, or one part: hide guide <part>.\nA folder named like a topic: hide ./<name>, or hide open <name>.\n";

/// `hide --help`, `hide help` and `hide -h`: one screen of the topics by
/// group, each with what it is for; a topic's commands are its own
/// `--help`.
pub(crate) fn help_text() -> String {
    let mut text = String::from(SCREEN_TOP);
    let mut last = "";
    for topic in TOPICS {
        let Shown::Row(group, line) = topic.shown else {
            continue;
        };
        let label = if group == last { "" } else { group };
        last = group;
        text.push_str(&format!("{label:<11}{:<12}{line}\n", topic.word));
    }
    text.push_str(SCREEN_END);
    text
}

/// `hide help <topic> …`: what `hide <topic> … --help` prints, read by the
/// same parser, so the two never differ; a line that names no topic is
/// refused with where the topics are.
fn help_of(words: &[String]) -> Result<CommandKind, String> {
    let line: Vec<String> = std::iter::once("hide")
        .chain(words.iter().map(String::as_str))
        .chain(std::iter::once("--help"))
        .map(str::to_owned)
        .collect();
    match parse_args(&line) {
        Ok(kind @ (CommandKind::Usage(_) | CommandKind::AgentSpawnHelp)) => Ok(kind),
        _ => Err(format!(
            "unknown topic: hide help {} (run hide --help for the topics)",
            words.join(" ")
        )),
    }
}

/// The version this build reports: `HIDE_VERSION` when it was built (a
/// package passes the version it ships), else the crate's own.
pub const VERSION: &str = crate::VERSION;

/// This build's place in main's history (`HIDE_BUILD_ORDER`, its
/// first-parent commit count), which orders two builds of one release
/// (`build_order`); 0 for a build no package numbered.
pub const ORDER: u64 = count(env!("HIDE_BUILD_ORDER"));

/// A count `build.rs` checked is digits only.
const fn count(digits: &str) -> u64 {
    let digits = digits.as_bytes();
    let (mut value, mut index) = (0_u64, 0);
    while index < digits.len() {
        value = value * 10 + (digits[index] - b'0') as u64;
        index += 1;
    }
    value
}

/// The commit this build was made from, when it was built from a checkout.
pub const COMMIT: Option<&str> = match env!("HIDE_BUILD_COMMIT").as_bytes() {
    [] => None,
    _ => Some(env!("HIDE_BUILD_COMMIT")),
};

/// This build as its release names it: what the release's device kit
/// manifest must name before a kit of it is fetched
/// (with-hide/hide-private#501 decision 1).
pub const RELEASE: hide_node::ssh::host::ReleaseIdentity = hide_node::ssh::host::ReleaseIdentity {
    version: VERSION,
    commit: COMMIT,
    order: ORDER,
};

/// Whether a line `parse_args` refuses is answered as JSON on stdout
/// (`invalid_arguments` with the usage as its next action) rather than as
/// text on stderr: the Workspace commands, which a program reads. The topic
/// is read after the retired-words table, so an old spelling answers in the
/// form of the command it is now.
pub fn refuses_as_json(args: &[String]) -> bool {
    let words = hide_shell::retired::current(args.get(1..).unwrap_or_default());
    matches!(
        words.first().map(String::as_str),
        Some("checkout" | "workspace" | "file" | "diff" | "view" | "browser")
    )
}

/// A daemon's command, or one whose text waits in a file until it runs.
fn delivery(command: hide_core::delivery::Command, text_file: Option<String>) -> CommandKind {
    match text_file {
        Some(path) => CommandKind::DeliveryTextFile { command, path },
        None => CommandKind::Delivery(command),
    }
}

pub fn parse_args(args: &[String]) -> Result<CommandKind, String> {
    // A retired spelling (`hide plan` for `hide task`) is read as the
    // command it is now before anything else reads a word: the one table
    // every reader of a `hide` command shares (`hide_shell::retired`).
    let renamed: Vec<String> = args
        .first()
        .cloned()
        .into_iter()
        .chain(hide_shell::retired::current(
            args.get(1..).unwrap_or_default(),
        ))
        .collect();
    let args = renamed.as_slice();
    // `--help` or `-h` ending any command asks for that command's usage;
    // the guide of `agent spawn` answers it itself, and a topic's guide is
    // its `help` verb (`hide mission help`).
    if let (Some(topic), Some("--help" | "-h")) = (
        args.get(1).map(String::as_str),
        args.last().filter(|_| args.len() > 2).map(String::as_str),
    ) && args[2..] != ["spawn", "--help"]
        && let Some(text) = command_usage(topic, args.get(2).map(String::as_str))
    {
        return Ok(CommandKind::Usage(text));
    }
    let mut iter = args.iter().skip(1);
    match iter.next().map(String::as_str) {
        Some("help" | "--help" | "-h") if iter.next().is_none() => Ok(CommandKind::Help),
        // `hide help <topic> …` is `hide <topic> … --help`, read once.
        Some("help") => help_of(&args[2..]),
        Some("--version") if iter.next().is_none() => Ok(CommandKind::Version { json: false }),
        Some("version") => match (iter.next().map(String::as_str), iter.next()) {
            (None, _) => Ok(CommandKind::Version { json: false }),
            (Some("--json"), None) => Ok(CommandKind::Version { json: true }),
            _ => Err("usage: hide version [--json]".to_owned()),
        },
        Some("guide") => match (iter.next(), iter.next()) {
            (None, _) => Ok(CommandKind::Guide(None)),
            (Some(topic), None) => crate::guide::section(topic)
                .map(|section| CommandKind::Guide(Some(section)))
                .ok_or_else(|| crate::guide::unknown_topic(topic)),
            _ => Err(crate::guide::USAGE.to_owned()),
        },
        Some("issue") => match (iter.next().map(String::as_str), iter.next()) {
            (Some("help" | "--help"), None) => Ok(CommandKind::IssueHelp),
            _ => Err(usage(crate::issue_cli::USAGE)),
        },
        Some("contract") => match (iter.next().map(String::as_str), iter.next()) {
            (Some("--json"), None) => Ok(CommandKind::Contract),
            _ => Err("usage: hide contract --json".to_owned()),
        },
        None => Ok(CommandKind::Open),
        Some("open") => match (iter.next(), iter.next()) {
            (None, _) => Ok(CommandKind::Open),
            (Some(path), None) if !path.is_empty() && !path.starts_with('-') => {
                Ok(CommandKind::OpenPath { path: path.clone() })
            }
            _ => Err(OPEN_USAGE.to_owned()),
        },
        Some("connect") => match iter.next() {
            None => Ok(CommandKind::Connect),
            Some(word) => Err(format!(
                "unknown word after hide connect: {word}\n{CONNECT_USAGE}"
            )),
        },
        Some("status") => {
            let json = iter.any(|arg| arg == "--json");
            Ok(CommandKind::Status { json })
        }
        Some("stop") => match (iter.next().map(String::as_str), iter.next()) {
            (None, _) => Ok(CommandKind::Stop { bots: false }),
            (Some("--bots"), None) => Ok(CommandKind::Stop { bots: true }),
            _ => Err(STOP_USAGE.to_owned()),
        },
        Some("always-on") => crate::always_on::cli::parse(&args[2..]).map(CommandKind::AlwaysOn),
        Some("restart") => match (
            iter.next().map(String::as_str),
            iter.next().and_then(|pid| pid.parse().ok()),
            iter.next().map(String::as_str),
            iter.next().and_then(|start| start.parse().ok()),
            iter.next(),
        ) {
            (Some("--daemon"), Some(daemon), Some("--started"), Some(started), None) => {
                Ok(CommandKind::Restart { daemon, started })
            }
            _ => Err("usage: hide restart --daemon <pid> --started <start>".to_owned()),
        },
        Some("import") => match (
            iter.next().map(String::as_str),
            iter.next().map(String::as_str),
            iter.next(),
        ) {
            (Some("herdr"), None, None) => Ok(CommandKind::ImportHerdr { yes: false }),
            (Some("herdr"), Some("--yes"), None) => Ok(CommandKind::ImportHerdr { yes: true }),
            _ => Err(IMPORT_USAGE.to_owned()),
        },
        Some("runtime") => match (iter.next().map(String::as_str), iter.next()) {
            (Some("prepare"), None) => Ok(CommandKind::RuntimePrepare),
            _ => Err("usage: hide runtime prepare".to_owned()),
        },
        Some("serve") => {
            let keep_alive = iter.any(|arg| arg == "--keep-alive");
            Ok(CommandKind::Serve { keep_alive })
        }
        Some("dev") => Ok(CommandKind::Dev),
        Some("agent") if args[2..] == ["spawn", "--help"] => Ok(CommandKind::AgentSpawnHelp),
        Some("agent") if matches!(args.get(2).map(String::as_str), Some("sleep" | "archive")) => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::agent_cli::USAGE)))?;
            let archive = args[2] == "archive";
            let args = args[3..]
                .iter()
                .filter(|arg| *arg != "--json")
                .cloned()
                .collect::<Vec<_>>();
            crate::agent_cli::parse_id_and_actor(&args)
                .map(|(id, actor)| {
                    if archive {
                        CommandKind::AgentArchive { id, actor }
                    } else {
                        CommandKind::AgentSleep { id, actor }
                    }
                })
                .map_err(wrong_agent)
        }
        Some("agent") if args.get(2).map(String::as_str) == Some("switch") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::agent_cli::USAGE)))?;
            let args = args[3..]
                .iter()
                .filter(|arg| *arg != "--json")
                .cloned()
                .collect::<Vec<_>>();
            crate::agent_cli::parse_switch(&args)
                .map(CommandKind::AgentSwitch)
                .map_err(wrong_agent)
        }
        Some("agent") if args.get(2).map(String::as_str) == Some("read") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::agent_cli::USAGE)))?;
            // The pane module reads it and names its own lines as the
            // reason; the command is the agent topic's.
            crate::pane_cli::parse_agent_read(&args[3..])
                .map(CommandKind::Pane)
                .map_err(|reason| {
                    wrong_agent(if reason == crate::pane_cli::USAGE {
                        crate::agent_cli::USAGE.to_owned()
                    } else {
                        reason
                    })
                })
        }
        Some("pane") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::pane_cli::USAGE)))?;
            crate::pane_cli::parse(&args[2..])
                .map(CommandKind::Pane)
                .map_err(|reason| wrong(reason, crate::pane_cli::USAGE))
        }
        Some("agent") if args.get(2).map(String::as_str) == Some("profile") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::profile_cli::USAGE)))?;
            crate::profile_cli::parse(&args[3..])
                .map(CommandKind::AgentProfile)
                .map_err(|reason| wrong(reason, crate::profile_cli::USAGE))
        }
        Some(topic @ ("skill" | "mcp")) => {
            let (kind, usage_text) = if topic == "skill" {
                (
                    hide_kit::store::ItemKind::Skill,
                    crate::store_cli::SKILL_USAGE,
                )
            } else {
                (hide_kit::store::ItemKind::Mcp, crate::store_cli::MCP_USAGE)
            };
            if matches!(
                args.get(2).map(String::as_str),
                None | Some("help" | "--help")
            ) {
                println!("{usage_text}");
                std::process::exit(0);
            }
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(usage_text)))?;
            crate::store_cli::parse(kind, &args[2..])
                .map(CommandKind::Store)
                .map_err(|reason| wrong(reason, usage_text))
        }
        Some("agent") if args.get(2).map(String::as_str) == Some("catalog") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::agent_cli::USAGE)))?;
            parse_catalog(&args[3..])
        }
        Some("mission") if matches!(args.get(2).map(String::as_str), Some("help" | "--help")) => {
            crate::mission_cli::parse(args[2..].iter()).map(CommandKind::Mission)
        }
        Some("mission") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::mission_cli::USAGE)))?;
            crate::mission_cli::parse(iter)
                .map(CommandKind::Mission)
                .map_err(|reason| wrong(reason, crate::mission_cli::USAGE))
        }
        Some("task") if matches!(args.get(2).map(String::as_str), Some("help" | "--help")) => {
            crate::plan_cli::parse(args[2..].iter()).map(CommandKind::Plan)
        }
        Some("task") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::plan_cli::USAGE)))?;
            crate::plan_cli::parse(iter)
                .map(CommandKind::Plan)
                .map_err(|reason| wrong(reason, crate::plan_cli::USAGE))
        }
        Some("todo") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::todo_cli::USAGE)))?;
            crate::todo_cli::parse(&args[2..])
                .map(|parsed| CommandKind::Todo(Box::new(parsed)))
                .map_err(|reason| wrong(reason, crate::todo_cli::USAGE))
        }
        Some("wait") if matches!(args.get(2).map(String::as_str), Some("help" | "--help")) => {
            crate::wait_cli::parse(args[2..].iter()).map(CommandKind::Wait)
        }
        Some("wait") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::wait_cli::USAGE)))?;
            crate::wait_cli::parse(iter)
                .map(CommandKind::Wait)
                .map_err(|reason| wrong(reason, crate::wait_cli::USAGE))
        }
        Some("automation")
            if matches!(args.get(2).map(String::as_str), Some("help" | "--help")) =>
        {
            crate::automation_cli::parse(&args[2..]).map(CommandKind::Automation)
        }
        Some("automation") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::automation_cli::USAGE)))?;
            crate::automation_cli::parse(&args[2..])
                .map(CommandKind::Automation)
                .map_err(|reason| wrong(reason, crate::automation_cli::USAGE))
        }
        Some("agent") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::agent_cli::USAGE)))?;
            crate::agent_cli::parse(iter)
                .map_err(wrong_agent)
                .map(|parsed| delivery(parsed.command, parsed.brief_file))
        }
        Some("ps") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::ps_cli::USAGE)))?;
            crate::ps_cli::parse(iter)
                .map(CommandKind::Ps)
                .map_err(|reason| wrong(reason, crate::ps_cli::USAGE))
        }
        Some("device") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::device_cli::USAGE)))?;
            crate::device_cli::parse(iter)
                .map(CommandKind::Device)
                .map_err(|reason| wrong(reason, crate::device_cli::USAGE))
        }
        Some("phone") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::phone_cli::USAGE)))?;
            crate::phone_cli::parse(iter)
                .map(CommandKind::Phone)
                .map_err(|reason| wrong(reason, crate::phone_cli::USAGE))
        }
        Some("bot") => {
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(crate::access_cli::USAGE)))?;
            crate::access_cli::parse(iter)
                .map(CommandKind::Access)
                .map_err(|reason| wrong(reason, crate::access_cli::USAGE))
        }
        Some(topic @ ("letter" | "inbox" | "watch")) => {
            let lines = crate::delivery_cli::usage(topic);
            crate::cli_contract::admit(&args[1..])
                .map_err(|refusal| format!("{refusal}\n{}", usage(lines)))?;
            crate::delivery_cli::parse(topic, iter)
                .map(|parsed| delivery(parsed.command, parsed.body_file))
                .map_err(|reason| wrong(reason, lines))
        }
        Some("browser") if args.get(2).map(String::as_str) == Some("help") => match args.get(3) {
            None => Ok(CommandKind::BrowserHelp),
            Some(_) => Err(usage(&browser_usage())),
        },
        Some("browser") => {
            admitted(&args[1..], &browser_usage())?;
            parse_browser(iter)
        }
        // A program's own command; `workspace info`, `purpose` and
        // `remove` are read as `checkout` by the retired-words table.
        Some("workspace") => match iter.next().map(String::as_str) {
            Some("bootstrap") if iter.next().is_none() => Ok(CommandKind::WorkspaceBootstrap),
            _ => Err(usage(CHECKOUT_USAGE)),
        },
        Some("checkout") => match iter.next().map(String::as_str) {
            Some("show") => match iter.next() {
                None => Ok(CommandKind::WorkspaceInfo),
                Some(_) => Err(usage(CHECKOUT_USAGE)),
            },
            Some("purpose") => {
                crate::cli_contract::admit(&args[1..])
                    .map_err(|refusal| format!("{refusal}\n{}", usage(CHECKOUT_USAGE)))?;
                crate::pane_cli::parse_purpose(&args[3..])
                    .map(CommandKind::Pane)
                    .map_err(|reason| wrong(reason, crate::pane_cli::PURPOSE_USAGE))
            }
            Some("remove") => {
                crate::cli_contract::admit(&args[1..])
                    .map_err(|refusal| format!("{refusal}\n{}", usage(CHECKOUT_USAGE)))?;
                crate::worktree_cli::parse(&args[3..])
                    .map(CommandKind::WorkspaceRemove)
                    .map_err(|reason| wrong(reason, crate::worktree_cli::USAGE))
            }
            _ => Err(usage(CHECKOUT_USAGE)),
        },
        Some(topic @ ("file" | "diff")) => {
            let lines = if topic == "file" {
                FILE_USAGE
            } else {
                DIFF_USAGE
            };
            admitted(&args[1..], lines)?;
            parse_open(iter, topic == "file").map_err(|reason| wrong(reason, lines))
        }
        Some("view") => {
            admitted(&args[1..], VIEW_USAGE)?;
            parse_view(iter).map_err(|reason| wrong(reason, VIEW_USAGE))
        }
        Some("links") => {
            // `--all-projects` is read wherever it stands, before the
            // target's words too; the table reads it after them.
            let mut words: Vec<String> = args[1..]
                .iter()
                .filter(|word| *word != "--all-projects")
                .cloned()
                .collect();
            if words.len() + 1 < args.len() {
                words.push("--all-projects".to_owned());
            }
            admitted(&words, LINKS_USAGE)?;
            parse_links(iter).map_err(|reason| wrong(reason, LINKS_USAGE))
        }
        Some("session") if args.get(2).map(String::as_str) == Some("fold-ask") => {
            admitted(&args[1..], crate::session_cli::USAGE)?;
            let args = args[3..]
                .iter()
                .filter(|arg| *arg != "--json")
                .cloned()
                .collect::<Vec<_>>();
            crate::session_cli::parse_fold_ask(&args)
                .map(|(id, reason)| CommandKind::FoldAsk { id, reason })
                .map_err(|reason| wrong(reason, crate::session_cli::USAGE))
        }
        Some("session") => {
            admitted(&args[1..], crate::session_cli::USAGE)?;
            crate::session_cli::parse(iter)
                .map(CommandKind::Session)
                .map_err(|reason| wrong(reason, crate::session_cli::USAGE))
        }
        Some("thread") => {
            admitted(&args[1..], crate::thread_cli::USAGE)?;
            crate::thread_cli::parse(iter)
                .map(CommandKind::Thread)
                .map_err(|reason| wrong(reason, crate::thread_cli::USAGE))
        }
        Some("app") => {
            admitted(&args[1..], crate::app_cli::USAGE)?;
            crate::app_cli::parse(iter)
                .map(CommandKind::App)
                .map_err(|reason| wrong(reason, crate::app_cli::USAGE))
        }
        Some("memory") => {
            admitted(&args[1..], MEMORY_USAGE)?;
            parse_memory(iter).map_err(|reason| wrong(reason, MEMORY_USAGE))
        }
        // Every command's name is matched above, so a word that names none
        // is a folder (`hide ./status` reaches a folder named like one).
        Some(path) if !path.is_empty() && !path.starts_with('-') && iter.next().is_none() => {
            Ok(CommandKind::OpenPath {
                path: path.to_owned(),
            })
        }
        Some(other) => Err(format!(
            "unknown command: hide {other} (run hide --help for the topics)"
        )),
    }
}

fn parse_catalog(args: &[String]) -> Result<CommandKind, String> {
    let args: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--json")
        .collect();
    match args.as_slice() {
        [] => Ok(CommandKind::AgentCatalog { machine: None }),
        ["--device", machine]
            if !machine.is_empty()
                && !machine.starts_with('-')
                && machine.len() <= 256
                && !machine.chars().any(char::is_control) =>
        {
            Ok(CommandKind::AgentCatalog {
                machine: Some((*machine).to_owned()),
            })
        }
        _ => Err("usage: hide agent catalog [--device <device id>]".to_owned()),
    }
}

fn parse_links<'a>(iter: impl Iterator<Item = &'a String>) -> Result<CommandKind, String> {
    use hide_core::links::query::{LinksQuery, QueryTarget};
    let mut all_projects = false;
    let mut words = Vec::new();
    for word in iter {
        if word == "--all-projects" && !all_projects {
            all_projects = true;
        } else if word.starts_with('-') {
            return Err(LINKS_USAGE.to_owned());
        } else {
            words.push(word.as_str());
        }
    }
    let number = |value: &str| {
        value
            .strip_prefix('#')
            .unwrap_or(value)
            .parse::<u64>()
            .ok()
            .filter(|number| *number > 0)
    };
    let target = match words.as_slice() {
        ["pr", value] => hide_core::written_change_request(value).map(|written| QueryTarget::Pr {
            number: written.number,
            host: written.host,
            repository: written.repository,
        }),
        ["issue", value] => number(value).map(|number| QueryTarget::Issue { number }),
        ["branch", name] => Some(QueryTarget::Branch {
            name: (*name).to_owned(),
        }),
        ["session", id] => Some(QueryTarget::Session {
            id: (*id).to_owned(),
        }),
        _ => None,
    }
    .filter(QueryTarget::valid)
    .ok_or(LINKS_USAGE)?;
    Ok(CommandKind::Links(LinksQuery {
        target,
        all_projects,
    }))
}

fn parse_memory<'a>(mut iter: impl Iterator<Item = &'a String>) -> Result<CommandKind, String> {
    use hide_core::memory_command::MemoryCommand;
    let verb = iter.next().map(String::as_str);
    let mut words = iter.map(String::as_str).collect::<Vec<_>>();
    // `--json` is a trailing switch only where a word past the card's own is
    // a usage error: on `search`, `add` and the reason verbs every word to
    // the end of the line is the text, so a typed `--json` stays text there
    // (mission-118's ruling on `changes.md` A5).
    // A trailing `--json` counts only past the verb's whole arguments, so
    // `memory placed 3 --json` still names the path `--json`.
    let arguments = match verb {
        Some("show" | "forget" | "undo" | "release" | "recheck") => Some(1),
        Some("placed") => Some(2),
        Some("building") => Some(3),
        _ => None,
    };
    let json =
        arguments.is_some_and(|count| words.len() == count + 1) && words.last() == Some(&"--json");
    if json {
        words.pop();
    }
    let rest = words.join(" ");
    let command = match (verb, words.as_slice()) {
        (Some("show"), [card]) => {
            hide_core::memory_command::CardId::parse(card).map(|card| MemoryCommand::Show {
                number: card.number,
                bot: card.bot,
            })
        }
        (Some("forget"), [card]) => hide_core::memory_command::parse_card(card)
            .map(|number| MemoryCommand::Forget { number }),
        (Some("undo"), [card]) => {
            hide_core::memory_command::parse_card(card).map(|number| MemoryCommand::Undo { number })
        }
        (Some("release"), [card]) => hide_core::memory_command::parse_card(card)
            .map(|number| MemoryCommand::Release { number }),
        (Some("recheck"), [card]) => hide_core::memory_command::parse_card(card)
            .map(|number| MemoryCommand::Recheck { number }),
        (Some("placed"), [card, path]) => {
            hide_core::memory_command::parse_card(card).map(|number| MemoryCommand::Placed {
                number,
                path: (*path).to_owned(),
            })
        }
        (Some("building"), [card, branch, path]) => hide_core::memory_command::parse_card(card)
            .map(|number| MemoryCommand::Building {
                number,
                branch: (*branch).to_owned(),
                path: (*path).to_owned(),
            }),
        (Some(verb @ ("outdated" | "skipped" | "unbuilt" | "stale")), [card, reason @ ..])
            if !reason.is_empty() =>
        {
            hide_core::memory_command::parse_card(card).map(|number| {
                let reason = reason.join(" ");
                match verb {
                    "skipped" => MemoryCommand::Skipped { number, reason },
                    "unbuilt" => MemoryCommand::Unbuilt { number, reason },
                    "stale" => MemoryCommand::Stale { number, reason },
                    _ => MemoryCommand::Outdated { number, reason },
                }
            })
        }
        (Some("search"), [_, ..]) if !rest.trim().is_empty() => {
            Some(MemoryCommand::Search { words: rest })
        }
        (Some("add"), [_, ..]) if !rest.trim().is_empty() => {
            Some(MemoryCommand::Add { text: rest })
        }
        _ => None,
    };
    command
        .map(|command| CommandKind::Memory { command, json })
        .ok_or_else(|| MEMORY_USAGE.to_owned())
}

fn parse_open<'a>(
    mut iter: impl Iterator<Item = &'a String>,
    file: bool,
) -> Result<CommandKind, String> {
    let usage = if file { FILE_USAGE } else { DIFF_USAGE };
    if iter.next().map(String::as_str) != Some("open") {
        return Err(usage.to_owned());
    }
    let path = iter
        .next()
        .filter(|path| !path.is_empty() && !path.starts_with('-'))
        .ok_or(usage)?;
    let (mut request_id, mut repo, mut source) = (None, None, false);
    while let Some(option) = iter.next() {
        match option.as_str() {
            "--source" if file && !source => source = true,
            "--request-id" if request_id.is_none() => {
                request_id = Some(
                    iter.next()
                        .filter(|id| !id.is_empty() && !id.starts_with('-'))
                        .ok_or(usage)?
                        .clone(),
                );
            }
            "--repo" if repo.is_none() => repo = Some(folder_value(iter.next()).ok_or(usage)?),
            _ => return Err(usage.to_owned()),
        }
    }
    let action = if file {
        Action::OpenFile {
            path: path.clone(),
            source,
        }
    } else {
        Action::OpenDiff { path: path.clone() }
    };
    Ok(CommandKind::WorkspaceAction {
        action,
        request_id,
        repo,
    })
}

fn parse_view<'a>(mut iter: impl Iterator<Item = &'a String>) -> Result<CommandKind, String> {
    let usage = VIEW_USAGE;
    let verb = iter.next().map(String::as_str).ok_or(usage)?;
    if verb == "list" {
        return match (iter.next().map(String::as_str), iter.next(), iter.next()) {
            (None, _, _) => Ok(CommandKind::ViewList { session: None }),
            (Some("--session"), Some(session), None)
                if !session.is_empty() && !session.starts_with('-') =>
            {
                Ok(CommandKind::ViewList {
                    session: Some(session.clone()),
                })
            }
            _ => Err(usage.to_owned()),
        };
    }
    if verb == "show" {
        return match (iter.next(), iter.next()) {
            (Some(view_id), None) if !view_id.is_empty() && !view_id.starts_with('-') => {
                Ok(CommandKind::ViewStatus {
                    view_id: view_id.clone(),
                })
            }
            _ => Err(usage.to_owned()),
        };
    }
    let view_id = iter
        .next()
        .filter(|id| !id.starts_with('-'))
        .ok_or(usage)?
        .clone();
    let mut area_id = None;
    let mut edge = None;
    let mut index = None;
    let mut request_id = None;
    while let Some(option) = iter.next() {
        let value = iter.next().ok_or(usage)?;
        if value.is_empty() || value.starts_with('-') {
            return Err(usage.to_owned());
        }
        match option.as_str() {
            "--area" if area_id.is_none() => area_id = Some(value.clone()),
            "--edge" if edge.is_none() => {
                edge = Some(match value.as_str() {
                    "left" => Edge::Left,
                    "right" => Edge::Right,
                    "up" => Edge::Up,
                    "down" => Edge::Down,
                    _ => return Err(usage.to_owned()),
                })
            }
            "--index" if index.is_none() => {
                index = Some(value.parse::<usize>().map_err(|_| usage)?)
            }
            "--request-id" if request_id.is_none() => request_id = Some(value.clone()),
            _ => return Err(usage.to_owned()),
        }
    }
    let action = match verb {
        "select" if area_id.is_none() && edge.is_none() && index.is_none() => Action::Select {
            view_id,
            expected_browser_area: None,
        },
        "close" if area_id.is_none() && edge.is_none() && index.is_none() => Action::Close {
            view_id,
            expected_browser_area: None,
        },
        "split" if index.is_none() => Action::Split {
            view_id,
            area_id: area_id.ok_or(usage)?,
            edge: edge.ok_or(usage)?,
        },
        "move" if edge.is_none() => Action::Move {
            view_id,
            area_id: area_id.ok_or(usage)?,
            index: index.ok_or(usage)?,
        },
        _ => return Err(usage.to_owned()),
    };
    Ok(CommandKind::WorkspaceAction {
        action,
        request_id,
        repo: None,
    })
}

/// A folder option's value: non-empty and not another option.
fn folder_value(value: Option<&String>) -> Option<String> {
    value
        .filter(|folder| !folder.is_empty() && !folder.starts_with('-'))
        .cloned()
}

fn parse_browser<'a>(mut iter: impl Iterator<Item = &'a String>) -> Result<CommandKind, String> {
    let refused = || usage(&browser_usage());
    let verb = iter.next().map(String::as_str);
    if let Some(verb) = verb.filter(|verb| crate::browser_page::VERBS.contains(verb)) {
        return crate::browser_page::parse(verb, iter).map(CommandKind::BrowserPage);
    }
    if verb == Some("connect") {
        let display_id = match (iter.next().map(String::as_str), iter.next(), iter.next()) {
            (None, None, None) => None,
            (Some("--display"), Some(id), None) if !id.is_empty() && !id.starts_with('-') => {
                Some(id.clone())
            }
            _ => return Err(refused()),
        };
        return Ok(CommandKind::BrowserConnect { display_id });
    }
    if verb != Some("open") {
        return Err(refused());
    }
    let (mut target, mut wait, mut request_id, mut repo) = (None, false, None, None);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--wait" if !wait => wait = true,
            "--repo" if repo.is_none() => {
                repo = Some(folder_value(iter.next()).ok_or_else(refused)?);
            }
            "--request-id" if request_id.is_none() => {
                request_id = Some(
                    iter.next()
                        .filter(|id| !id.is_empty() && !id.starts_with('-'))
                        .ok_or_else(refused)?
                        .clone(),
                )
            }
            _ if target.is_none() && !arg.starts_with('-') => target = Some(arg.clone()),
            _ => return Err(refused()),
        }
    }
    let target = target.ok_or_else(refused)?;
    Ok(CommandKind::BrowserOpen {
        target,
        wait,
        request_id,
        repo,
    })
}

pub fn run(kind: CommandKind) -> Result<(), String> {
    // Neither reads the environment nor needs a daemon.
    if let CommandKind::Version { json } = kind {
        let digest = crate::cli_contract::digest();
        if json {
            println!(
                "{}",
                serde_json::json!({"version": VERSION, "commit": COMMIT, "contract": digest})
            );
        } else {
            match COMMIT {
                Some(commit) => println!("hide {VERSION} {commit}"),
                None => println!("hide {VERSION}"),
            }
        }
        return Ok(());
    }
    if kind == CommandKind::Contract {
        println!("{}", crate::cli_contract::document());
        return Ok(());
    }

    if let CommandKind::Usage(text) = &kind {
        println!("{text}");
        return Ok(());
    }
    if kind == CommandKind::AgentSpawnHelp {
        println!("{}", crate::agent_cli::SPAWN_HELP);
        return Ok(());
    }
    if kind == CommandKind::Help {
        print!("{}", help_text());
        return Ok(());
    }
    // The guides need no daemon and no environment.
    if let CommandKind::Mission(crate::mission_cli::MissionCli::Help(page)) = &kind {
        print!("{page}");
        return Ok(());
    }
    if kind == CommandKind::Plan(crate::plan_cli::PlanCli::Help) {
        print!("{}", crate::plan_cli::HELP);
        return Ok(());
    }
    if kind == CommandKind::Wait(crate::wait_cli::WaitCli::Help) {
        print!("{}", crate::wait_cli::HELP);
        return Ok(());
    }
    if kind == CommandKind::Automation(crate::automation_cli::AutomationCli::Help) {
        print!("{}", crate::automation_cli::HELP);
        return Ok(());
    }
    if kind == CommandKind::BrowserHelp {
        print!("{}", crate::browser_page::HELP);
        return Ok(());
    }
    if let CommandKind::Guide(section) = &kind {
        match section {
            Some(section) => print!("{section}"),
            None => print!("{}", crate::guide::text()),
        }
        return Ok(());
    }
    if kind == CommandKind::IssueHelp {
        print!("{}", crate::issue_cli::HELP);
        return Ok(());
    }
    let env = match needed_keys(&kind).map_or_else(env::load, env::load_for) {
        Ok(env) => env,
        Err(errors)
            if matches!(
                &kind,
                CommandKind::WorkspaceBootstrap
                    | CommandKind::Delivery(_)
                    | CommandKind::DeliveryTextFile { .. }
                    | CommandKind::Mission(_)
                    | CommandKind::Plan(_)
                    | CommandKind::Todo(_)
                    | CommandKind::Automation(_)
                    | CommandKind::AgentCatalog { .. }
                    | CommandKind::AgentProfile(_)
                    | CommandKind::Store(_)
                    | CommandKind::Ps(_)
                    | CommandKind::AgentSleep { .. }
                    | CommandKind::AgentSwitch(_)
                    | CommandKind::AgentArchive { .. }
                    | CommandKind::FoldAsk { .. }
                    | CommandKind::Device(_)
                    | CommandKind::Phone(_)
                    | CommandKind::Access(_)
                    | CommandKind::Pane(_)
                    | CommandKind::WorkspaceRemove(_)
                    | CommandKind::WorkspaceInfo
                    | CommandKind::ViewList { .. }
                    | CommandKind::ViewStatus { .. }
                    | CommandKind::BrowserOpen { .. }
                    | CommandKind::BrowserConnect { .. }
                    | CommandKind::BrowserPage(_)
                    | CommandKind::WorkspaceAction { .. }
                    | CommandKind::Links(_)
                    | CommandKind::Session(_)
                    | CommandKind::Thread(_)
                    | CommandKind::App(_)
                    | CommandKind::Memory { .. }
            ) =>
        {
            return workspace_refusal("environment_invalid", env::next_action(&errors));
        }
        Err(errors) => {
            return Err(errors
                .iter()
                .map(|error| format!("{}: {}", error.key, error.kind))
                .collect::<Vec<_>>()
                .join("\n"));
        }
    };
    match kind {
        CommandKind::Mission(command) => crate::mission_cli::run(&env, command),
        CommandKind::Plan(command) => crate::plan_cli::run(&env, command),
        CommandKind::Todo(parsed) => crate::todo_cli::run(&env, *parsed),
        CommandKind::Wait(command) => crate::wait_cli::run(&env, command),
        CommandKind::Automation(cli) => crate::automation_cli::run(&env, cli),
        CommandKind::AgentCatalog { machine } => crate::mission_cli::run_catalog(&env, machine),
        CommandKind::AgentProfile(command) => crate::profile_cli::run(&env, command),
        CommandKind::Store(command) => crate::store_cli::run(&env, command),
        CommandKind::Ps(options) => crate::ps_cli::run(&env, &options),
        CommandKind::AgentSleep { id, actor } => crate::agent_cli::run_sleep(&env, id, actor),
        CommandKind::AgentSwitch(cli) => crate::agent_cli::run_switch(&env, cli),
        CommandKind::AgentArchive { id, actor } => crate::agent_cli::run_archive(&env, id, actor),
        CommandKind::FoldAsk { id, reason } => crate::session_cli::run_fold_ask(&env, &id, &reason),
        CommandKind::Device(cli) => crate::device_cli::run(&env, &cli),
        CommandKind::Phone(cli) => crate::phone_cli::run(&env, &cli),
        CommandKind::Access(cli) => crate::access_cli::run(&env, &cli),
        CommandKind::Pane(cli) => crate::pane_cli::run(&env, cli),
        CommandKind::WorkspaceRemove(cli) => crate::worktree_cli::run(&env, cli),
        CommandKind::Delivery(command) => {
            if matches!(&command, hide_core::delivery::Command::Agents { .. }) {
                crate::agent_cli::run(&env, command)
            } else {
                crate::delivery_cli::run(&env, command)
            }
        }
        CommandKind::DeliveryTextFile { command, path } => {
            if matches!(&command, hide_core::delivery::Command::Agents { .. }) {
                let brief = crate::agent_cli::read_brief_file(&path)?;
                crate::agent_cli::run(&env, crate::agent_cli::with_brief(command, brief))
            } else {
                let letter = crate::delivery_cli::with_body_from(command, &path)?;
                crate::delivery_cli::run(&env, letter)
            }
        }
        CommandKind::Help
        | CommandKind::AgentSpawnHelp
        | CommandKind::Usage(_)
        | CommandKind::BrowserHelp
        | CommandKind::Guide(_)
        | CommandKind::IssueHelp
        | CommandKind::Version { .. }
        | CommandKind::Contract => unreachable!("handled above"),
        CommandKind::Open => open(&env),
        CommandKind::OpenPath { path } => open_path(&env, &path),
        CommandKind::Connect => connect_json(&env),
        CommandKind::Status { json: true } => status_json(&env.state_dir),
        CommandKind::Status { json: false } => status(&env.state_dir, env.idle_secs),
        CommandKind::Stop { bots } => stop(&env.home, &env.state_dir, bots),
        CommandKind::AlwaysOn(command) => {
            crate::always_on::cli::run(&command, &env.home, &env.state_dir)
        }
        CommandKind::Restart { daemon, started } => restart(&env, daemon, started),
        CommandKind::ImportHerdr { yes } => import_herdr(&env, yes),
        CommandKind::RuntimePrepare => runtime_prepare(&env.home),
        CommandKind::Serve { keep_alive } => serve(&env, keep_alive),
        CommandKind::Dev => dev(env),
        CommandKind::BrowserOpen {
            target,
            wait,
            request_id,
            repo,
        } => {
            let target = match repo {
                Some(repo) => {
                    let cwd = std::env::current_dir().map_err(|_| "cwd_unavailable".to_owned())?;
                    let Ok(url) = crate::browser_cli::address(&target, &cwd) else {
                        return workspace_refusal(
                            "invalid_address",
                            "Use an http or https address, or a readable HTML file",
                        );
                    };
                    enter_repo(&env, &repo)?;
                    url
                }
                None => target,
            };
            browser_open(&env, &target, wait, request_id.as_deref())
        }
        CommandKind::BrowserConnect { display_id } => {
            let answer = browser_connect_value(&env, display_id.as_deref(), true)?;
            crate::cli_answer::print(&answer);
            Ok(())
        }
        CommandKind::BrowserPage(command) => crate::browser_page::run(&env, command),
        CommandKind::WorkspaceBootstrap => {
            let reference = crate::workspace_cli::bootstrap(&env, false)?;
            crate::cli_answer::print(&serde_json::json!({"ok":true,"reference":reference}));
            Ok(())
        }
        CommandKind::WorkspaceInfo => workspace_query(&env, "info"),
        CommandKind::ViewList { session } => view_list(&env, session.as_deref()),
        CommandKind::ViewStatus { view_id } => view_status(&env, &view_id),
        CommandKind::WorkspaceAction {
            action,
            request_id,
            repo,
        } => {
            let action = match repo {
                Some(repo) => {
                    let action = absolute_action(action)?;
                    enter_repo(&env, &repo)?;
                    action
                }
                None => action,
            };
            workspace_action(&env, action, request_id.as_deref())
        }
        CommandKind::Links(query) => links(&env, &query),
        CommandKind::Session(cli) => crate::session_cli::run(&env, &cli),
        CommandKind::Thread(cli) => crate::thread_cli::run(&env, &cli),
        CommandKind::App(cli) => crate::app_cli::run(&env, &cli),
        CommandKind::Memory { command, json } => memory(&env, &command, json),
    }
}

/// Prints a `hide memory` answer as text an agent reads, or with `json` as
/// the one JSON line; a refusal prints its one JSON line and exits non-zero
/// (B8, B16).
fn memory(
    env: &Env,
    command: &hide_core::memory_command::MemoryCommand,
    json: bool,
) -> Result<(), String> {
    use hide_core::memory_command::{MemoryCommand, next_action};
    if !command.valid() {
        let reason = match command {
            MemoryCommand::Add { .. } => "memory_text_too_long",
            MemoryCommand::Placed { .. } => "memory_path_not_found",
            MemoryCommand::Building { branch, .. }
                if !hide_core::memory_command::branch_name(branch) =>
            {
                "memory_branch_not_found"
            }
            MemoryCommand::Building { .. } => "memory_building_path_not_found",
            MemoryCommand::Outdated { .. }
            | MemoryCommand::Skipped { .. }
            | MemoryCommand::Unbuilt { .. } => "memory_reason_invalid",
            MemoryCommand::Stale { .. } => "memory_stale_reason_invalid",
            _ => "invalid_request",
        };
        return workspace_refusal(reason, next_action(reason));
    }
    let mut credential = match crate::workspace_cli::Credential::acquire(env) {
        Ok(credential) => credential,
        Err(reason) => return query_refusal(&reason, bootstrap_next_action(&reason), true),
    };
    let answer = match crate::workspace_cli::request_memory(&mut credential, command) {
        Ok(answer) => answer,
        Err(reason) => return query_refusal(&reason, request_next_action(&reason), true),
    };
    if answer["ok"] != true {
        crate::cli_answer::print(&answer);
        return Err(answer["reason"]
            .as_str()
            .unwrap_or("memory_request_failed")
            .to_owned());
    }
    if json {
        crate::cli_answer::print(&serde_json::json!({"ok": true, "value": answer["result"]}));
    } else {
        print!(
            "{}",
            memory_text(command, &answer["result"], &jiff::tz::TimeZone::system())
        );
    }
    Ok(())
}

/// What a memory command answered, as text; a card's times in `zone`, the
/// caller's, as `hide thread search` writes its matches' times.
fn memory_text(
    command: &hide_core::memory_command::MemoryCommand,
    result: &serde_json::Value,
    zone: &jiff::tz::TimeZone,
) -> String {
    use hide_core::memory_command::MemoryCommand;
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();
    match command {
        MemoryCommand::Show { .. } => {
            // When the card was learned, and last changed when that differs.
            let at = |field: &str| {
                result[field]
                    .as_u64()
                    .map(|ms| hide_core::automations::local_minute(ms, zone))
            };
            let dated = match (at("learned_at_unix_ms"), at("updated_at_unix_ms")) {
                (Some(learned), Some(updated)) if updated != learned => {
                    format!(" · learned {learned}, updated {updated}")
                }
                (Some(learned), _) => format!(" · learned {learned}"),
                (None, _) => String::new(),
            };
            let mut lines = vec![
                format!(
                    "{} · {} · {} · {} sources, {} from the operator{dated}",
                    text(&result["card"]),
                    text(&result["kind"]),
                    text(&result["state"]).replace('_', " "),
                    result["sources"],
                    result["operator_sources"],
                ),
                text(&result["title"]),
                String::new(),
                text(&result["body"]),
            ];
            let cited = result["cited_paths"]
                .as_array()
                .map(|paths| paths.iter().map(text).collect::<Vec<_>>())
                .unwrap_or_default();
            if !cited.is_empty() {
                lines.push(format!("Files: {}", cited.join(", ")));
            }
            let evidence = result["evidence"]
                .as_array()
                .map(|rows| {
                    rows.iter()
                        .map(|row| {
                            let value = text(&row["value"]);
                            let mark = match (row["present"].as_bool(), row["fingerprint"].as_str())
                            {
                                (Some(false), _) => " (not found)".to_owned(),
                                (_, Some(fingerprint)) => format!(
                                    " ({})",
                                    fingerprint.chars().take(15).collect::<String>()
                                ),
                                _ => String::new(),
                            };
                            format!("{} {value}{mark}", text(&row["kind"]))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if !evidence.is_empty() {
                lines.push(format!("Based on: {}", evidence.join(", ")));
            }
            // The conversations behind the card, each with the command that
            // opens it at those words.
            let sessions = result["said_in"]["sessions"].as_u64().unwrap_or_default();
            if let Some(rows) = result["said_in"]["newest"].as_array()
                && sessions > 0
            {
                lines.push(match rows.len() as u64 {
                    0 => {
                        format!("Said in {sessions} sessions, none of which can be read here now.")
                    }
                    shown if shown < sessions => {
                        format!("Said in ({shown} of its {sessions} sessions):")
                    }
                    _ => "Said in:".to_owned(),
                });
                for row in rows {
                    let at = row["at_unix_ms"].as_u64().unwrap_or_default();
                    let open = if row["opens"] == true {
                        format!(
                            " · hide session read {} --at {at}",
                            text(&row["session_id"])
                        )
                    } else {
                        String::new()
                    };
                    lines.push(format!(
                        "  {} by {}{open}",
                        hide_core::automations::local_minute(at, zone),
                        if row["operator"] == true {
                            "the operator"
                        } else {
                            "an agent"
                        },
                    ));
                    if let Some(words) = row["words"].as_str() {
                        lines.push(format!("    \"{words}\""));
                    }
                }
            }
            let hold = &result["hold"];
            if hold.is_object() {
                lines.push(format!(
                    "Held: an agent reported it stale at {}, so Hide does not hand it to agents until that conversation is analyzed or {}. Release: hide memory release {}",
                    text(&hold["reported_at"]),
                    text(&hold["expires_at"]),
                    text(&result["card"]),
                ));
                lines.push(format!(
                    "Reported because (the reporting agent's words, not checked): \"{}\"",
                    text(&hold["reason"])
                ));
            }
            if result["verifying"] == true {
                lines.push(
                    "Not verified: a file or name this card is based on changed, so check it against the repository before relying on it."
                        .to_owned(),
                );
            }
            let comparison = &result["document_comparison"];
            if comparison.is_object() {
                let document = text(&comparison["document"]);
                lines.push(match comparison["authority"].as_str() {
                    Some("card_newer") => {
                        format!("Document comparison: the operator's words are newer than {document}.")
                    }
                    Some("outdated") => format!(
                        "Document comparison: {document} is newer than the operator's words, so this card is outdated."
                    ),
                    _ => format!(
                        "Document comparison: {document} disagrees with the operator's words, and which is newer is not known."
                    ),
                });
                lines.push(format!(
                    "Document says: {}",
                    text(&comparison["document_text"])
                ));
                let session = comparison["source_session"]
                    .as_str()
                    .map(|session| format!(" (session {session})"))
                    .unwrap_or_default();
                lines.push(format!(
                    "Operator said{session}: {}",
                    text(&comparison["operator_text"])
                ));
            }
            lines.join("\n") + "\n"
        }
        MemoryCommand::Forget { .. } => {
            let card = text(&result["card"]);
            format!("Forgot {card}. Undo: hide memory undo {card}\n")
        }
        MemoryCommand::Undo { .. } => {
            let card = text(&result["card"]);
            match result["outcome"].as_str() {
                Some("removed") => format!("Removed {card}.\n"),
                _ => format!("Restored {card}.\n"),
            }
        }
        MemoryCommand::Stale { .. } => {
            let card = text(&result["card"]);
            format!(
                "Held {card}: Hide stops giving it until this conversation is analyzed, at the latest {}. Release: hide memory release {card}\n",
                text(&result["expires_at"]),
            )
        }
        MemoryCommand::Release { .. } => {
            let card = text(&result["card"]);
            match (result["report"].as_str(), result["caller"].as_str()) {
                (Some("given_back"), _) => format!(
                    "Released {card}; Hide hands it to agents again, and it may be reported stale once more.\n"
                ),
                (Some("spent"), Some("checkout")) => format!(
                    "Released {card}; Hide hands it to agents again. Hide cannot tell a terminal outside its panes from an agent, so this text is not reported stale again; a release run in a Hide shell pane with no agent gives the report back.\n"
                ),
                (Some("spent"), _) => format!(
                    "Released {card}; Hide hands it to agents again. An agent released it, so this text is not reported stale again.\n"
                ),
                _ => format!("Released {card}; Hide hands it to agents again.\n"),
            }
        }
        MemoryCommand::Recheck { .. } => format!(
            "{} waits to be checked again; Hide stops giving it until the check keeps, corrects or forgets it.\n",
            text(&result["card"])
        ),
        MemoryCommand::Placed { .. } => format!(
            "{} points at {} once its pull request merges.\n",
            text(&result["card"]),
            text(&result["path"])
        ),
        MemoryCommand::Building { .. } => format!(
            "{} goes into {} with the pull request of {}; this attempt ends without one.\n",
            text(&result["card"]),
            text(&result["path"]),
            text(&result["branch"])
        ),
        MemoryCommand::Unbuilt { .. } => format!(
            "{} goes back to Memory's questions as not built yet, with its reason; this attempt ends without a pull request.\n",
            text(&result["card"])
        ),
        MemoryCommand::Outdated { .. } => format!(
            "{} is marked outdated; Hide checks it again and this attempt ends without a pull request.\n",
            text(&result["card"])
        ),
        MemoryCommand::Skipped { .. } => format!(
            "{} goes back to Memory's questions with its reason. Other cards stay in the shared pull request; retry continues the same branch.\n",
            text(&result["card"])
        ),
        MemoryCommand::Search { .. } => {
            let cards = result["cards"].as_array().cloned().unwrap_or_default();
            if cards.is_empty() {
                return "No card matches.\n".to_owned();
            }
            cards
                .iter()
                .map(|card| format!("{}  {}\n", text(&card["card"]), text(&card["title"])))
                .collect()
        }
        MemoryCommand::Add { .. } => {
            let outcomes = result["outcomes"].as_array().cloned().unwrap_or_default();
            if outcomes.is_empty() {
                return "Nothing kept: the text holds nothing a card would.\n".to_owned();
            }
            outcomes
                .iter()
                .map(|outcome| {
                    let card = text(&outcome["card"]);
                    match outcome["outcome"].as_str() {
                        Some("added") => format!("Added {card}.\n"),
                        Some("already_added") => format!("Already added as {card}.\n"),
                        Some("same_as") => format!("{card} already says this; added it as a source.\n"),
                        Some("replaced") => format!("Replaced {card}.\n"),
                        Some("outranked") => format!(
                            "Not used: {card} is based on the operator's own words and stays in use; this text is kept in its history.\n"
                        ),
                        Some("secret") => "Not kept: it looked like a secret.\n".to_owned(),
                        Some("full") => "Not kept: this Project's Memory is full.\n".to_owned(),
                        _ => "Nothing kept: the text holds nothing a card would.\n".to_owned(),
                    }
                })
                .collect()
        }
    }
}

/// Prints the record's answer as one line; a refusal prints its reason and
/// next action and exits non-zero (B42, B43).
fn links(env: &Env, query: &hide_core::links::query::LinksQuery) -> Result<(), String> {
    let mut credential = match crate::workspace_cli::Credential::acquire(env) {
        Ok(credential) => credential,
        Err(reason) => return query_refusal(&reason, bootstrap_next_action(&reason), true),
    };
    let answer = match crate::workspace_cli::request_links(&mut credential, query) {
        Ok(answer) => answer,
        Err(reason) => {
            return query_refusal(&reason, request_next_action(&reason), true);
        }
    };
    crate::cli_answer::print(&answer);
    if answer["ok"] == true {
        Ok(())
    } else {
        Err(answer["reason"]
            .as_str()
            .unwrap_or("links_request_failed")
            .to_owned())
    }
}

/// `--repo <folder>` (D-57): moves the command into `folder` before it
/// asks Hide, so a caller outside Hide's panes, an external tool among them,
/// is bound to the project checkout that holds it, exactly as if it had run
/// there: the command's working folder stays the one thing that names its
/// checkout, and the option gives no caller a checkout it could not reach
/// with `cd`. A pane's command opens in its own checkout whatever folder it
/// runs in, so it is refused the option rather than have it ignored.
fn enter_repo(env: &Env, repo: &str) -> Result<(), String> {
    if env.from_pane() {
        return workspace_refusal(
            "repo_from_pane",
            "An agent in a Hide pane opens in its own checkout; run the command without --repo",
        );
    }
    std::env::set_current_dir(repo).or_else(|_| {
        workspace_refusal(
            "repo_not_found",
            "Name the folder of a project Hide shows with --repo, and retry",
        )
    })
}

/// `action` with its path read against the folder the command ran in, before
/// `--repo` moves the command elsewhere.
fn absolute_action(action: Action) -> Result<Action, String> {
    let absolute = |path: String| {
        absolute_caller_path(&path)
            .or_else(|reason| workspace_refusal(&reason, "Check the current directory and retry"))
    };
    Ok(match action {
        Action::OpenFile { path, source } => Action::OpenFile {
            path: absolute(path)?,
            source,
        },
        Action::OpenDiff { path } => Action::OpenDiff {
            path: absolute(path)?,
        },
        other => other,
    })
}

fn workspace_action(env: &Env, action: Action, request_id: Option<&str>) -> Result<(), String> {
    let answer = workspace_action_value(env, action, request_id)?;
    crate::cli_answer::print(&answer);
    Ok(())
}

/// `hide mission decide --show <path>`: opens the path as the caller's View,
/// as `hide file open` opens it (an HTML file as its page), and answers its
/// id. A refusal is printed as the open's own line.
pub(crate) fn open_view_for_decision(env: &Env, path: &str) -> Result<String, String> {
    let action = Action::OpenFile {
        path: path.to_owned(),
        source: false,
    };
    let answer = workspace_action_value(env, action, None)?;
    answer["result"]["view_id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "invalid_response".to_owned())
}

fn workspace_action_value(
    env: &Env,
    action: Action,
    request_id: Option<&str>,
) -> Result<serde_json::Value, String> {
    let action = match action {
        Action::OpenFile { path, source } => Action::OpenFile {
            path: match absolute_caller_path(&path) {
                Ok(path) => path,
                Err(reason) => {
                    return workspace_refusal(&reason, "Check the current directory and retry");
                }
            },
            source,
        },
        Action::OpenDiff { path } => Action::OpenDiff {
            path: match absolute_caller_path(&path) {
                Ok(path) => path,
                Err(reason) => {
                    return workspace_refusal(&reason, "Check the current directory and retry");
                }
            },
        },
        other => other,
    };
    let request_id = match request_id {
        Some(id) if crate::workspace_cli::valid_request_id(id) => id.to_owned(),
        Some(_) => {
            return workspace_refusal(
                "invalid_request_id",
                "Use the request ID printed by an earlier hide command",
            );
        }
        None => match crate::workspace_cli::fresh_request_id() {
            Ok(id) => id,
            Err(reason) => return workspace_refusal(&reason, "Check the local runtime and retry"),
        },
    };
    let mut credential = match crate::workspace_cli::Credential::acquire(env) {
        Ok(credential) => credential,
        Err(reason) => return workspace_action_before_send_refusal(&request_id, &reason),
    };
    let answer = match crate::workspace_cli::request_action(&mut credential, action, &request_id) {
        Ok(answer) => answer,
        Err(reason) if bootstrap_refused(&reason) => {
            return workspace_action_before_send_refusal(&request_id, &reason);
        }
        Err(reason) => return workspace_action_refusal(&request_id, &reason),
    };
    if answer["ok"] == true {
        Ok(answer)
    } else {
        crate::cli_answer::print(&answer);
        Err(answer["reason"]
            .as_str()
            .unwrap_or("workspace_action_failed")
            .to_owned())
    }
}

/// What the caller can do about a refused credential bootstrap. The daemon
/// answers the bootstrap with a reason only, so the CLI names the next step.
pub(crate) fn bootstrap_next_action(reason: &str) -> &'static str {
    if let Some(next_action) = hide_agent_hooks::hook_request::install::next_action(reason) {
        return next_action;
    }
    // An external tool's credential is refused before any command runs.
    if let Some(next_action) = crate::access::next_action(reason) {
        return next_action;
    }
    // A pane of another Hide's work here, while that Hide is away.
    if let Some(next_action) = crate::guest_node::away::next_action(reason) {
        return next_action;
    }
    match reason {
        "checkout_not_registered" => crate::pane_auth::CHECKOUT_NEXT_ACTION,
        crate::workspace_cli::DESK_ENDED => {
            crate::pane_auth::desk_ended_next_action(crate::workspace_cli::sandbox_refused())
        }
        "caller_unavailable" => "Retry from a live shell inside a registered project checkout",
        _ => "Open Hide, reconnect this pane, and retry the same command",
    }
}

/// A bootstrap refusal reaches a request when the reference `HIDE_CAP_REF`
/// named was gone and the bare bootstrap that replaces it was refused;
/// nothing was sent, and the bootstrap's next step still applies.
pub(crate) fn bootstrap_refused(reason: &str) -> bool {
    crate::access::next_action(reason).is_some()
        || crate::guest_node::away::next_action(reason).is_some()
        || matches!(
            reason,
            "checkout_not_registered"
                | crate::workspace_cli::DESK_ENDED
                | "caller_unavailable"
                | hide_agent_hooks::hook_request::install::INSTALL_UNCONFIRMED
                | hide_agent_hooks::hook_request::install::OTHER_INSTALL
        )
}

/// Why a folder a command was given cannot be spelled as the core spells it.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum WireFolder {
    /// It cannot be made absolute from the working directory.
    Unresolved,
    /// Its path has no wire spelling.
    Unspelled,
}

/// A folder a command was given on this machine, absolute and spelled as
/// the core spells paths: its real path when it exists, so a link, `.` or
/// `/tmp` names the folder Hide registered, and the absolute path when it
/// is gone.
pub(crate) fn wire_folder(raw: &str) -> Result<String, WireFolder> {
    let absolute = std::path::absolute(raw).map_err(|_| WireFolder::Unresolved)?;
    let path = hide_platform::fs::identity::canonical(&absolute).unwrap_or(absolute);
    hide_platform::path::to_wire(&path).map_err(|_| WireFolder::Unspelled)
}

/// One refused command's line, `{"ok":false,"error":{"code","message"}}`,
/// with what work that stopped partway left as a field of `error`: a
/// spawn's `spawn`, the id and pane `hide agent show` finds it by, and a
/// pane send's `sent`, what of it landed.
pub(crate) fn refusal_line(
    code: &str,
    message: &str,
    answer: &serde_json::Value,
) -> serde_json::Value {
    let mut error = serde_json::json!({"code": code, "message": message});
    for field in ["spawn", "sent"] {
        if answer[field].is_object() {
            error[field] = answer[field].clone();
        }
    }
    serde_json::json!({"ok": false, "error": error})
}

/// What a command that could not reach the core can do, one sentence for a
/// code whichever topic ran it.
pub(crate) fn request_next_action(reason: &str) -> &'static str {
    if bootstrap_refused(reason) {
        bootstrap_next_action(reason)
    } else {
        "Check that Hide is running (hide status), reconnect the pane, and run the same command again"
    }
}

fn workspace_action_before_send_refusal<T>(request_id: &str, reason: &str) -> Result<T, String> {
    crate::cli_answer::print(&serde_json::json!({
        "ok": false,
        "request_id": request_id,
        "reason": reason,
        "applied": "not_applied",
        "next_action": bootstrap_next_action(reason),
    }));
    Err(reason.to_owned())
}

pub(crate) fn absolute_caller_path(path: &str) -> Result<String, String> {
    let (_, resolved) = caller_paths(path)?;
    hide_platform::path::to_wire(&resolved).map_err(|_| "path_unavailable".to_owned())
}

/// Keep both spellings for an open. A link leading out of home is judged
/// where it was written, even when its destination is another valid path.
pub(crate) fn caller_paths(path: &str) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    use std::path::{Component, PathBuf};
    let cwd = std::env::current_dir().map_err(|_| "cwd_unavailable".to_owned())?;
    let input = PathBuf::from(path);
    let mut normalized = PathBuf::new();
    for component in cwd.join(input).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    // A pane's cwd may be reached through a platform alias such as macOS
    // /var -> /private/var, while the engine reports the checkout's real path.
    // Resolve the nearest existing ancestor so deleted diff paths still
    // retain their final components and the host can judge them in its root.
    let mut ancestor = normalized.as_path();
    let mut missing = Vec::new();
    while !ancestor.exists() {
        let name = ancestor
            .file_name()
            .ok_or_else(|| "path_unavailable".to_owned())?;
        missing.push(name.to_os_string());
        ancestor = ancestor
            .parent()
            .ok_or_else(|| "path_unavailable".to_owned())?;
    }
    let mut resolved = hide_platform::fs::identity::canonical(ancestor)
        .map_err(|_| "path_unavailable".to_owned())?;
    for component in missing.into_iter().rev() {
        resolved.push(component);
    }
    Ok((normalized, resolved))
}

fn workspace_action_refusal<T>(request_id: &str, reason: &str) -> Result<T, String> {
    let applied = if matches!(
        reason,
        "request_timeout" | "hide_unavailable" | "invalid_response"
    ) {
        "unknown"
    } else {
        "not_applied"
    };
    crate::cli_answer::print(&serde_json::json!({
        "ok": false,
        "request_id": request_id,
        "reason": reason,
        "applied": applied,
        "next_action": format!("Reconnect Hide, inspect hide view list, or retry the same command with --request-id {request_id}"),
    }));
    Err(reason.to_owned())
}

/// `hide view list`, with `--session` keeping the Views that session opened:
/// `here` is the caller's own, anything else a native session id or the pane
/// the session is in now. The core lists every View; the filter is the CLI's,
/// so a core of an earlier build still answers.
fn view_list(env: &Env, session: Option<&str>) -> Result<(), String> {
    let mut answer = workspace_query_value(env, "view_list", true)?;
    if let Some(session) = session
        && let Some(views) = answer["result"]["views"].as_array_mut()
    {
        views.retain(|view| view_opened_by(view, session));
    }
    crate::cli_answer::print(&answer);
    Ok(())
}

fn view_opened_by(view: &serde_json::Value, session: &str) -> bool {
    view["openers"].as_array().is_some_and(|openers| {
        openers.iter().any(|opener| match session {
            "here" => opener["here"] == true,
            id => opener["session"] == id || opener["pane_id"] == id,
        })
    })
}

fn workspace_query(env: &Env, query: &str) -> Result<(), String> {
    let answer = workspace_query_value(env, query, true)?;
    crate::cli_answer::print(&answer);
    Ok(())
}

fn workspace_query_value(
    env: &Env,
    query: &str,
    report: bool,
) -> Result<serde_json::Value, String> {
    workspace_query_options(env, query, None, report)
}

fn browser_connect_value(
    env: &Env,
    display_id: Option<&str>,
    report: bool,
) -> Result<serde_json::Value, String> {
    workspace_query_options(env, "browser_connect", display_id, report)
}

fn workspace_query_options(
    env: &Env,
    query: &str,
    display_id: Option<&str>,
    report: bool,
) -> Result<serde_json::Value, String> {
    workspace_query_answer(env, query, display_id).map_err(|refusal| {
        if report {
            crate::cli_answer::print(&refusal);
        }
        refusal["reason"]
            .as_str()
            .unwrap_or("workspace_request_failed")
            .to_owned()
    })
}

/// A query's answer, or its refusal with the reason and the next step it
/// gives: hided's own answer, or this CLI's when hided was not reached.
fn workspace_query_answer(
    env: &Env,
    query: &str,
    display_id: Option<&str>,
) -> Result<serde_json::Value, serde_json::Value> {
    let refusal = |reason: &str, next_action: &str| serde_json::json!({"ok":false,"reason":reason,"next_action":next_action});
    let mut credential = crate::workspace_cli::Credential::acquire(env)
        .map_err(|reason| refusal(&reason, bootstrap_next_action(&reason)))?;
    let requested = if query == "browser_connect" {
        crate::workspace_cli::browser_connect(&mut credential, display_id)
    } else {
        crate::workspace_cli::request(&mut credential, query)
    };
    let answer = requested.map_err(|reason| refusal(&reason, request_next_action(&reason)))?;
    if answer["ok"] == true {
        Ok(answer)
    } else {
        Err(answer)
    }
}

fn query_refusal<T>(reason: &str, next_action: &str, report: bool) -> Result<T, String> {
    if report {
        workspace_refusal(reason, next_action)
    } else {
        Err(reason.to_owned())
    }
}

fn workspace_refusal<T>(reason: &str, next_action: &str) -> Result<T, String> {
    crate::cli_answer::print(
        &serde_json::json!({"ok":false,"reason":reason,"next_action":next_action}),
    );
    Err(reason.to_owned())
}

fn view_status_value(env: &Env, view_id: &str, report: bool) -> Result<serde_json::Value, String> {
    let answer = workspace_query_value(env, "view_list", report)?;
    let view = answer["result"]["views"]
        .as_array()
        .and_then(|views| views.iter().find(|view| view["view_id"] == view_id));
    match view {
        Some(view) => {
            Ok(serde_json::json!({"ok":true,"context":answer["result"]["context"],"view":view}))
        }
        None => {
            query_refusal(
                "view_missing",
                "Run hide view list and choose a current View",
                report,
            )?;
            unreachable!()
        }
    }
}

fn view_status(env: &Env, view_id: &str) -> Result<(), String> {
    let status = view_status_value(env, view_id, true)?;
    crate::cli_answer::print(&status);
    crate::workspace_cli::note_view_read(env, view_id);
    Ok(())
}

/// What `hide browser open` says about driving the page it opened when
/// `browser connect` handed no capability URLs (`refusal`, hided's answer),
/// after waiting for the window to make the page (`page_made`): hided's own
/// reason and next step, which is the step for `hide browser connect`, except
/// in three cases. A window on another machine hands no URLs of its loopback
/// (`browser_control_elsewhere`), and Hide's page commands drive the page.
/// With no desktop window here (`browser_unsupported`, which hided answers
/// before it asks any window), or one that does not answer for a page it has
/// made (`browser_control_unavailable`), the caller connects once it is back,
/// rather than opening the page again, which would reload it.
fn open_control(display_id: &str, refusal: &serde_json::Value) -> serde_json::Value {
    let reason = refusal["reason"]
        .as_str()
        .unwrap_or("workspace_request_failed");
    let connect = format!("Run hide browser connect --display {display_id}");
    let next_action = match reason {
        "browser_control_elsewhere" => {
            format!("Run hide browser snapshot {display_id} and the other page commands")
        }
        "browser_unsupported" | "browser_control_unavailable" => {
            format!("{connect} after the desktop window reconnects")
        }
        _ => refusal["next_action"]
            .as_str()
            .map_or(connect, str::to_owned),
    };
    serde_json::json!({"state":"unavailable","reason":reason,"next_action":next_action})
}

/// Whether `answer` is a page Hide Bot's agent opened on its own desk, which
/// is the operator's to read: no agent drives it and no `--wait` reads its
/// load, so the answer says so where an open page's control goes, instead of
/// asking for it (`desk/opens.rs` in the core), and says that a `--wait`
/// given was not read.
fn desk_page_answer(answer: &mut serde_json::Value, wait: bool) -> bool {
    if answer["result"]["context"]["workspace_id"] != hide_core::workspace_control::DESK_CALLER {
        return false;
    }
    answer["result"]["browser_control"] = serde_json::json!({
        "state": "unavailable",
        "reason": "desk_page_operator_only",
        "next_action": if wait {
            "The page is on Hide Bot's desk for the operator to read; no agent drives it or waits for its load, so --wait was not read"
        } else {
            "The page is on Hide Bot's desk for the operator to read; no agent drives it"
        },
    });
    true
}

/// How long an open waits for the desktop window to make its page before it
/// reads the window as not answering. A window makes it in about a tenth of
/// a second.
const PAGE_MADE_WITHIN: Duration = Duration::from_secs(3);

/// Whether the window has made `load` of `display_id`'s page: the core reads
/// a page `pending` until the window reports it. False when it stays pending,
/// a newer load replaced it, or its state cannot be read.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn page_made(env: &Env, display_id: &str, load: u64) -> bool {
    let deadline = std::time::Instant::now() + PAGE_MADE_WITHIN;
    loop {
        let Ok(status) = view_status_value(env, display_id, false) else {
            return false;
        };
        let page = &status["view"]["page"];
        if page["load"].as_u64() != Some(load) {
            return false;
        }
        if page["state"] != "pending" {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn browser_open(
    env: &Env,
    target: &str,
    wait: bool,
    request_id: Option<&str>,
) -> Result<(), String> {
    let cwd = std::env::current_dir().map_err(|_| "cwd_unavailable".to_owned())?;
    let url = match crate::browser_cli::address(target, &cwd) {
        Ok(url) => url,
        Err(_) => {
            return workspace_refusal(
                "invalid_address",
                "Use an http or https address, or a readable HTML file",
            );
        }
    };
    let mut answer = workspace_action_value(
        env,
        Action::OpenBrowser {
            url,
            area_id: None,
            new_target: false,
        },
        request_id,
    )?;
    if desk_page_answer(&mut answer, wait) {
        crate::cli_answer::print(&answer);
        return Ok(());
    }
    let display_id = answer["result"]["view_id"]
        .as_str()
        .ok_or("invalid_response")?
        .to_owned();
    let load = answer["result"]["load"]
        .as_u64()
        .ok_or("invalid_response")?;
    let mut connected = workspace_query_answer(env, "browser_connect", Some(&display_id));
    // A desktop window answers unavailable until it has made the page, which
    // it says by reporting the page; the open asks once more after that.
    if connected
        .as_ref()
        .is_err_and(|refusal| refusal["reason"] == "browser_control_unavailable")
        && page_made(env, &display_id, load)
    {
        connected = workspace_query_answer(env, "browser_connect", Some(&display_id));
    }
    match connected {
        Ok(connection) => {
            for key in ["cdp_http_url", "browser_ws_url"] {
                answer["result"][key] = connection["result"][key].clone();
            }
        }
        // Opening already applied. Endpoint discovery cannot recast it as a
        // failed action and tempt a caller to create the page again.
        Err(refusal) => {
            answer["result"]["browser_control"] = open_control(&display_id, &refusal);
        }
    }
    if !wait {
        crate::cli_answer::print(&answer);
        return Ok(());
    }
    let view_id = answer["result"]["view_id"]
        .as_str()
        .ok_or("invalid_response")?;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let status = match view_status_value(env, view_id, false) {
            Ok(status) => status,
            Err(reason) => {
                crate::cli_answer::print(
                    &serde_json::json!({"ok":false,"request_id":answer["request_id"],"applied":"applied","reason":"page_status_unavailable","detail":reason,"view_id":view_id,"result":answer["result"],"next_action":format!("Run hide view show {view_id} or retry the same request ID")}),
                );
                return Err("page_status_unavailable".to_owned());
            }
        };
        let page = &status["view"]["page"];
        if page["load"].as_u64() != Some(load) {
            crate::cli_answer::print(
                &serde_json::json!({"ok":false,"request_id":answer["request_id"],"applied":"applied","reason":"page_superseded","view_id":view_id,"page":page,"next_action":"Run hide view show or open the page again with a new request ID"}),
            );
            return Err("page_superseded".to_owned());
        }
        match page["state"].as_str() {
            Some("loaded") => {
                crate::cli_answer::print(
                    &serde_json::json!({"ok":true,"request_id":answer["request_id"],"result":answer["result"],"page":page}),
                );
                return Ok(());
            }
            Some("failed") => {
                crate::cli_answer::print(
                    &serde_json::json!({"ok":false,"request_id":answer["request_id"],"applied":"applied","reason":"page_failed","view_id":view_id,"page":page,"next_action":"Inspect the page failure and retry with a new request ID"}),
                );
                return Err("page_failed".to_owned());
            }
            Some("disconnected" | "unsupported") => {
                crate::cli_answer::print(
                    &serde_json::json!({"ok":false,"request_id":answer["request_id"],"applied":"applied","reason":"page_unavailable","view_id":view_id,"page":page,"next_action":"Reconnect the Hide desktop window and run hide view show again"}),
                );
                return Err("page_unavailable".to_owned());
            }
            Some("unloaded") => {
                crate::cli_answer::print(
                    &serde_json::json!({"ok":false,"request_id":answer["request_id"],"applied":"applied","reason":"page_unloaded","view_id":view_id,"page":page,"next_action":format!("Run a hide browser command on {view_id}; Hide loads the page again without showing it")}),
                );
                return Err("page_unloaded".to_owned());
            }
            Some("pending" | "loading") => {}
            _ => {
                crate::cli_answer::print(
                    &serde_json::json!({"ok":false,"request_id":answer["request_id"],"applied":"applied","reason":"page_status_unavailable","view_id":view_id,"result":answer["result"],"page":page,"next_action":format!("Run hide view show {view_id} or retry the same request ID")}),
                );
                return Err("page_status_unavailable".to_owned());
            }
        }
        if std::time::Instant::now() >= deadline {
            crate::cli_answer::print(
                &serde_json::json!({"ok":false,"request_id":answer["request_id"],"applied":"applied","reason":"page_wait_timeout","view_id":view_id,"page":page,"next_action":format!("Run hide view show {view_id} or retry the same request ID")}),
            );
            return Err("page_wait_timeout".to_owned());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Why no daemon could be reached or started, in the categories a host shows.
#[derive(Debug, Eq, PartialEq)]
pub enum ConnectError {
    /// The daemon process could not start.
    StartFailed(String),
    /// A daemon was started but never answered its health check.
    NoResponse(String),
    /// A daemon of another build runs here and this `hide` is not the app's,
    /// so it neither replaces nor attaches to it.
    OtherBuild(String),
    /// The daemon stopped because a stored file could not be made this
    /// machine's (PRD core-host-node B2); the host names the file.
    StateRefused { file: String, detail: String },
    /// A Hide that ran as administrator made this account's state folder, and
    /// this one does not run as administrator (Windows): the host shows the
    /// commands, one a line, that give back the folders that one made.
    MadeAsAdministrator { commands: String, detail: String },
    /// The daemon of this state folder runs as administrator and this
    /// process does not (Windows): it neither opens that one nor starts a
    /// second beside it, and the host shows the command that ends it.
    RunningAsAdministrator { pid: u32 },
    /// The core runs a newer build than this app's (PRD core-host-node-move
    /// B11): the core is left as it is, and the host shows both builds and
    /// asks for this app to be updated.
    CoreNewer(CoreBuilds),
    /// This connection's update of the core to this app's build failed and
    /// the core runs its previous build (B10): the host shows both builds,
    /// Retry (the next connection's one attempt) and updating on the core's
    /// machine.
    UpdateFailed(CoreBuilds),
}

/// The core's machine and the two builds `hide connect` names to the host,
/// as the node's `/health` gives them (`builds`).
#[derive(Clone, Debug, serde::Deserialize, Eq, PartialEq)]
pub struct CoreBuilds {
    /// The core machine's name.
    pub machine: String,
    /// The core's build and this app's, as `build_order::Release::shown`.
    pub core: String,
    pub app: String,
}

impl ConnectError {
    fn reason(&self) -> &'static str {
        match self {
            ConnectError::StartFailed(_) => "start_failed",
            ConnectError::NoResponse(_) => "no_response",
            ConnectError::OtherBuild(_) => "other_build",
            ConnectError::StateRefused { .. } => "state_refused",
            ConnectError::MadeAsAdministrator { .. } => "made_as_administrator",
            ConnectError::RunningAsAdministrator { .. } => "running_as_administrator",
            ConnectError::CoreNewer(_) => "core_newer",
            ConnectError::UpdateFailed(_) => "update_failed",
        }
    }

    fn detail(&self) -> String {
        match self {
            ConnectError::StartFailed(detail)
            | ConnectError::NoResponse(detail)
            | ConnectError::OtherBuild(detail)
            | ConnectError::StateRefused { detail, .. } => detail.clone(),
            ConnectError::MadeAsAdministrator { commands, detail } => format!(
                "{detail}. Run this in a terminal opened as administrator, then open Hide again as usual:\n{commands}"
            ),
            ConnectError::RunningAsAdministrator { pid } => administrators_daemon(*pid),
            ConnectError::CoreNewer(newer) => format!(
                "the core on {} runs {}, newer than this app's {}",
                newer.machine, newer.core, newer.app
            ),
            ConnectError::UpdateFailed(failed) => format!(
                "the core on {} could not be updated to {} and runs {}",
                failed.machine, failed.app, failed.core
            ),
        }
    }
}

/// The one discovery path: the live daemon the state file names, or a new
/// one started and waited for. `open` and `connect` both run it, so a host
/// that loads the shell itself can never start a second daemon.
///
/// A live daemon of another build than the `hided` beside this CLI is
/// stopped and replaced (PRD labels-in-hided D-19) when this `hide` is the
/// app's own, the one in an app bundle's `Contents/Resources`: the app and
/// its daemon are always one build. Any other `hide` (a dev build, a copy)
/// refuses with the mismatch named and attaches to nothing, because the
/// installed app's daemon is the operator's. A daemon that will not stop
/// is a start failure. Only the daemon of this state folder is looked at,
/// so a dev or e2e daemon elsewhere is never replaced, and stopping it
/// leaves the pane holders, their panes and their agents running.
///
/// The whole look-and-replace holds this state folder's connect lock, so
/// two connects never both stop a daemon and start their own.
///
/// A daemon in the node role is then waited for as [`await_core_link`]
/// says.
fn connect(env: &Env) -> Result<Healthy, ConnectError> {
    let healthy = find_or_start(env)?;
    await_core_link(&healthy.0)?;
    Ok(healthy)
}

/// Whether this state folder's daemon runs now, started here when it did
/// not: [`connect`] for a caller that prints nothing of it.
pub(crate) fn core_started(env: &Env) -> bool {
    connect(env).is_ok()
}

/// A daemon and the `/health` it answered when it was found or started: its
/// role and node are read from that answer, never asked for again.
type Healthy = (DaemonState, serde_json::Value);

/// How long `hide connect` waits for a node-role daemon's first word from
/// its core.
const CORE_LINK_WITHIN: Duration = Duration::from_secs(20);

/// A daemon in the node role (PRD core-host-node-remote-core D-08, D-23)
/// attaches the host once its first attempt to link to its core ended: a
/// live link, a core it is updating to this build (PRD core-host-node-move
/// B10), a core that is not running or cannot be reached, which the
/// window shows as its reconnecting state, or a link the operator ended
/// from this machine's window, which the window offers to restore (B16).
/// This connection first gives a core update that failed on the last one
/// its attempt (B20). A core of
/// another build refuses the node, and the host shows the failure it shows
/// for a local daemon of another build; a newer core or a failed update is
/// named with both builds. Past [`CORE_LINK_WITHIN`] the host attaches and
/// the window shows the same reconnecting state. A daemon that is its own
/// core answers at once.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn await_core_link(state: &DaemonState) -> Result<(), ConnectError> {
    let deadline = std::time::Instant::now() + CORE_LINK_WITHIN;
    let mut connected = false;
    loop {
        let Ok(health) = health_json(state.port, HEALTH_REQUEST) else {
            return Ok(());
        };
        if health["role"] != "node" {
            return Ok(());
        }
        if !connected {
            connected = true;
            connect_again(state).map_err(ConnectError::NoResponse)?;
            continue;
        }
        if health["core_link"] == "connecting" && std::time::Instant::now() < deadline {
            std::thread::sleep(HEALTH_PAUSE);
            continue;
        }
        let builds = || {
            serde_json::from_value::<CoreBuilds>(health["builds"].clone()).map_err(|error| {
                ConnectError::StartFailed(format!("the node's health names no builds: {error}"))
            })
        };
        let named = |kind: &str, builds: &CoreBuilds| {
            eprintln!(
                "{}",
                serde_json::json!({
                    "component": "hide", "kind": kind, "pid": state.pid,
                    "core": builds.core, "app": builds.app,
                })
            );
        };
        if health["core_link_reason"] == "core_newer" {
            let newer = builds()?;
            named("core.newer_refused", &newer);
            return Err(ConnectError::CoreNewer(newer));
        }
        if health["core_link_reason"] == "update_failed" {
            let failed = builds()?;
            named("core.update_failed", &failed);
            return Err(ConnectError::UpdateFailed(failed));
        }
        if health["core_link_reason"] == "other_build" {
            eprintln!(
                "{}",
                serde_json::json!({
                    "component": "hide", "kind": "core.other_build_refused",
                    "pid": state.pid, "build": health["build"],
                })
            );
            return Err(ConnectError::OtherBuild(format!(
                "the core this machine's hided links to runs another build than build {}, and refused it",
                health["build"].as_str().unwrap_or("unknown"),
            )));
        }
        return Ok(());
    }
}

/// Tells the node daemon a window connects, which gives a core update
/// that failed on the last connection this one's attempt.
fn connect_again(state: &DaemonState) -> Result<(), String> {
    ask_daemon(state, "/core-link/connect")
        .map_err(|error| format!("the node did not take this connection: {error}"))
}

/// Asks the daemon `state` names for `path` with its token, for what is asked
/// with no words and answered with none.
fn ask_daemon(state: &DaemonState, path: &str) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HEALTH_REQUEST))
        .proxy(None)
        .build()
        .into();
    agent
        .post(&format!("http://127.0.0.1:{}{path}", state.port))
        .header("Authorization", &format!("Bearer {}", state.token))
        .send_empty()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The resources folder of the desktop package `program` runs from, as the
/// app's note names it (`hide_kit::app::note`). Judged by the file `program`
/// is, not the link it was invoked through: the kit's command resolves into
/// its package, and a link that only looks like a package path has no
/// authority. Spelled as Hide's canonical path, without the `\\?\` prefix
/// Windows adds, so the kit's command in `~/.local/bin` can name the folder
/// by a relative way on the same drive.
fn package_of(program: &Path) -> Option<std::path::PathBuf> {
    hide_platform::fs::identity::canonical(program)
        .ok()
        .as_deref()
        .and_then(hide_kit::bundled_kit_dir)
}

/// The daemon of this state folder, replaced or started as [`connect`]
/// says.
fn find_or_start(env: &Env) -> Result<Healthy, ConnectError> {
    let build = crate::build_id::of_file(&daemon_binary().map_err(ConnectError::StartFailed)?)
        .map_err(ConnectError::StartFailed)?;
    #[cfg(unix)]
    move_legacy_state(env).map_err(ConnectError::StartFailed)?;
    let _serialized =
        state_file::lock_connect(&env.state_dir).map_err(|error| lock_refused(env, &error))?;
    let package = std::env::current_exe().ok().as_deref().and_then(package_of);
    // The app says it opens this folder's core, before anything below can
    // end the connect: from now on the app updates that core, and a paired
    // machine's raise leaves it alone (B23). The connect goes on without
    // the note, which the next one writes.
    if let Some(package) = &package
        && let Err(message) = hide_kit::app::note(&env.state_dir, package)
    {
        eprintln!(
            "{}",
            serde_json::json!({
                "component": "hide", "kind": "app.not_noted", "message": message,
            })
        );
    }
    if let Some(state) = live_administrators_daemon(&env.state_dir) {
        return Err(ConnectError::RunningAsAdministrator { pid: state.pid });
    }
    if let Some((state, health)) = healthy_daemon(env) {
        let running = health.get("build").and_then(serde_json::Value::as_str);
        if running == Some(build.as_str()) {
            return Ok((state, health));
        }
        if package.is_none() {
            eprintln!(
                "{}",
                serde_json::json!({
                    "component": "hide", "kind": "daemon.other_build_refused",
                    "pid": state.pid, "running_build": running, "build": build,
                })
            );
            return Err(ConnectError::OtherBuild(format!(
                "a hided of another build is running (pid {}, build {}); this hide is not from a desktop package (build {build}) and neither replaces nor attaches to it",
                state.pid,
                running.unwrap_or("unknown"),
            )));
        }
        if let Some(program) = health["starter"]["program"].as_str() {
            let program = std::path::PathBuf::from(program);
            return update_started_core(env, (state, health), &build, &program);
        }
        eprintln!(
            "{}",
            serde_json::json!({
                "component": "hide", "kind": "daemon.replacing",
                "pid": state.pid, "running_build": running, "build": build,
            })
        );
        stop_daemon(&env.state_dir, &state).map_err(|detail| {
            eprintln!(
                "{}",
                serde_json::json!({"component": "hide", "kind": "daemon.replace_failed", "pid": state.pid, "message": detail})
            );
            ConnectError::StartFailed(detail)
        })?;
    }
    // A paired machine's core runs under its login item (PRD
    // device-connect-iroh D-41): the item starts it, with its marker put
    // back, and a core of an older build it started is updated. An item
    // that cannot start it (no GUI session, turned off in the login items,
    // its task deleted) leaves the core to this start, so the app opens.
    let agents = crate::always_on::agents_for(&env.home);
    let item_started = crate::login_item::installed(&agents, &env.home, &env.state_dir)
        .map_err(ConnectError::StartFailed)?
        && match crate::login_item::start_installed(&agents, &env.home, &env.state_dir) {
            Ok(()) => true,
            Err(message) => {
                eprintln!(
                    "{}",
                    serde_json::json!({
                        "component": "hide", "kind": "core.item_unavailable",
                        "message": message,
                    })
                );
                false
            }
        };
    if item_started {
        let (state, health) = wait_for_item_core(env)?;
        if health["build"] == build.as_str() {
            return Ok((state, health));
        }
        if package.is_none() {
            return Err(ConnectError::OtherBuild(format!(
                "the core its login item runs (pid {}) is build {}; this hide is not from a desktop package (build {build}) and does not update it",
                state.pid,
                health["build"].as_str().unwrap_or("unknown"),
            )));
        }
        let program = health["starter"]["program"]
            .as_str()
            .map(std::path::PathBuf::from)
            .ok_or_else(|| {
                ConnectError::StartFailed(
                    "the core its login item started names no program".to_owned(),
                )
            })?;
        return update_started_core(env, (state, health), &build, &program);
    }
    let spawned_at = unix_ms();
    let mut daemon = spawn_daemon(env, false).map_err(ConnectError::StartFailed)?;
    let started = wait_healthy(env, &mut daemon, spawned_at);
    // The daemon outlives this command; nothing waits for it.
    std::mem::forget(daemon);
    started
}

/// Why the connect lock was refused. For a state folder, or a lock in it,
/// that a Hide running as administrator made, what gives this account its
/// folders back: `~/.hide` with all in it, else the state folder alone, and
/// the folder beside the system's own state that keeps the folder locks
/// (`hide_platform::fs::lock`), which a save made that Hide make too.
fn lock_refused(env: &Env, error: &io::Error) -> ConnectError {
    use hide_platform::fs::private;
    let detail = format!("the connect lock: {error}");
    let made = |path: &Path| private::made_as_administrator(path).unwrap_or(false);
    let hide_home = hide_kit::layout::hide_home(&env.home);
    let own = if made(&hide_home) {
        hide_home
    } else if made(&env.state_dir) || made(&state_file::connect_lock(&env.state_dir)) {
        env.state_dir.clone()
    } else {
        return ConnectError::StartFailed(detail);
    };
    let locks = hide_platform::host::state_dir()
        .map(|state| state.join("hide"))
        .ok()
        .filter(|locks| made(locks));
    ConnectError::MadeAsAdministrator {
        commands: [Some(own), locks]
            .iter()
            .flatten()
            .map(|folder| private::give_back_command(folder))
            .collect::<Vec<_>>()
            .join("\n"),
        detail,
    }
}

/// How long the core a login item started has to answer `/health`.
const ITEM_CORE_ANSWERS_WITHIN: Duration = Duration::from_secs(30);

/// The daemon of this state folder once the core its login item started
/// answers, of whatever build.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn wait_for_item_core(env: &Env) -> Result<Healthy, ConnectError> {
    let deadline = std::time::Instant::now() + ITEM_CORE_ANSWERS_WITHIN;
    loop {
        if let Some(healthy) = healthy_daemon(env) {
            return Ok(healthy);
        }
        if std::time::Instant::now() >= deadline {
            return Err(ConnectError::NoResponse(format!(
                "the core its login item starts did not answer within {}s",
                ITEM_CORE_ANSWERS_WITHIN.as_secs()
            )));
        }
        std::thread::sleep(HEALTH_PAUSE);
    }
}

/// How long an updated core has to answer `/health` once its update said
/// it takes links.
const UPDATED_CORE_ANSWERS_WITHIN: Duration = Duration::from_secs(10);

/// A core of another build that its starter runs here (a paired machine's,
/// or one a move before 1.2.0 placed on this machine) is never stopped
/// for this app's own: its login item would start that build again at the
/// next login beside this one. This app replaces it through the updater a
/// node runs (B10): this build goes into a version folder beside the
/// core's, and its own `hided core-update` replaces the core through the
/// starter, or goes back to the build it ran. Each connection is one
/// attempt (B20). The app the operator put on this machine is the build it
/// runs, as it is with no login item: a newer core is lowered to it and a
/// build neither orders is replaced by it, rather than the app being told
/// to update (operator review 2026-11-23).
fn update_started_core(
    env: &Env,
    (state, health): Healthy,
    build: &str,
    program: &Path,
) -> Result<Healthy, ConnectError> {
    use crate::build_order::{Release, Standing};
    let core: Release = serde_json::from_value(health["release"].clone()).map_err(|error| {
        ConnectError::StartFailed(format!("the core's health names no release: {error}"))
    })?;
    let running = health["build"]
        .as_str()
        .ok_or_else(|| ConnectError::StartFailed("the core's health names no build".to_owned()))?;
    let ours = Release::of_this_build();
    let builds = CoreBuilds {
        machine: crate::host_name().ok_or_else(|| {
            ConnectError::StartFailed("this machine would not say its name".to_owned())
        })?,
        core: core.shown(),
        app: ours.shown(),
    };
    let log = |kind: &str, fields: serde_json::Value| {
        let mut record = serde_json::json!({
            "component": "hide", "kind": kind, "pid": state.pid,
            "core": builds.core, "app": builds.app,
        });
        if let (Some(record), serde_json::Value::Object(fields)) = (record.as_object_mut(), fields)
        {
            record.extend(fields);
        }
        eprintln!("{record}");
    };
    let standing = match crate::build_order::standing((build, &ours), (running, &core)) {
        Standing::Same => return Ok((state, health)),
        Standing::Newer => "newer",
        Standing::Older => "older",
        Standing::Unordered => "unordered",
    };
    let intent = crate::core_update::new_intent();
    log(
        "core.update_started",
        serde_json::json!({"intent": intent, "standing": standing}),
    );
    let failed = |reason: String| {
        log(
            "core.update_failed",
            serde_json::json!({"intent": intent, "reason": reason}),
        );
        ConnectError::UpdateFailed(builds.clone())
    };
    // Only a build's own place is installed beside: a program anywhere else
    // names no install root.
    let root = hide_platform::path::to_wire(program)
        .map_err(|error| format!("{}: {error}", program.display()))
        .and_then(|wire| hide_kit::build_of(&wire))
        .and_then(|place| {
            hide_platform::path::from_wire(&place.root)
                .map_err(|error| format!("{}: {error}", place.root))
        })
        .map_err(failed)?;
    let packages = daemon_binary()
        .map(|hided| {
            hide_node::ssh::host::HelperPackages::new(
                hided.parent().map(Path::to_path_buf),
                RELEASE,
            )
        })
        .map_err(failed)?;
    let new = packages.install_here(&root).map_err(failed)?;
    let mut command = std::process::Command::new(&new);
    command
        .arg("core-update")
        .arg("--state-dir")
        .arg(&env.state_dir)
        .arg("--previous")
        .arg(program)
        .args(["--intent", &intent]);
    // Its own process group, so a host that gives up on this connect and
    // kills it never cuts the update short. A test fixture's update starts
    // the core as its resident child, which leaves its job on Windows; the
    // login item's core is Task Scheduler's and in no job of this process.
    let finished = hide_platform::process::run_to_end_letting_residents_leave(
        &mut command,
        crate::core_update::WITHIN,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .map_err(|error| failed(format!("core-update: {error:?}")))?;
    let exit = finished
        .code
        .map_or_else(|| "on a signal".to_owned(), |code| code.to_string());
    crate::core_update::outcome(&finished.stdout, &exit, &finished.stderr).map_err(failed)?;
    log("core.updated", serde_json::json!({"intent": intent}));
    wait_for_build(env, build)
}

/// The daemon of this state folder once it runs `build` and answers.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn wait_for_build(env: &Env, build: &str) -> Result<Healthy, ConnectError> {
    let deadline = std::time::Instant::now() + UPDATED_CORE_ANSWERS_WITHIN;
    loop {
        if let Some((state, health)) = healthy_daemon(env)
            && health["build"] == build
        {
            return Ok((state, health));
        }
        if std::time::Instant::now() >= deadline {
            return Err(ConnectError::NoResponse(format!(
                "the core updated to build {build} did not answer within {}s",
                UPDATED_CORE_ANSWERS_WITHIN.as_secs()
            )));
        }
        std::thread::sleep(HEALTH_PAUSE);
    }
}

/// Moves the legacy default state folder into place before anything looks
/// for a daemon (PRD hide-home-layout D-05). The daemon running from it is
/// the process its state names, proven to be that daemon ([`proven_daemon`]),
/// so a reused pid is never signalled.
#[cfg(unix)]
fn move_legacy_state(env: &Env) -> Result<(), String> {
    let Some(legacy) = env.legacy_state_dir.as_deref() else {
        return Ok(());
    };
    let moved = crate::state_move::move_legacy(legacy, &env.state_dir, |legacy| {
        let Some(state) = state_file::read_state(legacy)
            .ok()
            .flatten()
            .and_then(|state| {
                proven_daemon(state, |state| health_of(state, HEALTH_REQUEST).is_ok())
            })
        else {
            return Ok(None);
        };
        stop_daemon(legacy, &state)?;
        Ok(Some(state.pid))
    })
    .map_err(|detail| format!("the state folder could not be moved: {detail}"))?;
    if let crate::state_move::Moved::Moved { stopped_pid } = moved {
        eprintln!(
            "{}",
            serde_json::json!({
                "component": "hide", "kind": "state.moved",
                "from": legacy.display().to_string(),
                "to": env.state_dir.display().to_string(),
                "stopped_pid": stopped_pid,
            })
        );
    }
    Ok(())
}

/// `state` when its pid is still the daemon that recorded it. A state that
/// recorded its daemon's process start is proven by the kernel's answer
/// alone, so a daemon too busy to answer is still found; one an earlier
/// build wrote without a start (before v0.3.0) is judged by liveness only,
/// which a reused pid passes, so it is proven only when the daemon answers
/// as itself (`answers`), and an answer that does not come leaves it
/// unproven.
#[cfg(unix)]
fn proven_daemon(
    state: DaemonState,
    answers: impl FnOnce(&DaemonState) -> bool,
) -> Option<DaemonState> {
    let proven = still_the_daemon(&state) && (state.pid_started.is_some() || answers(&state));
    proven.then_some(state)
}

fn open(env: &Env) -> Result<(), String> {
    let (state, health) = connect(env).map_err(|error| error.detail())?;
    open_browser(&state, &health)
}

/// `hide <path>`: the folder is read on this machine, then opened as a
/// project of the machine's Hide (`hided/src/project_open.rs`). On the
/// core's own machine the command finds or starts the daemon as bare `hide`
/// does and asks with its pane's credential from a pane, the daemon's token
/// from a plain terminal; with no window open there it then opens Hide as
/// bare `hide` does, unless the open was an agent's temporary project. On a
/// connected device, or a machine whose
/// Hide is a window of a core elsewhere, a pane asks with its credential and
/// a plain shell asks the machine's node link as a process of its account.
fn open_path(env: &Env, raw: &str) -> Result<(), String> {
    let folder = local_folder(raw)?;
    let wire = hide_platform::path::to_wire(&folder)
        .map_err(|_| format!("{raw}: Hide cannot spell this folder's path; rename it and retry"))?;
    let in_pane = env.from_pane();
    if let Some(answer) = open_path_elsewhere(env, &wire, in_pane) {
        let answer =
            answer.map_err(|reason| open_path_refusal(&reason, open_path_next_action(&reason)))?;
        let result = open_path_result(&answer)?;
        if result["window"] != true && result["temporary"] != true {
            println!(
                "Hide's window is not open on the machine that runs Hide; the project is in front when it opens."
            );
        }
        return Ok(());
    }
    let (state, health) = connect(env).map_err(|error| error.detail())?;
    // A pane's command proves its pane, so the core tells an agent's open,
    // which adds a temporary project, from a person's; a plain terminal asks
    // with the daemon's token as the operator.
    let answer = if in_pane {
        crate::workspace_cli::Credential::acquire(env).and_then(|mut credential| {
            crate::workspace_cli::request_project_open(&mut credential, &wire)
        })
    } else {
        crate::workspace_cli::request_project_open_with_token(state.port, &state.token, &wire)
    }
    .map_err(|reason| open_path_refusal(&reason, open_path_next_action(&reason)))?;
    let result = open_path_result(&answer)?;
    if result["window"] != true && result["temporary"] != true {
        open_browser(&state, &health)?;
    }
    Ok(())
}

/// `hide <path>` asked of a core on another machine, or `None` when this
/// machine runs the core, or would once bare `hide` starts it. A pane's
/// command proves its pane. A plain shell, an ssh login to a device, asks
/// the device's link as a process of its account; that this machine is a
/// device is read from what runs, not from where this binary lives: no core
/// daemon here and a live link of this account. With neither, only a
/// helper's binary is a device, one not connected now.
fn open_path_elsewhere(
    env: &Env,
    wire: &str,
    in_pane: bool,
) -> Option<Result<serde_json::Value, String>> {
    let daemon = healthy_daemon(env);
    if daemon
        .as_ref()
        .is_some_and(|(_, health)| health["role"] != "node")
    {
        return None;
    }
    if in_pane {
        return (daemon.is_some() || runs_from_helper_kit(env)).then(|| {
            crate::workspace_cli::Credential::acquire(env).and_then(|mut credential| {
                crate::workspace_cli::request_project_open(&mut credential, wire)
            })
        });
    }
    match crate::workspace_cli::request_project_open_on_bridge(env, wire) {
        Err(reason)
            if reason == crate::workspace_cli::NOT_LINKED
                && daemon.is_none()
                && !runs_from_helper_kit(env) =>
        {
            None
        }
        answer => Some(answer),
    }
}

/// The folder `raw` names on this machine, resolved from the working
/// directory without following its links (the `$HOME` line or the device's
/// helper judges those), or why it is not one.
fn local_folder(raw: &str) -> Result<std::path::PathBuf, String> {
    let path = std::path::absolute(raw).map_err(|_| {
        open_path_refusal(
            "invalid_path",
            "Run it from a folder that still exists, or give an absolute path",
        )
    })?;
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_dir() => Ok(path),
        Ok(_) => Err(format!(
            "{raw} is a file, not a folder: give the folder to open as a project"
        )),
        // A bare word that names no folder may be a mistyped command.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(
            if raw.contains(['/', '\\']) || raw.starts_with('.') || raw.starts_with('~') {
                format!("{raw}: no folder is there; check the path")
            } else {
                format!(
                    "{raw} is neither a folder here nor a hide command: check the path, or run hide --help for the commands"
                )
            },
        ),
        Err(_) => Err(format!(
            "{raw}: Hide cannot read this folder; check its permissions"
        )),
    }
}

/// Whether this `hide` is a build Hide placed in the account's helper root:
/// the command a connected device's kit installs, which never starts a
/// daemon of its own for `hide <path>`.
fn runs_from_helper_kit(env: &Env) -> bool {
    let root = hide_kit::layout::helper_root(&env.home);
    let (Ok(exe), Ok(root)) = (
        std::env::current_exe().and_then(|exe| hide_platform::fs::identity::canonical(&exe)),
        hide_platform::fs::identity::canonical(&root),
    ) else {
        return false;
    };
    exe.starts_with(root)
}

/// The answer of a `hide <path>` request, said to the person who typed it.
fn open_path_result(answer: &serde_json::Value) -> Result<serde_json::Value, String> {
    if answer["ok"] != true {
        let reason = answer["reason"].as_str().unwrap_or("project_open_failed");
        let next = answer["next_action"]
            .as_str()
            .unwrap_or_else(|| hide_core::project_open::next_action(reason));
        return Err(open_path_refusal(reason, next));
    }
    let result = answer["result"].clone();
    let (label, path) = (
        result["label"].as_str().unwrap_or_default(),
        result["path"].as_str().unwrap_or_default(),
    );
    if result["temporary"] == true {
        // An agent's open: nothing came forward on the operator's screen.
        println!(
            "Opened {label} ({path}) as a temporary project: it leaves Hide's project list once no agent works there. Start an agent in it with `hide agent spawn --repo {path}`."
        );
    } else if result["added"] == true {
        println!("Added {label} ({path}) as a project and brought it forward in Hide.");
    } else {
        println!("Brought {label} ({path}) forward in Hide.");
    }
    Ok(result)
}

/// A refusal as `hide <path>` prints it: the reason, then what to do.
fn open_path_refusal(reason: &str, next_action: &str) -> String {
    format!("hide could not open the folder ({reason}): {next_action}")
}

/// What to do about a refusal the transport, rather than the core, gave.
fn open_path_next_action(reason: &str) -> &'static str {
    match reason {
        "caller_not_in_pane" => {
            "On a connected device, run it in a Hide pane there: Hide takes a device's commands only from the panes it runs, and this shell is not one"
        }
        "hide_unavailable" | "bridge_unavailable" | crate::workspace_cli::NOT_LINKED => {
            "This device is not connected to Hide: connect it in Hide first, then run it again"
        }
        "bridge_ambiguous" => {
            "More than one Hide has this device open; run it in a Hide pane of the one you mean"
        }
        "credential_rejected" => "Run hide status, then retry",
        "request_timeout" => {
            "Run it again: a folder already added is only brought forward, never added twice"
        }
        other => hide_core::project_open::next_action(other),
    }
}

fn connect_json(env: &Env) -> Result<(), String> {
    let (line, result) =
        match connect(env).map(|(state, health)| attached_json(&state, &health, "ok")) {
            Ok(Ok(line)) => (line, Ok(())),
            // The node names a machine this build does not take, so where its
            // screens run is unknown: no address is handed out.
            Ok(Err(detail)) => (
                serde_json::json!({"ok": false, "reason": "no_response", "detail": detail}),
                Err(format!("no_response: {detail}")),
            ),
            Err(error) => (
                match &error {
                    ConnectError::StateRefused { file, .. } => serde_json::json!({
                        "ok": false,
                        "reason": error.reason(),
                        "detail": error.detail(),
                        "file": file,
                    }),
                    ConnectError::MadeAsAdministrator { commands, .. } => serde_json::json!({
                        "ok": false,
                        "reason": error.reason(),
                        "detail": error.detail(),
                        "command": commands,
                    }),
                    ConnectError::RunningAsAdministrator { .. } => serde_json::json!({
                        "ok": false,
                        "reason": error.reason(),
                        "detail": error.detail(),
                        "command": end_administrators_daemon(),
                    }),
                    ConnectError::CoreNewer(builds) | ConnectError::UpdateFailed(builds) => {
                        serde_json::json!({
                            "ok": false,
                            "reason": error.reason(),
                            "detail": error.detail(),
                            "machine": builds.machine,
                            "core": builds.core,
                            "app": builds.app,
                        })
                    }
                    _ => serde_json::json!({
                        "ok": false,
                        "reason": error.reason(),
                        "detail": error.detail(),
                    }),
                },
                Err(format!("{}: {}", error.reason(), error.detail())),
            ),
        };
    println!("{line}");
    result
}

/// The attach-only probe: never starts a daemon.
/// The environment keys a command reads. `None` is every key: the command acts
/// on the daemon's whole configuration, as the daemon does, and refuses on any
/// invalid one. `stop` and `status` only find a daemon, so an unrelated key
/// (an opener, a port) must not decide whether a running daemon can be asked
/// about or stopped.
fn needed_keys(kind: &CommandKind) -> Option<&'static [&'static str]> {
    match kind {
        CommandKind::Stop { .. }
        | CommandKind::Status { json: true }
        | CommandKind::AlwaysOn(_) => Some(env::STATE_FOLDER_KEYS),
        CommandKind::RuntimePrepare => Some(&[env::HOME]),
        CommandKind::Status { json: false } => Some(env::STATUS_KEYS),
        _ => None,
    }
}

fn status_json(state_dir: &Path) -> Result<(), String> {
    let line = match healthy_daemon_in(state_dir) {
        Some((state, health)) => {
            let mut line = attached_json(&state, &health, "running")?;
            // The process answers, so a host attaches to it; whether it
            // takes pane commands is its listeners' answer.
            if let Some(listeners) = health.get("listeners") {
                line["listeners"] = listeners.clone();
            }
            line
        }
        None => serde_json::json!({ "running": false }),
    };
    println!("{line}");
    Ok(())
}

/// A live daemon as a host loads it. The URL carries the token in its hash,
/// exactly as `open` hands it to a browser.
fn attached_json(
    state: &DaemonState,
    health: &serde_json::Value,
    flag: &str,
) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        flag: true,
        "url": daemon_url(state, health)?,
        "port": state.port,
        "pid": state.pid,
    }))
}

fn daemon_url(state: &DaemonState, health: &serde_json::Value) -> Result<String, String> {
    let url = format!("http://127.0.0.1:{}/#token={}", state.port, state.token);
    Ok(match screen_node(health)? {
        Some(node) => format!("{url}&node={node}"),
        None => url,
    })
}

/// The machine a node-role daemon's screens run on, which the page reads
/// from its hash to tell this machine's panes and checkouts from the
/// core's (PRD core-host-node-remote-core B13); `None` for a daemon that is
/// its own core, whose screens' machine is the core's. Read from the
/// `/health` the daemon answered when it was found, so no second request can
/// fail where the first answered. A node id this build does not take is an
/// error: a node's screen opened as the core's would draw the node's panes
/// as the core's.
fn screen_node(health: &serde_json::Value) -> Result<Option<String>, String> {
    if health["role"] != "node" {
        return Ok(None);
    }
    health["node"]
        .as_str()
        .filter(|node| {
            !node.is_empty()
                && node.len() <= 128
                && node
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .map(|node| Some(node.to_owned()))
        .ok_or_else(|| "the node daemon names a machine this build does not take".to_owned())
}

/// `hide import herdr [--yes]` (B17): what this machine's Herdr session
/// would bring in and what moving it ends, and with `--yes` the same move or
/// import the screen's button makes, through the daemon's token as `hide
/// <path>` asks.
fn import_herdr(env: &Env, yes: bool) -> Result<(), String> {
    let (state, _) = connect(env).map_err(|error| error.detail())?;
    let answer =
        crate::workspace_cli::request_herdr_import_with_token(state.port, &state.token, yes)?;
    if answer["ok"] != true {
        return Err(format!(
            "{}: {}",
            answer["reason"]
                .as_str()
                .unwrap_or("herdr_import_unavailable"),
            answer["next_action"]
                .as_str()
                .unwrap_or("Run the command again")
        ));
    }
    for line in import_herdr_lines(&answer["result"], yes) {
        println!("{line}");
    }
    Ok(())
}

/// The lines `hide import herdr` prints for the daemon's `result`.
fn import_herdr_lines(result: &serde_json::Value, yes: bool) -> Vec<String> {
    let offered = &result["offered"];
    let count = |field: &str| offered[field].as_u64().unwrap_or(0);
    let mut lines = Vec::new();
    if offered["failure"] == "unreadable" {
        lines.push(format!(
            "Hide could not read the Herdr session: {}",
            offered["reason"].as_str().unwrap_or("no reason given")
        ));
    }
    if let Some(refused) = offered["refused"].as_array() {
        for workspace in refused {
            lines.push(format!(
                "Not moved: {}: {}",
                workspace["label"].as_str().unwrap_or(""),
                workspace["reason"].as_str().unwrap_or("")
            ));
        }
    }
    if count("workspaces") == 0 && count("waiting") > 0 && offered["kind"] == "import" {
        lines.push(format!(
            "Herdr closed, so {} conversations an earlier import left open in it can resume here.",
            count("waiting")
        ));
        lines.push(if result["asked"] == true {
            "Resuming: Hide starts again with them.".to_owned()
        } else if yes {
            "Nothing was resumed: a move is already under way.".to_owned()
        } else {
            "Run `hide import herdr --yes` to resume them.".to_owned()
        });
        return lines;
    }
    if count("workspaces") == 0 {
        if lines.is_empty() {
            lines.push("This machine has no Herdr session left to move into Hide.".to_owned());
        }
        return lines;
    }
    let what = format!(
        "{} workspaces, {} tabs and {} agents",
        count("workspaces"),
        count("tabs"),
        count("agents")
    );
    let moving = offered["kind"] == "move";
    if moving {
        lines.push(format!("Hide's Herdr is running {what}."));
        lines.push("Moving stops it: the commands running in it end, and the agents reopen where their conversations left off.".to_owned());
    } else {
        lines.push(format!("The Herdr session holds {what}."));
        lines.push("Importing leaves Herdr as it is.".to_owned());
        if offered["herdr_running"] == true {
            lines.push(
                "Herdr is running, so the conversations open in it open here as shells.".to_owned(),
            );
        }
    }
    lines.push(match (result["asked"] == true, yes, moving) {
        (true, _, true) => "Moving: Hide starts again with them.".to_owned(),
        (true, _, false) => "Importing: Hide starts again with them.".to_owned(),
        (false, true, _) => "Nothing was moved: a move is already under way.".to_owned(),
        (false, false, true) => "Run `hide import herdr --yes` to move them.".to_owned(),
        (false, false, false) => "Run `hide import herdr --yes` to import them.".to_owned(),
    });
    lines
}

fn status(state_dir: &Path, idle_secs: u64) -> Result<(), String> {
    match healthy_daemon_in(state_dir) {
        Some((state, health)) => println!("{}", status_text(&state, &health, idle_secs)),
        None => match live_administrators_daemon(state_dir) {
            Some(state) => println!("{}", administrators_daemon(state.pid)),
            None => println!("Hide is not running"),
        },
    }
    Ok(())
}

/// What `hide status` says of the daemon `state` names, from its `/health`:
/// running, or, while a listener it serves takes no connection, what that
/// refuses. A daemon of a build before `listeners` reports none.
fn status_text(state: &DaemonState, health: &serde_json::Value, idle_secs: u64) -> String {
    let clients = health
        .get("clients")
        .and_then(|value| value.as_u64())
        .unwrap_or(0);
    let idle = health
        .get("idle_remaining_secs")
        .and_then(|value| value.as_u64())
        .unwrap_or(idle_secs);
    let problems: Vec<String> = [
        (
            "pane_bootstrap",
            "pane commands and agent hooks are refused",
        ),
        ("node_attach", "other machines' nodes cannot connect"),
    ]
    .into_iter()
    .filter_map(|(listener, refused)| {
        let advice = match health["listeners"][listener].as_str()? {
            "failing" => "Hide tries again; restart Hide if it stays",
            "stopped" => "restart Hide",
            _ => return None,
        };
        Some(format!("  {refused}: {advice}"))
    })
    .collect();
    let facts = format!(
        "pid {}  port {}  clients {clients}  idle {idle}s remaining",
        state.pid, state.port
    );
    if problems.is_empty() {
        format!("Hide is running  {facts}")
    } else {
        format!("Hide is not working  {facts}\n{}", problems.join("\n"))
    }
}

/// Answers the folder the desktop host runs this package's daemon, CLI and
/// pane holder from, as one JSON line. A Windows package's is a copy outside its
/// install folder (PRD auto-update D-10), made here once per build, and the
/// copies of other builds nothing runs from are removed; what could not be
/// removed is reported to stderr as records the host logs (D-11). Elsewhere
/// it is the package's own resources folder. A `hide` outside a package has
/// no runtime to prepare.
fn runtime_prepare(home: &Path) -> Result<(), String> {
    let package = std::env::current_exe()
        .and_then(|path| hide_platform::fs::identity::canonical(&path))
        .ok()
        .as_deref()
        .and_then(hide_kit::bundled_kit_dir);
    let Some(package) = package else {
        println!(
            "{}",
            serde_json::json!({ "ok": false, "reason": "not_packaged" })
        );
        return Err(
            "this hide is not from a desktop package, so it has no runtime to prepare".to_owned(),
        );
    };
    if !cfg!(windows) || hide_kit::runtime::is_runtime_copy(&package) {
        println!(
            "{}",
            serde_json::json!({ "ok": true, "dir": package, "copied": false })
        );
        return Ok(());
    }
    let daemon = package.join(format!("hided{}", std::env::consts::EXE_SUFFIX));
    let build = hide_kit::runtime::build_name(VERSION, &crate::build_id::of_file(&daemon)?)?;
    let prepared = hide_kit::runtime::prepare(&package, home, &build)?;
    let pruned = &prepared.pruned;
    for name in &pruned.in_use {
        eprintln!(
            "{}",
            serde_json::json!({ "component": "hide", "kind": "runtime.copy_in_use", "copy": name })
        );
    }
    for (name, detail) in &pruned.failed {
        eprintln!(
            "{}",
            serde_json::json!({ "component": "hide", "kind": "runtime.copy_remove_failed", "copy": name, "detail": detail })
        );
    }
    if let Some(count) = pruned.over_cap {
        eprintln!(
            "{}",
            serde_json::json!({ "component": "hide", "kind": "runtime.copies_over_cap", "count": count, "cap": hide_kit::runtime::COPIES_CAP })
        );
    }
    println!(
        "{}",
        serde_json::json!({ "ok": true, "dir": prepared.dir, "copied": prepared.copied, "removed": pruned.removed })
    );
    Ok(())
}

/// Ends the daemon `daemon` and starts the next, when `daemon` is still the
/// one this state folder names. A daemon that was stopped or replaced since
/// the request was made is never touched, and nothing is started for it.
/// The check, the stop and the start all happen under `connect.lock`, the
/// boundary discovery uses, so a successor another `hide connect` starts
/// between them is never ended or replaced by this stale request; the
/// replacement is a start of the daemon beside this program, not a discovery
/// that could replace a successor of another build.
fn restart(env: &Env, daemon: u32, started: u64) -> Result<(), String> {
    restart_under_lock(&env.state_dir, daemon, started, &|state| {
        stop_daemon(&env.state_dir, state)?;
        let spawned_at = unix_ms();
        let mut child = spawn_daemon(env, false)?;
        let healthy = wait_healthy(env, &mut child, spawned_at);
        // The daemon outlives this command; nothing waits for it.
        std::mem::forget(child);
        healthy.map(|_| ()).map_err(|error| error.detail())
    })
}

fn restart_under_lock(
    state_dir: &Path,
    daemon: u32,
    started: u64,
    replace: &dyn Fn(&DaemonState) -> Result<(), String>,
) -> Result<(), String> {
    let _serialized = state_file::lock_connect(state_dir)
        .map_err(|error| format!("the connect lock: {error}"))?;
    match daemon_to_restart(state_dir, daemon, started)? {
        Some(state) => replace(&state),
        None => Ok(()),
    }
}

/// The state of the daemon `hide restart` may end: the one this folder names
/// now, when it is the process `daemon` started at `started`, and still that
/// process: a successor that took the pid has another start time.
fn daemon_to_restart(
    state_dir: &Path,
    daemon: u32,
    started: u64,
) -> Result<Option<DaemonState>, String> {
    Ok(state_file::read_state(state_dir)
        .map_err(|e| e.to_string())?
        .filter(|state| {
            state.pid == daemon && state.pid_started == Some(started) && still_the_daemon(state)
        }))
}

const STOP_USAGE: &str = "usage: hide stop [--bots]
A bot at work goes on without Hide, and the next Hide shows what it did; --bots ends its work too.";

/// Stops the daemon of `state_dir`, and with `bots` the bots at work it
/// leaves in their rooms (docs/adr/0073), as before Hide is removed.
fn stop(home: &Path, state_dir: &Path, bots: bool) -> Result<(), String> {
    // First, so a login item does not start the core again (PRD
    // device-connect-iroh D-41); `hide connect` puts it back.
    crate::login_item::release(state_dir)?;
    match state_file::read_state(state_dir).map_err(|e| e.to_string())? {
        Some(state) if still_the_daemon(&state) => {
            stop_daemon(state_dir, &state)?;
            println!("Stopped Hide (pid {}).", state.pid);
        }
        Some(state) => {
            stop_daemon(state_dir, &state)?;
            println!("Hide is not running.");
        }
        None => println!("Hide is not running."),
    }
    if bots {
        let rooms = hide_kit::panes::rooms::Rooms::open(home, state_dir, |_| {})?;
        let (mut ended, mut left) = (0, Vec::new());
        for found in rooms.find()? {
            match rooms.end(&found.record.room) {
                Ok(_) => ended += usize::from(found.lives),
                Err(error) => left.push(error),
            }
        }
        println!("Ended the work of {ended} bot(s).");
        if !left.is_empty() {
            return Err(format!(
                "{} bot(s) could not be ended: {}",
                left.len(),
                left.join("; ")
            ));
        }
    }
    Ok(())
}

/// `hide stop` for a terminal opened as administrator, naming this program:
/// Hide puts no folder of its own on a Windows account's `Path`. Through
/// `cmd /c`, which PowerShell and cmd read alike with a space in the path.
fn end_administrators_daemon() -> String {
    std::env::current_exe().map_or_else(
        |_| "hide stop".to_owned(),
        |hide| format!("cmd /c \"{}\" stop", hide.display()),
    )
}

/// What a `hide` that does not run as administrator says of a daemon that
/// does, and how that one ends.
fn administrators_daemon(pid: u32) -> String {
    format!(
        "Hide is still running as administrator (pid {pid}). Run this in a terminal opened as administrator, or wait for it to end by itself:\n{}",
        end_administrators_daemon()
    )
}

/// The daemon of `state_dir`, when it runs as administrator while this
/// process does not and still answers as the one the state names. Windows
/// may refuse this process that daemon's start, so its `/health` tells it
/// from one that ended without clearing its state.
fn live_administrators_daemon(state_dir: &Path) -> Option<DaemonState> {
    state_file::read_state(state_dir)
        .ok()
        .flatten()
        .filter(|state| state.is_an_administrators() && health_of(state, HEALTH_REQUEST).is_ok())
}

/// Whether `state`'s pid is still the daemon that recorded it. A pid another
/// process has reused (another account's, or a later daemon's) is not: it
/// reads as gone and is never signalled. A state with no recorded start comes
/// from an earlier build and is judged by liveness alone. A daemon that has
/// ended but that its starter has not reaped yet is gone too, although Linux
/// still lists its start time.
fn still_the_daemon(state: &DaemonState) -> bool {
    match state.pid_started {
        Some(_) => state.is_proven_running(),
        None => process::is_alive(state.pid),
    }
}

/// Ends the daemon `state` names: asks it to stop and gives its graceful stop,
/// which ends its AI requests and provider processes and writes what its core
/// has not saved yet, five seconds, then ends it. An error when it is still
/// alive after that, and at once for one that runs as administrator while
/// this process does not.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
pub(crate) fn stop_daemon(state_dir: &Path, state: &DaemonState) -> Result<(), String> {
    if let Some(running) = live_administrators_daemon(state_dir) {
        return Err(administrators_daemon(running.pid));
    }
    // A pid that is gone, or is another process now, has nothing to stop:
    // only the state is cleared.
    if !still_the_daemon(state) {
        state_file::forget_daemon(state_dir, state.pid);
        return Ok(());
    }
    // A damaged state's pid names no daemon (the platform layer refuses it),
    // so the state is only cleared.
    let asked = ask_to_stop(state);
    if asked.is_err_and(|error| error.kind() == io::ErrorKind::InvalidInput) {
        state_file::forget_daemon(state_dir, state.pid);
        return Ok(());
    }
    for _ in 0..50 {
        if !still_the_daemon(state) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if still_the_daemon(state) {
        // The daemon leads its own group, so its provider processes go too.
        // On Windows its jobs end those with it, and its tree holds the pane
        // holders, which outlive it.
        #[cfg(unix)]
        let _ = process::kill_tree(state.pid);
        #[cfg(windows)]
        let _ = process::terminate(state.pid);
        for _ in 0..20 {
            if !still_the_daemon(state) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    if still_the_daemon(state) {
        return Err(format!(
            "the running hided (pid {}) did not stop",
            state.pid
        ));
    }
    // Only the state of the daemon stopped here: another connect may have
    // started its own since, and its state and lock stay.
    state_file::forget_daemon(state_dir, state.pid);
    Ok(())
}

/// Asks the daemon `state` names to stop: SIGTERM, or on Windows, which has no
/// signal to send, its `/stop`. One that does not take the question there (an
/// earlier build's, or one that hangs) is ended at once.
fn ask_to_stop(state: &DaemonState) -> io::Result<()> {
    if cfg!(windows) && ask_daemon(state, "/stop").is_ok() {
        return Ok(());
    }
    process::terminate(state.pid)
}

/// Runs the `hided` beside this CLI in this process's stead and ends with its
/// exit code. The daemon never runs inside the CLI: calling it here would link
/// all of it into `hide` a second time, which made `hide` as large as `hided`
/// and the slowest step of a release build (docs/build/build-output.md, The
/// release profile).
fn serve(env: &Env, keep_alive: bool) -> Result<(), String> {
    let command = daemon_command(env, keep_alive || env.keep_alive)?;
    let code = hide_platform::process::stand_in(command)
        .map_err(|error| format!("hided could not start: {error}"))?;
    std::process::exit(code)
}

fn dev(mut env: Env) -> Result<(), String> {
    env.keep_alive = true;
    if env.vite_origin.is_none() {
        env.vite_origin = Some("http://127.0.0.1:5173".into());
    }
    if env.bind.port() == 0 {
        env.bind = "127.0.0.1:9876".parse().expect("loopback");
    }
    println!(
        "HIDED_ORIGIN=http://127.0.0.1:{}  Vite origin {}",
        env.bind.port(),
        env.vite_origin.as_deref().unwrap_or("")
    );
    serve(&env, true)
}

/// The `hided` beside this CLI's real file (`hided.exe` on Windows). A CLI
/// reached through a symlink (a desktop host's `HIDE_CLI_PATH`, a PATH entry)
/// resolves to the build it names; there is no other daemon to run, and
/// running this CLI in its place would start one more CLI per attempt, each
/// starting the next.
fn daemon_binary() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe()
        .and_then(|path| hide_platform::fs::identity::canonical(&path))
        .map_err(|error| error.to_string())?;
    exe.parent()
        .map(|dir| dir.join(format!("hided{}", std::env::consts::EXE_SUFFIX)))
        .filter(|path| path.is_file())
        .ok_or_else(|| format!("no hided beside {}", exe.display()))
}

/// The `hided` beside this CLI, told what this CLI decided; it reads the rest
/// of its configuration from the environment it inherits. The state folder is
/// told whole: one named from this command's folder would be another from the
/// daemon's ([`spawn_daemon`]).
fn daemon_command(env: &Env, keep_alive: bool) -> Result<Command, String> {
    let state_dir = std::path::absolute(&env.state_dir)
        .map_err(|error| format!("the state folder {}: {error}", env.state_dir.display()))?;
    let mut command = Command::new(daemon_binary()?);
    command.env("HIDE_STATE_DIR", state_dir);
    if env.bind.port() != 0 {
        command.env("HIDE_PORT", env.bind.port().to_string());
    }
    if keep_alive {
        command.env("HIDE_KEEP_ALIVE", "1");
    }
    if let Some(origin) = &env.vite_origin {
        command.env("HIDE_VITE_ORIGIN", origin);
    }
    Ok(command)
}

/// The daemon in the background, working in its state folder: it outlives this
/// command, and Windows renames and removes no folder a process works in, which
/// the one `hide .` was typed in would be. The caller holds that folder's
/// connect lock, so it is there.
fn spawn_daemon(env: &Env, keep_alive: bool) -> Result<std::process::Child, String> {
    let mut command = daemon_command(env, keep_alive)?;
    command.current_dir(&env.state_dir);
    spawn_owned(&mut command).map_err(|error| error.to_string())
}

/// How long `hide connect` waits, on the wall clock, for the daemon it
/// started to show progress: to answer `/health`, or to report on
/// `/starting` a step of its start past the last one seen. A start that
/// moves is waited for step by step, and one that stands still this long is
/// refused; the error names this same bound and the step it stood in.
const HEALTHY_WITHIN: Duration = Duration::from_secs(10);

/// The longest one `/health` request may take.
const HEALTH_REQUEST: Duration = Duration::from_secs(1);

/// The pause between two looks at a daemon that has not answered yet.
const HEALTH_PAUSE: Duration = Duration::from_millis(100);

/// Waits for the daemon `hide connect` started while it makes progress. One
/// that exits first ends the wait at once, with the reason it logged when it
/// refused its state folder (PRD core-host-node B2), since its stderr goes
/// nowhere.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn wait_healthy(
    env: &Env,
    daemon: &mut std::process::Child,
    spawned_at: u64,
) -> Result<Healthy, ConnectError> {
    let pid = daemon.id();
    let waited = wait_started(
        HEALTHY_WITHIN,
        std::time::Instant::now,
        std::thread::sleep,
        || daemon.try_wait().ok().flatten(),
        |timeout| look(&env.state_dir, pid, timeout),
    );
    match waited {
        Ok(healthy) => Ok(healthy),
        Err(Waited::Timeout(detail)) => Err(ConnectError::NoResponse(detail)),
        Err(Waited::Exited(status)) => {
            let refusal = hide_core::diagnostics::newest_record(
                &env.state_dir.join("core-state.json"),
                |record| refused_by(record, pid, spawned_at),
            );
            Err(match refusal {
                Some(record) => ConnectError::StateRefused {
                    file: record["file"].as_str().unwrap_or_default().to_owned(),
                    detail: record["reason"].as_str().unwrap_or_default().to_owned(),
                },
                None => ConnectError::StartFailed(format!(
                    "hided exited with {status} before it answered"
                )),
            })
        }
    }
}

/// The refusal this start's daemon logged: its pid, written no earlier
/// than it was spawned, so a record an earlier daemon with a reused pid
/// left in the same Logs file is not read as this one's.
fn refused_by(record: &serde_json::Value, pid: u32, spawned_at: u64) -> bool {
    record["kind"] == "node_migration.refused"
        && record["pid"].as_u64() == Some(u64::from(pid))
        && record["at_unix_ms"]
            .as_u64()
            .is_some_and(|at| at >= spawned_at)
}

pub(crate) fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}

enum Waited {
    Timeout(String),
    Exited(std::process::ExitStatus),
}

/// What one look at a started daemon that is not healthy yet saw: what
/// stood in the way, and the step of its start it reported, if it did.
struct Unready {
    detail: String,
    start: Option<StartStep>,
}

/// A step of a daemon's start, as its seat's `/starting` reports it; the
/// last is the role mounted, after which `/health` answers.
#[derive(Clone, Debug, PartialEq)]
struct StartStep {
    step: u64,
    stage: String,
    mounted: bool,
}

/// One look, within `timeout`, at the daemon `pid` this connect started.
/// Its seat answers `/starting` at once, while `/health` waits for the
/// role to mount, so a start still under way is read from `/starting`
/// alone, and `/health` is asked once a role is mounted, or of a seat that
/// does not answer for `pid` (no state written yet).
fn look(state_dir: &Path, pid: u32, timeout: Duration) -> Result<Healthy, Unready> {
    let asked = std::time::Instant::now();
    let start = start_of(state_dir, pid, timeout);
    if let Some(unmounted) = start.as_ref().filter(|start| !start.mounted) {
        return Err(Unready {
            detail: format!("step {} ({}) of its start", unmounted.step, unmounted.stage),
            start,
        });
    }
    probe_daemon(state_dir, timeout.saturating_sub(asked.elapsed()))
        .map_err(|detail| Unready { detail, start })
}

/// Waits until `probe` answers, while the daemon makes progress: each look
/// that reports a later step of its start gives it `within` again, and
/// `within` with no new step ends the wait. A start passes a fixed number of
/// steps, so the wait stays bounded however slowly each one runs.
fn wait_started<T>(
    within: Duration,
    now: impl Fn() -> std::time::Instant,
    mut pause: impl FnMut(Duration),
    mut exited: impl FnMut() -> Option<std::process::ExitStatus>,
    mut probe: impl FnMut(Duration) -> Result<T, Unready>,
) -> Result<T, Waited> {
    let mut deadline = now() + within;
    let mut reached: Option<u64> = None;
    loop {
        let left = deadline.saturating_duration_since(now());
        let seen = match probe(left.min(HEALTH_REQUEST)) {
            Ok(state) => return Ok(state),
            Err(seen) => seen,
        };
        if let Some(status) = exited() {
            return Err(Waited::Exited(status));
        }
        if let Some(step) = seen.start.map(|start| start.step)
            && reached.is_none_or(|reached| step > reached)
        {
            reached = Some(step);
            deadline = now() + within;
        }
        let left = deadline.saturating_duration_since(now());
        if left.is_zero() {
            let detail = &seen.detail;
            return Err(Waited::Timeout(if reached.is_some() {
                format!("hided made no progress for {within:?}; last waited on {detail}")
            } else {
                format!("hided did not become healthy within {within:?}; last waited on {detail}")
            }));
        }
        pause(left.min(HEALTH_PAUSE));
    }
}

/// The step the start of daemon `pid` has reached, as its seat answers
/// `/starting` within `timeout`; none when the state names another daemon or
/// the seat does not answer for `pid`.
fn start_of(state_dir: &Path, pid: u32, timeout: Duration) -> Option<StartStep> {
    let state = state_file::read_state(state_dir).ok()??;
    if state.pid != pid {
        return None;
    }
    let answer = loopback_json(state.port, "/starting", timeout).ok()?;
    if answer["pid"].as_u64() != Some(u64::from(pid)) {
        return None;
    }
    Some(StartStep {
        step: answer["step"].as_u64()?,
        stage: answer["stage"].as_str()?.to_owned(),
        mounted: answer["mounted"].as_bool()?,
    })
}

/// Looks at the started daemon until it answers, `exited` reports it gone,
/// or `within` has passed on `now`'s clock. No request may outlast the time
/// left, so the wait ends at the bound it names, and the error says what was
/// last seen, so a slow start names its stage.
#[cfg(test)]
fn wait_healthy_within<T>(
    within: Duration,
    now: impl Fn() -> std::time::Instant,
    pause: impl FnMut(Duration),
    exited: impl FnMut() -> Option<std::process::ExitStatus>,
    probe: impl FnMut(Duration) -> Result<T, Unready>,
) -> Result<T, String> {
    wait_started(within, now, pause, exited, probe).map_err(|waited| match waited {
        Waited::Timeout(detail) => detail,
        Waited::Exited(status) => format!("exited with {status}"),
    })
}

/// The live daemon of this state folder and what its `/health` answered.
/// The answer has to come from the process the state names: a pid reused
/// after a crash, with another daemon on the port, is a stale state that
/// `hide connect` must never signal.
fn healthy_daemon(env: &Env) -> Option<(DaemonState, serde_json::Value)> {
    healthy_daemon_in(&env.state_dir)
}

pub(crate) fn healthy_daemon_in(state_dir: &Path) -> Option<(DaemonState, serde_json::Value)> {
    probe_daemon(state_dir, HEALTH_REQUEST).ok()
}

/// The daemon `state_dir` names and its `/health`, asked within `timeout`,
/// or what stands in the way: no state yet, a daemon that runs as
/// administrator while this process does not, a pid that is not that daemon,
/// or a `/health` that failed or came from another process.
fn probe_daemon(
    state_dir: &Path,
    timeout: Duration,
) -> Result<(DaemonState, serde_json::Value), String> {
    let state = state_file::read_state(state_dir)
        .map_err(|error| format!("the daemon state, which could not be read: {error}"))?
        .ok_or_else(|| "the daemon to write its state".to_owned())?;
    if state.is_an_administrators() {
        return Err(administrators_daemon(state.pid));
    }
    if !still_the_daemon(&state) {
        return Err(format!(
            "pid {} the state names, which is not that daemon",
            state.pid
        ));
    }
    let health = health_of(&state, timeout)?;
    Ok((state, health))
}

/// The `/health` of the daemon `state` names, asked within `timeout`; an
/// answer for another pid is a failure.
fn health_of(state: &DaemonState, timeout: Duration) -> Result<serde_json::Value, String> {
    let health = health_json(state.port, timeout)
        .map_err(|error| format!("/health on port {}: {error}", state.port))?;
    let answered = health.get("pid").and_then(serde_json::Value::as_u64);
    if answered != Some(u64::from(state.pid)) {
        return Err(format!(
            "/health on port {}, which answered for pid {answered:?} rather than {}",
            state.port, state.pid
        ));
    }
    Ok(health)
}

/// The daemon's `/health`, asked in process: a forked `curl` exists only
/// where the system ships one at `/usr/bin/curl`, and Windows has none. The
/// request goes to this machine's loopback, so no proxy from the
/// environment may carry it, and a status other than 2xx is a failure.
fn health_json(port: u16, timeout: Duration) -> Result<serde_json::Value, String> {
    loopback_json(port, "/health", timeout)
}

/// The JSON a daemon on this machine's `port` answers at `path`.
fn loopback_json(port: u16, path: &str, timeout: Duration) -> Result<serde_json::Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .proxy(None)
        .build()
        .into();
    let body = agent
        .get(&format!("http://127.0.0.1:{port}{path}"))
        .call()
        .map_err(|error| error.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&body).map_err(|error| error.to_string())
}

/// Opens the shell in this machine's default browser, as bare `hide` does
/// on every system.
fn open_browser(state: &DaemonState, health: &serde_json::Value) -> Result<(), String> {
    let url = daemon_url(state, health)?;
    hide_node::opener::hand_to_system(std::ffi::OsStr::new(&url))
        .map_err(|error| format!("the browser could not be opened: {error}"))?;
    println!("{url}");
    Ok(())
}

#[cfg(test)]
#[path = "cli_forms_tests.rs"]
mod forms_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// What `hide browser open` tells the caller about driving the page it
    /// opened when discovery handed no capability URLs: the page commands
    /// for a window on another machine, hided's own reason and step for a
    /// refused caller, and a connect once the window is back when none is
    /// attached or it does not answer.
    #[test]
    fn an_opened_page_s_control_says_why_and_what_drives_it() {
        let refused = |(reason, next_action): (&str, &str)| serde_json::json!({"ok": false, "reason": reason, "next_action": next_action});
        let control = |reason: &str, next_action: &str| serde_json::json!({"state": "unavailable", "reason": reason, "next_action": next_action});

        // The window is on another machine: the page commands drive it.
        assert_eq!(
            open_control(
                "v1",
                &refused((
                    "browser_control_elsewhere",
                    "Use hide browser page commands, which reach that window through Hide"
                ))
            ),
            control(
                "browser_control_elsewhere",
                "Run hide browser snapshot v1 and the other page commands"
            )
        );
        // A refused caller hears hided's reason and next step unchanged.
        for refusal in [
            crate::browser_control::FILE_PAGE_PANE_ONLY,
            crate::browser_control::OUTSIDE_PAGE_NOT_OPENED,
            crate::browser_control::FILE_PAGE_ELSEWHERE,
            (
                "browser_control_ambiguous",
                "Keep one desktop window attached to this daemon and retry",
            ),
        ] {
            assert_eq!(
                open_control("v1", &refused(refusal)),
                control(refusal.0, refusal.1)
            );
        }
        // No desktop window here, or one that does not answer for the page
        // it made: connect once it is back, never open again.
        for refusal in [
            ("browser_unsupported", "Open the Hide desktop app and retry"),
            (
                "browser_control_unavailable",
                "Reconnect the Hide desktop app and retry",
            ),
        ] {
            assert_eq!(
                open_control("v1", &refused(refusal)),
                control(
                    refusal.0,
                    "Run hide browser connect --display v1 after the desktop window reconnects"
                )
            );
        }
        // A refusal that names no step still gets one.
        assert_eq!(
            open_control(
                "v1",
                &serde_json::json!({"ok": false, "reason": "browser_control_busy"})
            ),
            control(
                "browser_control_busy",
                "Run hide browser connect --display v1"
            )
        );
    }

    /// A page Hide Bot's agent opened is the operator's: its answer says no
    /// agent drives it, and a pane's open is left to ask for its control.
    #[test]
    fn a_page_hide_bot_opened_is_answered_as_the_operators_to_read() {
        let answer = |workspace_id: &str| {
            serde_json::json!({"ok": true, "request_id": "r1", "result": {
                "context": {"device_id": "local", "workspace_id": workspace_id, "checkout_id": workspace_id, "checkout_path": ""},
                "request_id": "r1", "changed": true, "view_id": "v1", "load": 3,
            }})
        };
        let mut desk = answer("hide:desk");
        assert!(desk_page_answer(&mut desk, false));
        assert_eq!(
            desk["result"]["browser_control"],
            serde_json::json!({"state": "unavailable", "reason": "desk_page_operator_only", "next_action": "The page is on Hide Bot's desk for the operator to read; no agent drives it"})
        );
        assert_eq!(
            (
                desk["result"]["view_id"].as_str(),
                desk["result"]["load"].as_u64()
            ),
            (Some("v1"), Some(3))
        );
        // A --wait is not read there, and the answer says so.
        let mut waited = answer("hide:desk");
        assert!(desk_page_answer(&mut waited, true));
        assert!(
            waited["result"]["browser_control"]["next_action"]
                .as_str()
                .is_some_and(|step| step.ends_with("so --wait was not read"))
        );
        let mut pane = answer("workspace:a");
        assert!(!desk_page_answer(&mut pane, true));
        assert_eq!(pane, answer("workspace:a"));
    }

    /// The address is decided from the health the daemon answered when it
    /// was found: a daemon that does not answer a second request still gets
    /// its own, and a node id the filter refuses gets none.
    #[test]
    fn a_daemon_s_address_comes_from_the_health_it_answered() {
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let state = DaemonState {
            pid: 1,
            port,
            token: "t".to_owned(),
            started_at: String::new(),
            pid_started: None,
            administrator: false,
        };
        let core = serde_json::json!({"role": "core"});
        assert_eq!(
            daemon_url(&state, &core).unwrap(),
            format!("http://127.0.0.1:{port}/#token=t"),
            "no second request decides the address"
        );
        let node = serde_json::json!({"role": "node", "node": "mac-1"});
        assert_eq!(
            daemon_url(&state, &node).unwrap(),
            format!("http://127.0.0.1:{port}/#token=t&node=mac-1")
        );
        let refused = daemon_url(
            &state,
            &serde_json::json!({"role": "node", "node": "mac 1&x=y"}),
        )
        .expect_err("a node id the filter refuses");
        assert!(refused.contains("does not take"), "{refused}");
    }

    #[test]
    fn a_refusal_is_read_only_from_the_daemon_this_start_spawned() {
        let record = |pid: u32, at: u64| serde_json::json!({"kind": "node_migration.refused", "pid": pid, "at_unix_ms": at, "file": "/s/node.json"});
        assert!(refused_by(&record(42, 1_000), 42, 1_000));
        // Another daemon's, or one an earlier daemon with the same pid left.
        assert!(!refused_by(&record(43, 1_000), 42, 1_000));
        assert!(!refused_by(&record(42, 999), 42, 1_000));
        assert!(!refused_by(
            &serde_json::json!({"kind": "node_migration.refused", "pid": 42}),
            42,
            0
        ));
    }

    fn recorded(pid: u32, pid_started: Option<u64>) -> DaemonState {
        DaemonState {
            pid,
            port: 7001,
            token: "abc".into(),
            started_at: "now".into(),
            pid_started,
            administrator: false,
        }
    }

    #[test]
    fn a_pid_reused_by_another_process_reads_as_gone_and_is_not_signalled() {
        // A live process stands in for the stranger that now holds the pid:
        // the state recorded a different start for it.
        let mut stranger = Command::new("sleep").arg("30").spawn().unwrap();
        let real_start = process::start_time(stranger.id()).unwrap();
        let replaced = recorded(stranger.id(), Some(real_start.wrapping_add(1)));
        assert!(!still_the_daemon(&replaced));

        let dir = tempfile::tempdir().unwrap();
        state_file::write_state(dir.path(), &replaced).unwrap();
        stop_daemon(dir.path(), &replaced).unwrap();
        assert!(
            stranger.try_wait().unwrap().is_none(),
            "the process that reused the pid was signalled"
        );
        assert!(
            state_file::read_state(dir.path()).unwrap().is_none(),
            "the stale state is cleared"
        );

        // The same process under the start the state recorded is the daemon.
        assert!(still_the_daemon(&recorded(stranger.id(), Some(real_start))));
        let _ = stranger.kill();
        let _ = stranger.wait();
    }

    #[cfg(unix)]
    #[test]
    fn a_legacy_daemon_that_recorded_its_start_is_proven_without_an_answer() {
        let me = std::process::id();
        let start = process::start_time(me).unwrap();
        let unasked = |_: &DaemonState| -> bool { panic!("a recorded start needs no answer") };
        assert!(
            proven_daemon(recorded(me, Some(start)), unasked).is_some(),
            "a daemon too busy to answer /health is still the daemon its start names"
        );
        assert!(
            proven_daemon(recorded(me, Some(start.wrapping_add(1))), unasked).is_none(),
            "a pid another process reused is not the daemon"
        );
        // A state from before v0.3.0 recorded no start: only an answer proves it.
        assert!(proven_daemon(recorded(me, None), |_| true).is_some());
        assert!(proven_daemon(recorded(me, None), |_| false).is_none());
    }

    #[test]
    fn a_daemon_that_never_answers_ends_the_wait_at_its_bound_and_names_what_it_waited_on() {
        let start = std::time::Instant::now();
        let clock = std::cell::Cell::new(start);
        let asked = std::cell::RefCell::new(Vec::new());
        let error = wait_healthy_within::<()>(
            HEALTHY_WITHIN,
            || clock.get(),
            |pause| clock.set(clock.get() + pause),
            || None,
            // A `/health` that times out takes all the time it is given.
            |timeout| {
                let left = (start + HEALTHY_WITHIN).saturating_duration_since(clock.get());
                asked.borrow_mut().push((timeout, left));
                clock.set(clock.get() + timeout);
                Err(Unready {
                    detail: "/health on port 7001: timed out".to_owned(),
                    start: None,
                })
            },
        )
        .unwrap_err();
        assert_eq!(
            clock.get() - start,
            HEALTHY_WITHIN,
            "the wait ends at the bound it names"
        );
        assert!(
            asked
                .borrow()
                .iter()
                .all(|(timeout, left)| timeout <= left && *timeout <= HEALTH_REQUEST),
            "no request outlasts the time left: {:?}",
            asked.borrow()
        );
        assert_eq!(
            error,
            "hided did not become healthy within 10s; last waited on /health on port 7001: timed out"
        );
    }

    /// A start that reports a later step every few seconds, as a first
    /// start on a cold machine does, slower in all than the bound: it is
    /// waited for, since each step it reports is progress.
    #[test]
    fn a_start_that_moves_is_waited_for_past_the_bound() {
        let start = std::time::Instant::now();
        let clock = std::cell::Cell::new(start);
        let step_every = Duration::from_secs(6);
        let answered = wait_healthy_within(
            HEALTHY_WITHIN,
            || clock.get(),
            |pause| clock.set(clock.get() + pause),
            || None,
            |timeout| {
                clock.set(clock.get() + timeout);
                let step = (clock.get() - start).as_secs() / step_every.as_secs();
                if step >= 5 {
                    return Ok(step);
                }
                Err(Unready {
                    detail: format!("step {step} of its start"),
                    start: Some(StartStep {
                        step,
                        stage: format!("stage {step}"),
                        mounted: false,
                    }),
                })
            },
        )
        .expect("a start that moves is waited for");
        assert_eq!(answered, 5);
        assert!(clock.get() - start > HEALTHY_WITHIN * 2);
    }

    /// A start that stands in one step is refused once it has stood there
    /// for the bound, and the error names the step.
    #[test]
    fn a_start_that_stands_still_is_refused_at_the_bound_naming_its_step() {
        let start = std::time::Instant::now();
        let clock = std::cell::Cell::new(start);
        let stuck_from = Duration::from_secs(4);
        let error = wait_healthy_within(
            HEALTHY_WITHIN,
            || clock.get(),
            |pause| clock.set(clock.get() + pause),
            || None,
            |timeout| -> Result<(), Unready> {
                clock.set(clock.get() + timeout);
                let step = if clock.get() - start < stuck_from {
                    1
                } else {
                    3
                };
                Err(Unready {
                    detail: format!("step {step} (core.owner) of its start"),
                    start: Some(StartStep {
                        step,
                        stage: "core.owner".to_owned(),
                        mounted: false,
                    }),
                })
            },
        )
        .unwrap_err();
        let stood = clock.get() - start;
        assert!(
            stood >= stuck_from + HEALTHY_WITHIN
                && stood <= stuck_from + HEALTHY_WITHIN + HEALTH_REQUEST,
            "refused after {stood:?}"
        );
        assert_eq!(
            error,
            "hided made no progress for 10s; last waited on step 3 (core.owner) of its start"
        );
    }

    /// A daemon that refuses its state folder exits before it answers
    /// (PRD core-host-node B2): the look after its exit ends the wait, with
    /// no further pause and long before the health bound.
    #[test]
    fn a_daemon_that_exits_ends_the_wait_at_the_next_look() {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        let start = std::time::Instant::now();
        let clock = std::cell::Cell::new(start);
        let exits_at = start + Duration::from_millis(350);
        let refused = Duration::from_millis(5);
        let paused_after_exit = std::cell::Cell::new(false);
        let error = wait_healthy_within::<()>(
            HEALTHY_WITHIN,
            || clock.get(),
            |pause| {
                paused_after_exit.set(paused_after_exit.get() || clock.get() >= exits_at);
                clock.set(clock.get() + pause);
            },
            || (clock.get() >= exits_at).then(|| std::process::ExitStatus::from_raw(256)),
            // No state is written yet, so each look is answered at once.
            |_| {
                clock.set(clock.get() + refused);
                Err(Unready {
                    detail: "the daemon to write its state".to_owned(),
                    start: None,
                })
            },
        )
        .unwrap_err();
        assert!(error.starts_with("exited with"), "{error}");
        assert!(!paused_after_exit.get(), "the wait paused after the exit");
        let ended = clock.get() - start;
        assert!(
            ended <= Duration::from_millis(350) + HEALTH_PAUSE + refused,
            "ended {ended:?} after the start, not at the look after the exit"
        );
    }

    // The web e2e fixture runs `hide stop` on the daemon it started, and
    // cannot reap it while that runs.
    #[cfg(unix)]
    #[test]
    fn an_ended_daemon_its_starter_has_not_reaped_reads_as_stopped() {
        let mut ended = Command::new("sleep").arg("30").spawn().unwrap();
        let state = recorded(ended.id(), Some(process::start_time(ended.id()).unwrap()));
        let dir = tempfile::tempdir().unwrap();
        state_file::write_state(dir.path(), &state).unwrap();
        ended.kill().unwrap();
        stop_daemon(dir.path(), &state).unwrap();
        assert!(
            state_file::read_state(dir.path()).unwrap().is_none(),
            "the stopped daemon's state is cleared"
        );
        ended.wait().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_restart_ends_only_the_daemon_that_asked() {
        let mut daemon = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = daemon.id();
        let started = process::start_time(pid).unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert!(
            daemon_to_restart(dir.path(), pid, started)
                .unwrap()
                .is_none()
        );
        state_file::write_state(dir.path(), &recorded(pid, Some(started))).unwrap();
        assert!(
            daemon_to_restart(dir.path(), pid, started)
                .unwrap()
                .is_some()
        );
        // Another daemon took the folder.
        assert!(
            daemon_to_restart(dir.path(), pid + 1, started)
                .unwrap()
                .is_none()
        );
        // A successor took the pid: its state is valid, the request's start
        // is the one before it.
        assert!(
            daemon_to_restart(dir.path(), pid, started - 1)
                .unwrap()
                .is_none()
        );
        // The state names a start the process no longer has.
        state_file::write_state(dir.path(), &recorded(pid, Some(started + 1))).unwrap();
        assert!(
            daemon_to_restart(dir.path(), pid, started)
                .unwrap()
                .is_none()
        );
        daemon.kill().unwrap();
        daemon.wait().unwrap();
    }

    /// A successor that takes the folder while a restart waits for the
    /// connect lock is never replaced by it; the daemon that asked is.
    #[cfg(unix)]
    #[test]
    fn a_restart_waiting_for_the_lock_leaves_a_successor_alone() {
        let mut old = Command::new("sleep").arg("30").spawn().unwrap();
        let mut successor = Command::new("sleep").arg("30").spawn().unwrap();
        let started = process::start_time(old.id()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        state_file::write_state(dir.path(), &recorded(old.id(), Some(started))).unwrap();
        let replaced = std::sync::atomic::AtomicUsize::new(0);
        let lock = state_file::lock_connect(dir.path()).unwrap();
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| {
                restart_under_lock(dir.path(), old.id(), started, &|_| {
                    replaced.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Ok(())
                })
            });
            // The successor's connect wins the lock and records itself.
            let theirs = process::start_time(successor.id()).unwrap();
            state_file::write_state(dir.path(), &recorded(successor.id(), Some(theirs))).unwrap();
            drop(lock);
            waiting.join().unwrap().unwrap();
        });
        assert_eq!(replaced.load(std::sync::atomic::Ordering::SeqCst), 0);

        state_file::write_state(dir.path(), &recorded(old.id(), Some(started))).unwrap();
        restart_under_lock(dir.path(), old.id(), started, &|state| {
            assert_eq!(state.pid, old.id());
            replaced.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        })
        .unwrap();
        assert_eq!(replaced.load(std::sync::atomic::Ordering::SeqCst), 1);
        for child in [&mut old, &mut successor] {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }

    #[test]
    fn a_state_with_no_recorded_start_is_judged_by_liveness() {
        assert!(still_the_daemon(&recorded(std::process::id(), None)));
        assert!(!still_the_daemon(&recorded(0, None)));
    }

    /// B17: `hide import herdr` reads, `--yes` moves, and anything else is
    /// its usage; what it prints says what moves and what moving ends.
    #[test]
    fn import_herdr_says_what_moves_and_moves_only_with_yes() {
        let parse = |args: &[&str]| {
            parse_args(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            parse(&["hide", "import", "herdr"]).unwrap(),
            CommandKind::ImportHerdr { yes: false }
        );
        assert_eq!(
            parse(&["hide", "import", "herdr", "--yes"]).unwrap(),
            CommandKind::ImportHerdr { yes: true }
        );
        for wrong in [
            &["hide", "import"][..],
            &["hide", "import", "other-tool"][..],
        ] {
            assert_eq!(parse(wrong).unwrap_err(), IMPORT_USAGE, "{wrong:?}");
        }
        let offered = |kind: &str, running: bool| {
            serde_json::json!({
                "kind": kind, "stage": "offered", "workspaces": 2, "tabs": 3, "agents": 1,
                "waiting": 0, "herdr_running": running, "failure": null, "reason": null, "refused": [],
            })
        };
        assert_eq!(
            import_herdr_lines(
                &serde_json::json!({"offered": offered("move", true), "asked": false}),
                false
            ),
            [
                "Hide's Herdr is running 2 workspaces, 3 tabs and 1 agents.",
                "Moving stops it: the commands running in it end, and the agents reopen where their conversations left off.",
                "Run `hide import herdr --yes` to move them.",
            ]
        );
        assert_eq!(
            import_herdr_lines(
                &serde_json::json!({"offered": offered("import", true), "asked": true}),
                true
            ),
            [
                "The Herdr session holds 2 workspaces, 3 tabs and 1 agents.",
                "Importing leaves Herdr as it is.",
                "Herdr is running, so the conversations open in it open here as shells.",
                "Importing: Hide starts again with them.",
            ]
        );
        assert_eq!(
            import_herdr_lines(
                &serde_json::json!({"offered": {
                    "kind": "import", "stage": "offered", "workspaces": 0, "tabs": 0, "agents": 0,
                    "waiting": 2, "herdr_running": false, "failure": null, "reason": null, "refused": [],
                }, "asked": false}),
                false
            ),
            [
                "Herdr closed, so 2 conversations an earlier import left open in it can resume here.",
                "Run `hide import herdr --yes` to resume them.",
            ]
        );
        assert_eq!(
            import_herdr_lines(&serde_json::json!({"offered": null, "asked": false}), false),
            ["This machine has no Herdr session left to move into Hide."]
        );
    }

    #[test]
    fn spawn_alone_supports_subcommand_help_and_rejects_no_watch_before_delivery() {
        let parse = |args: &[&str]| {
            parse_args(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            parse(&["hide", "agent", "spawn", "--help"]).unwrap(),
            CommandKind::AgentSpawnHelp
        );
        for verb in ["register", "list", "show", "end"] {
            assert_eq!(
                parse(&["hide", "agent", verb, "--help"]).unwrap(),
                CommandKind::Usage(usage(crate::agent_cli::USAGE))
            );
        }
        // A command another parser reads answers with that parser's usage.
        for line in [
            &["hide", "agent", "profile", "--help"][..],
            &["hide", "agent", "profile", "add", "--help"],
        ] {
            assert_eq!(
                parse(line).unwrap(),
                CommandKind::Usage(usage(crate::profile_cli::USAGE))
            );
        }
        // `agent read` is the agent topic's, though the pane module reads it.
        assert_eq!(
            parse(&["hide", "agent", "read", "--help"]).unwrap(),
            CommandKind::Usage(usage(crate::agent_cli::USAGE))
        );
        assert!(
            parse(&["hide", "agent", "read"])
                .unwrap_err()
                .ends_with(&usage(crate::agent_cli::USAGE))
        );
        let error = parse(&["hide", "agent", "spawn", "--no-watch"]).unwrap_err();
        assert!(error.starts_with(
            "unknown flag for hide agent spawn: --no-watch\nusage:\n  hide agent register"
        ));
    }

    /// `hide guide` alone is the whole guide, `hide guide <topic>` the one
    /// section it names, and a topic no section is named by is refused with
    /// the list of topics.
    #[test]
    fn hide_guide_prints_the_whole_guide_or_one_topic() {
        let parse = |words: &[&str]| {
            let args: Vec<String> = ["hide", "guide"]
                .iter()
                .chain(words)
                .map(|word| (*word).to_owned())
                .collect();
            parse_args(&args)
        };
        assert_eq!(parse(&[]).unwrap(), CommandKind::Guide(None));
        assert_eq!(
            parse(&["letters"]).unwrap(),
            CommandKind::Guide(crate::guide::section("letters"))
        );
        assert!(
            crate::guide::section("letters")
                .unwrap()
                .starts_with("## Letters\n")
        );
        let refused = parse(&["nothing-like-it"]).unwrap_err();
        assert!(
            refused.contains("the topics are what-the-operator-asks,"),
            "{refused}"
        );
        assert_eq!(
            parse(&["letters", "agents"]).unwrap_err(),
            crate::guide::USAGE
        );
        assert_eq!(
            parse(&["--help"]).unwrap(),
            CommandKind::Usage(crate::guide::USAGE.to_owned())
        );
    }

    /// `hide bot --help` sends a bot to the guide's section on what each
    /// mode may do, and that section exists under the name it gives.
    #[test]
    fn bot_help_points_at_the_guides_bots_section() {
        let args = ["hide", "bot", "--help"].map(str::to_owned);
        let CommandKind::Usage(text) = parse_args(&args).unwrap() else {
            panic!("hide bot --help prints its usage");
        };
        // The topic's first word prints the same help.
        let old = ["hide", "access", "--help"].map(str::to_owned);
        assert_eq!(parse_args(&old), Ok(CommandKind::Usage(text.clone())));
        assert!(text.contains("hide bot request [--name <name>]"));
        assert!(text.contains("--from <name>"));
        assert!(text.contains("run hide directly"));
        assert!(text.contains("hide bot send <bot>"));
        assert!(text.ends_with(ACCESS_GUIDE_POINTER));
        assert!(ACCESS_GUIDE_POINTER.contains("hide guide bots"));
        assert!(crate::guide::topics().iter().any(|topic| topic == "bots"));
    }

    /// PRD external-connections B31, D-39: `hide connect` with any word
    /// after it is refused with its usage and never runs (the address it
    /// prints carries the window's token), and `hide connection` is no
    /// command.
    #[test]
    fn hide_connect_refuses_any_word_after_it_and_connection_is_no_command() {
        let parse =
            |line: &[&str]| parse_args(&line.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&["hide", "connect"]), Ok(CommandKind::Connect));
        for words in [
            &["connect", "request"][..],
            &["connect", "--json"],
            &["connect", "request", "--name", "x", "--full"],
        ] {
            let refused = parse(&[&["hide"][..], words].concat()).unwrap_err();
            assert!(refused.contains("usage: hide connect"), "{refused}");
            assert!(refused.contains(words[1]), "{refused}");
        }
        assert_eq!(
            parse(&["hide", "connection", "request"]),
            Err("unknown command: hide connection (run hide --help for the topics)".to_owned())
        );
    }

    /// Every command a person types answers `--help` with its own usage, a
    /// topic without its subcommand says so, and a wrong one says how to see
    /// the commands (the CLI copy audit).
    #[test]
    fn every_command_answers_help_and_says_what_is_wrong() {
        let parse = |args: &[&str]| {
            parse_args(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        for (args, lines) in [
            (&["hide", "ps", "--help"][..], usage(crate::ps_cli::USAGE)),
            (
                &["hide", "device", "-h"][..],
                usage(crate::device_cli::USAGE),
            ),
            (
                &["hide", "device", "add", "--help"][..],
                usage(crate::device_cli::USAGE),
            ),
            (
                &["hide", "letter", "send", "--help"][..],
                usage(crate::delivery_cli::LETTER_USAGE),
            ),
            (
                &["hide", "request", "send", "--help"][..],
                usage(crate::delivery_cli::LETTER_USAGE),
            ),
            (
                &["hide", "mission", "create", "--help"][..],
                command_usage("mission", None).unwrap(),
            ),
            (
                &["hide", "links", "--help"][..],
                format!("{}\n{LINKS_NOTE}", usage(LINKS_USAGE)),
            ),
            (
                &["hide", "status", "--help"][..],
                "usage: hide status [--json]".to_owned(),
            ),
        ] {
            assert_eq!(parse(args).unwrap(), CommandKind::Usage(lines), "{args:?}");
        }
        // A topic's `--help` is its commands, and its `help` verb its guide.
        for topic in ["mission", "task", "automation"] {
            let CommandKind::Usage(text) = parse(&["hide", topic, "--help"]).unwrap() else {
                panic!("hide {topic} --help prints its usage");
            };
            assert!(text.ends_with(&format!("hide {topic} help.")), "{text}");
        }
        assert_eq!(
            parse(&["hide", "mission", "help"]).unwrap(),
            CommandKind::Mission(crate::mission_cli::MissionCli::Help(
                crate::mission_help::INDEX
            ))
        );
        assert!(matches!(
            parse(&["hide", "mission", "help", "worker"]).unwrap(),
            CommandKind::Mission(crate::mission_cli::MissionCli::Help(page)) if page.contains("## 9.")
        ));
        assert!(parse(&["hide", "mission", "help", "unknown"]).is_err());
        assert_eq!(
            parse(&["hide", "device"]).unwrap_err(),
            format!(
                "hide device needs a subcommand\n{}",
                usage(crate::device_cli::USAGE)
            )
        );
        assert!(
            parse(&["hide", "device", "rename-all"])
                .unwrap_err()
                .starts_with("unknown command: hide device rename-all\nusage:\n  hide device list")
        );
        assert_eq!(
            parse(&["hide", "--foo"]).unwrap_err(),
            "unknown command: hide --foo (run hide --help for the topics)"
        );
        assert_eq!(
            parse(&["hide", "foo", "bar"]).unwrap_err(),
            "unknown command: hide foo (run hide --help for the topics)"
        );
        assert_eq!(
            parse(&["hide", "help", "extra"]).unwrap_err(),
            "unknown topic: hide help extra (run hide --help for the topics)"
        );
        assert!(
            parse(&["hide", "ps", "--every"])
                .unwrap_err()
                .starts_with("unknown flag for hide ps: --every\nusage:\n  hide ps")
        );
    }

    fn hide_args(words: &[&str]) -> Vec<String> {
        std::iter::once("hide")
            .chain(words.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    /// `hide --help` is one screen of 80 columns and 40 lines: the topics
    /// by group, each once, and no command's syntax (`hided/AGENTS.md`,
    /// Help).
    #[test]
    fn the_first_screen_is_the_topics_by_group_on_one_screen() {
        let screen = help_text();
        assert!(screen.lines().count() <= 40, "{screen}");
        assert!(
            screen.lines().all(|line| line.chars().count() <= 80),
            "{screen}"
        );
        for words in [&["--help"][..], &["help"], &["-h"]] {
            assert_eq!(parse_args(&hide_args(words)).unwrap(), CommandKind::Help);
        }
        // A row is its group's name on the group's first row, the topic's
        // word, then what it is for.
        let rows: Vec<&str> = screen
            .strip_prefix(SCREEN_TOP)
            .and_then(|rest| rest.strip_suffix(SCREEN_END))
            .expect("the topics stand between the screen's first and last lines")
            .lines()
            .map(|line| line[11..].split_whitespace().next().unwrap_or_default())
            .collect();
        let mut groups: Vec<&str> = Vec::new();
        for topic in TOPICS {
            match topic.shown {
                Shown::Row(group, line) => {
                    assert_eq!(
                        rows.iter().filter(|word| **word == topic.word).count(),
                        1,
                        "hide {} is not on the first screen once:\n{screen}",
                        topic.word
                    );
                    assert!(screen.contains(line));
                    if groups.last() != Some(&group) {
                        assert!(!groups.contains(&group), "group {group} is split");
                        groups.push(group);
                    }
                }
                Shown::Around => assert!(
                    screen.contains(&format!("hide {}", topic.word))
                        || screen.contains(&format!("hide [{}]", topic.word)),
                    "hide {} is not named on the first screen",
                    topic.word
                ),
                Shown::Off(why) => {
                    assert!(!why.is_empty());
                    assert!(
                        !rows.contains(&topic.word),
                        "{} is off the screen",
                        topic.word
                    );
                }
            }
        }
        // No command syntax past `hide [open] [<path>]`: the one option on
        // it is `--help`, and every row is a topic's.
        assert_eq!(
            screen.matches("--").count(),
            screen.matches("--help").count()
        );
        assert_eq!(
            rows.len(),
            TOPICS
                .iter()
                .filter(|topic| matches!(topic.shown, Shown::Row(..)))
                .count()
        );
        assert!(!screen.contains("hide serve") && !screen.contains("hide connect"));
    }

    /// No two topics share a word (the contract table's topics are held to
    /// [`TOPICS`] by `every_topic_of_the_table_is_a_help_topic`).
    #[test]
    fn no_two_topics_share_a_word() {
        let mut words: Vec<&str> = TOPICS.iter().map(|topic| topic.word).collect();
        words.sort_unstable();
        words.dedup();
        assert_eq!(words.len(), TOPICS.len());
    }

    /// `hide <topic> --help` prints that topic's commands and no other
    /// topic's: every `hide` line of a topic's usage starts with its word.
    #[test]
    fn a_topics_help_names_only_its_own_commands() {
        for topic in TOPICS {
            let text = command_usage(topic.word, None).unwrap();
            for line in text.lines() {
                let line = line.trim().trim_start_matches("usage: ");
                let Some(rest) = line.strip_prefix("hide ") else {
                    continue;
                };
                let word = rest.split_whitespace().next().unwrap_or_default();
                assert_eq!(
                    word.trim_matches(['[', ']']),
                    topic.word,
                    "hide {} --help shows another topic's line: {line}",
                    topic.word
                );
            }
        }
        // The three letter topics were one text.
        for (topic, other) in [
            ("letter", "hide inbox"),
            ("inbox", "hide watch"),
            ("watch", "hide letter"),
        ] {
            assert!(
                !command_usage(topic, None).unwrap().contains(other),
                "{topic}"
            );
        }
        assert!(!command_usage("pane", None).unwrap().contains("hide agent"));
        assert!(
            command_usage("agent", None)
                .unwrap()
                .contains("hide agent read <agent>")
        );
        // The browser's page commands are named, not folded into `<command>`.
        let browser = command_usage("browser", None).unwrap();
        for verb in crate::browser_page::VERBS {
            assert!(
                browser
                    .split(|c: char| c == '|' || c.is_whitespace())
                    .any(|word| word == *verb),
                "hide browser --help does not name {verb}"
            );
        }
    }

    /// `hide help <topic>` prints exactly what `hide <topic> --help` does,
    /// for every topic and for `agent spawn`, whose `--help` is its guide;
    /// a retired topic word prints the help of the topic it is now, and a
    /// word that names no topic is refused with where the topics are.
    #[test]
    fn hide_help_topic_is_the_topics_help() {
        let parse = |words: &[&str]| parse_args(&hide_args(words));
        for topic in TOPICS {
            let help = parse(&["help", topic.word]).unwrap();
            assert_eq!(
                help,
                parse(&[topic.word, "--help"]).unwrap(),
                "{}",
                topic.word
            );
            assert!(
                matches!(help, CommandKind::Usage(_)),
                "hide help {}: {help:?}",
                topic.word
            );
        }
        assert_eq!(
            parse(&["help", "mission", "node"]).unwrap(),
            parse(&["mission", "node", "--help"]).unwrap()
        );
        assert_eq!(
            parse(&["help", "agent", "spawn"]).unwrap(),
            CommandKind::AgentSpawnHelp
        );
        assert_eq!(
            parse(&["help", "agent", "profile"]).unwrap(),
            parse(&["agent", "profile", "--help"]).unwrap()
        );
        for (old, now) in [
            ("request", "letter"),
            ("workspace", "checkout"),
            ("plan", "task"),
        ] {
            let help = parse(&[now, "--help"]).unwrap();
            assert_eq!(parse(&[old, "--help"]).unwrap(), help, "hide {old} --help");
            assert_eq!(parse(&["help", old]).unwrap(), help, "hide help {old}");
        }
        for unknown in [
            &["nothing-like-it"][..],
            &["connect"],
            &["serve"],
            &["./status"],
        ] {
            assert_eq!(
                parse(&[&["help"][..], unknown].concat()).unwrap_err(),
                format!(
                    "unknown topic: hide help {} (run hide --help for the topics)",
                    unknown.join(" ")
                )
            );
        }
    }

    #[test]
    fn parse_serve_keep_alive() {
        let args = ["hide", "serve", "--keep-alive"]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
        assert_eq!(
            parse_args(&args).unwrap(),
            CommandKind::Serve { keep_alive: true }
        );
    }

    #[test]
    fn parse_connect_and_status_json() {
        let parse = |line: &[&str]| {
            let args = line.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
            parse_args(&args).unwrap()
        };
        assert_eq!(parse(&["hide", "connect"]), CommandKind::Connect);
        assert_eq!(
            parse(&["hide", "restart", "--daemon", "4242", "--started", "77"]),
            CommandKind::Restart {
                daemon: 4242,
                started: 77
            }
        );
        assert!(parse_args(&["hide", "restart"].map(String::from)).is_err());
        assert_eq!(
            parse(&["hide", "status", "--json"]),
            CommandKind::Status { json: true }
        );
        assert_eq!(
            parse(&["hide", "status"]),
            CommandKind::Status { json: false }
        );
    }

    #[test]
    fn browser_connect_has_no_workspace_override() {
        let parse = |args: &[&str]| {
            parse_args(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            parse(&["hide", "browser", "connect"]).unwrap(),
            CommandKind::BrowserConnect { display_id: None }
        );
        assert_eq!(
            parse(&["hide", "browser", "connect", "--display", "browser-a"]).unwrap(),
            CommandKind::BrowserConnect {
                display_id: Some("browser-a".into())
            }
        );
        for args in [
            vec!["hide", "browser", "connect", "--display"],
            vec!["hide", "browser", "connect", "--workspace", "other"],
            vec![
                "hide",
                "browser",
                "connect",
                "--display",
                "browser-a",
                "--reveal",
            ],
        ] {
            assert!(parse(&args).is_err());
        }
    }

    /// `hide status` says Hide runs only while its listeners take
    /// connections; a stopped or failing pane bootstrap is named with what
    /// it refuses and what to do.
    #[test]
    fn status_says_what_a_listener_that_takes_no_connection_refuses() {
        let state = DaemonState {
            pid: 42,
            port: 7001,
            token: "abc".into(),
            started_at: "now".into(),
            pid_started: None,
            administrator: false,
        };
        let health = |pane: &str| {
            serde_json::json!({
                "clients": 1,
                "idle_remaining_secs": 30,
                "listeners": {"pane_bootstrap": pane, "node_attach": "accepting"},
            })
        };
        assert_eq!(
            status_text(&state, &health("accepting"), 0),
            "Hide is running  pid 42  port 7001  clients 1  idle 30s remaining"
        );
        assert_eq!(
            status_text(&state, &health("stopped"), 0),
            "Hide is not working  pid 42  port 7001  clients 1  idle 30s remaining\n  \
             pane commands and agent hooks are refused: restart Hide"
        );
        assert_eq!(
            status_text(&state, &health("failing"), 0),
            "Hide is not working  pid 42  port 7001  clients 1  idle 30s remaining\n  \
             pane commands and agent hooks are refused: Hide tries again; restart Hide if it stays"
        );
        // A daemon of a build before `listeners` is read as before.
        assert_eq!(
            status_text(&state, &serde_json::json!({}), 9),
            "Hide is running  pid 42  port 7001  clients 0  idle 9s remaining"
        );
    }

    #[test]
    fn attached_json_carries_the_token_url() {
        let state = DaemonState {
            pid: 42,
            port: 7001,
            token: "abc".into(),
            started_at: "now".into(),
            pid_started: None,
            administrator: false,
        };
        assert_eq!(
            attached_json(&state, &serde_json::json!({"role": "core"}), "ok").unwrap(),
            serde_json::json!({
                "ok": true,
                "url": "http://127.0.0.1:7001/#token=abc",
                "port": 7001,
                "pid": 42,
            })
        );
    }

    #[test]
    fn parse_browser_open() {
        let parse = |line: &[&str]| {
            let args = line.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
            parse_args(&args)
        };
        assert_eq!(
            parse(&["hide", "browser", "open", "index.html"]),
            Ok(CommandKind::BrowserOpen {
                target: "index.html".into(),
                wait: false,
                request_id: None,
                repo: None,
            })
        );
        // D-57: an outside caller names the project to open in.
        assert_eq!(
            parse(&["hide", "browser", "open", "hello.html", "--repo", "/films"]),
            Ok(CommandKind::BrowserOpen {
                target: "hello.html".into(),
                wait: false,
                request_id: None,
                repo: Some("/films".into()),
            })
        );
        // Open no longer takes --beside, and says how to run it again
        // (PRD unseen-agent-views B27).
        assert_eq!(
            parse(&["hide", "browser", "open", "--beside", "localhost:3000"]),
            Err(BESIDE_REMOVED.to_owned())
        );
        assert_eq!(
            parse(&[
                "hide",
                "browser",
                "open",
                "localhost:3000",
                "--wait",
                "--request-id",
                "1234567890000-abc",
            ]),
            Ok(CommandKind::BrowserOpen {
                target: "localhost:3000".into(),
                wait: true,
                request_id: Some("1234567890000-abc".into()),
                repo: None,
            })
        );
        for bad in [
            &["hide", "browser"][..],
            &["hide", "browser", "close", "a"],
            &["hide", "browser", "open"],
            &["hide", "browser", "open", "a", "b"],
            &["hide", "browser", "open", "a", "--pane"],
            &["hide", "browser", "open", "a", "--reveal"],
            &["hide", "browser", "open", "a", "--repo"],
            &["hide", "browser", "open", "a", "--repo", "--wait"],
            &[
                "hide", "browser", "open", "a", "--repo", "/x", "--repo", "/y",
            ],
            &[
                "hide", "browser", "open", "a", "--pane", "p1", "--pane", "p2",
            ],
        ] {
            assert!(
                parse(bad).is_err_and(|refusal| refusal.ends_with(&usage(&browser_usage()))),
                "{bad:?}: {:?}",
                parse(bad)
            );
        }
    }

    #[test]
    fn memory_reads_a_card_name_and_joins_words_and_text() {
        use hide_core::memory_command::MemoryCommand;
        let parse = |line: &[&str]| {
            parse_args(&line.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            parse(&["hide", "memory", "show", "m3"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Show {
                    number: 3,
                    bot: None
                },
                json: false
            })
        );
        // A Hide Bot seat is shown its bot's own cards as `<bot>:m<n>`.
        assert_eq!(
            parse(&["hide", "memory", "show", "b3:m13"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Show {
                    number: 13,
                    bot: Some("b3".into())
                },
                json: false
            })
        );
        assert_eq!(
            parse(&["hide", "memory", "search", "테스트", "nextest"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Search {
                    words: "테스트 nextest".into()
                },
                json: false
            })
        );
        assert_eq!(
            parse(&["hide", "memory", "add", "Lint runs before tests"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Add {
                    text: "Lint runs before tests".into()
                },
                json: false
            })
        );
        assert_eq!(
            parse(&["hide", "memory", "forget", "m5"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Forget { number: 5 },
                json: false
            })
        );
        assert_eq!(
            parse(&["hide", "memory", "undo", "m5"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Undo { number: 5 },
                json: false
            })
        );
        assert_eq!(
            parse(&["hide", "memory", "placed", "m5", "docs/TESTING.md"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Placed {
                    number: 5,
                    path: "docs/TESTING.md".into()
                },
                json: false
            })
        );
        assert_eq!(
            parse(&[
                "hide",
                "memory",
                "building",
                "m5",
                "feat/overview",
                "docs/UI_BEHAVIOR.md"
            ]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Building {
                    number: 5,
                    branch: "feat/overview".into(),
                    path: "docs/UI_BEHAVIOR.md".into()
                },
                json: false
            })
        );
        assert_eq!(
            parse(&[
                "hide", "memory", "unbuilt", "m5", "no", "branch", "builds", "it"
            ]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Unbuilt {
                    number: 5,
                    reason: "no branch builds it".into()
                },
                json: false
            })
        );
        assert_eq!(
            parse(&[
                "hide", "memory", "stale", "m5", "commits", "are", "English", "now"
            ]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Stale {
                    number: 5,
                    reason: "commits are English now".into()
                },
                json: false
            })
        );
        assert_eq!(
            parse(&["hide", "memory", "release", "m5"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Release { number: 5 },
                json: false
            })
        );
        assert_eq!(
            parse(&["hide", "memory", "recheck", "m5"]),
            Ok(CommandKind::Memory {
                command: MemoryCommand::Recheck { number: 5 },
                json: false
            })
        );
        for bad in [
            &["hide", "memory", "forget"][..],
            &["hide", "memory", "undo", "5x"],
            &["hide", "memory"],
            &["hide", "memory", "show", "m0"],
            &["hide", "memory", "show", "m1", "m2"],
            // A name that does not parse is never read as another card, and
            // only `show` reads a bot's card.
            &["hide", "memory", "show", "b3:"],
            &["hide", "memory", "show", "b-3:m1"],
            &["hide", "memory", "forget", "b3:m1"],
            &["hide", "memory", "stale", "b3:m1", "moved"],
            &["hide", "memory", "release", "b3:m1"],
            &["hide", "memory", "search"],
            &["hide", "memory", "add", " "],
            &["hide", "memory", "edit", "m1"],
            &["hide", "memory", "placed", "m1"],
            &["hide", "memory", "building", "m1", "feat/overview"],
            &["hide", "memory", "unbuilt", "m1"],
            &["hide", "memory", "stale", "m1"],
            &["hide", "memory", "release"],
            &["hide", "memory", "release", "m1", "m2"],
        ] {
            assert!(
                parse(bad).is_err_and(|refusal| refusal.ends_with(&usage(MEMORY_USAGE))),
                "{bad:?}: {:?}",
                parse(bad)
            );
        }
    }

    #[test]
    fn memory_answers_read_as_text_with_the_files_a_card_cites() {
        use hide_core::memory_command::MemoryCommand;
        let shown = memory_text(
            &MemoryCommand::Show {
                number: 3,
                bot: None,
            },
            &serde_json::json!({
                "card": "m3", "title": "Tests run with nextest", "kind": "rule",
                "state": "active", "body": "Run tests with nextest.",
                "sources": 2, "operator_sources": 1,
                "cited_paths": ["docs/TESTING.md"],
            }),
            &jiff::tz::TimeZone::UTC,
        );
        assert_eq!(
            shown,
            "m3 · rule · active · 2 sources, 1 from the operator\nTests run with nextest\n\nRun tests with nextest.\nFiles: docs/TESTING.md\n"
        );
        // Mission-163 fix ③: a card says when it was learned and changed.
        // 2026-12-10 09:00 and 2026-12-16 18:30, UTC.
        let dated = |learned: u64, updated: u64| {
            memory_text(
                &MemoryCommand::Show {
                    number: 1,
                    bot: Some("b1".into()),
                },
                &serde_json::json!({
                    "card": "b1:m1", "title": "Room", "kind": "rule", "state": "active",
                    "body": "502", "sources": 1, "operator_sources": 1,
                    "learned_at_unix_ms": learned, "updated_at_unix_ms": updated,
                }),
                &jiff::tz::TimeZone::UTC,
            )
        };
        assert!(
            dated(1_796_893_200_000, 1_797_445_800_000).starts_with(
                "b1:m1 · rule · active · 1 sources, 1 from the operator · learned 2026-12-10 09:00, updated 2026-12-16 18:30\n"
            )
        );
        assert!(dated(1_796_893_200_000, 1_796_893_200_000).starts_with(
            "b1:m1 · rule · active · 1 sources, 1 from the operator · learned 2026-12-10 09:00\n"
        ));
        // Where it was said, with the words Memory kept and the command
        // that opens them while the session is there.
        let said = memory_text(
            &MemoryCommand::Show {
                number: 4,
                bot: None,
            },
            &serde_json::json!({
                "card": "m4", "title": "Merge", "kind": "rule", "state": "active",
                "body": "Merge on green.", "sources": 5, "operator_sources": 4,
                "said_in": {"sessions": 3, "newest": [
                    {"agent": "claude", "session_id": "s-2", "at_unix_ms": 1_797_445_800_000_u64, "operator": true, "words": "Merge it when it is green.", "opens": true},
                    {"agent": "codex", "session_id": "s-1", "at_unix_ms": 1_796_893_200_000_u64, "operator": true, "words": "Only this one.", "opens": false},
                ]},
            }),
            &jiff::tz::TimeZone::UTC,
        );
        assert!(
            said.ends_with(
                "Merge on green.\nSaid in (2 of its 3 sessions):\n  2026-12-16 18:30 by the operator · hide session read s-2 --at 1797445800000\n    \"Merge it when it is green.\"\n  2026-12-10 09:00 by the operator\n    \"Only this one.\"\n"
            ),
            "{said}"
        );
        // An agent runtime deletes its old sessions, so a card can outlive
        // every conversation behind it.
        let gone = memory_text(
            &MemoryCommand::Show {
                number: 5,
                bot: None,
            },
            &serde_json::json!({
                "card": "m5", "title": "Old", "kind": "rule", "state": "active",
                "body": "Old rule.", "sources": 2, "operator_sources": 2,
                "said_in": {"sessions": 2, "newest": []},
            }),
            &jiff::tz::TimeZone::UTC,
        );
        assert!(
            gone.ends_with("Old rule.\nSaid in 2 sessions, none of which can be read here now.\n"),
            "{gone}"
        );
        let compared = memory_text(
            &MemoryCommand::Show {
                number: 9,
                bot: None,
            },
            &serde_json::json!({
                "card": "m9", "title": "Backlog follows one source", "kind": "decision",
                "state": "active", "body": "Missed work offers 백로그로.",
                "sources": 2, "operator_sources": 2,
                "document_comparison": {
                    "authority": "card_newer", "document": "docs/AI_PROVIDERS.md",
                    "document_text": "An explicit `이슈로` press drafts an issue.",
                    "document_at_unix_ms": 1, "operator_text": "좋아",
                    "operator_at_unix_ms": 2, "source_session": "s-1",
                },
            }),
            &jiff::tz::TimeZone::UTC,
        );
        assert_eq!(
            compared,
            "m9 · decision · active · 2 sources, 2 from the operator\nBacklog follows one source\n\nMissed work offers 백로그로.\nDocument comparison: the operator's words are newer than docs/AI_PROVIDERS.md.\nDocument says: An explicit `이슈로` press drafts an issue.\nOperator said (session s-1): 좋아\n"
        );
        let search = MemoryCommand::Search { words: "x".into() };
        assert_eq!(
            memory_text(
                &MemoryCommand::Skipped {
                    number: 6,
                    reason: "Guide unavailable".into()
                },
                &serde_json::json!({"card":"m6","outcome":"skipped"}),
                &jiff::tz::TimeZone::UTC
            ),
            "m6 goes back to Memory's questions with its reason. Other cards stay in the shared pull request; retry continues the same branch.\n"
        );
        assert_eq!(
            memory_text(
                &MemoryCommand::Building {
                    number: 6,
                    branch: "feat/overview".into(),
                    path: "docs/UI_BEHAVIOR.md".into()
                },
                &serde_json::json!({"card":"m6","outcome":"building","branch":"feat/overview","path":"docs/UI_BEHAVIOR.md"}),
                &jiff::tz::TimeZone::UTC
            ),
            "m6 goes into docs/UI_BEHAVIOR.md with the pull request of feat/overview; this attempt ends without one.\n"
        );
        assert_eq!(
            memory_text(
                &search,
                &serde_json::json!({"cards": []}),
                &jiff::tz::TimeZone::UTC
            ),
            "No card matches.\n"
        );
        let add = MemoryCommand::Add { text: "x".into() };
        assert_eq!(
            memory_text(
                &add,
                &serde_json::json!({"outcomes": [
                    {"outcome": "outranked", "card": "m1"},
                    {"outcome": "already_added", "card": "m2"},
                ]}),
                &jiff::tz::TimeZone::UTC
            ),
            "Not used: m1 is based on the operator's own words and stays in use; this text is kept in its history.\nAlready added as m2.\n"
        );
        assert_eq!(
            memory_text(
                &MemoryCommand::Forget { number: 5 },
                &serde_json::json!({"card": "m5", "outcome": "forgotten"}),
                &jiff::tz::TimeZone::UTC
            ),
            "Forgot m5. Undo: hide memory undo m5\n"
        );
        assert_eq!(
            memory_text(
                &MemoryCommand::Undo { number: 5 },
                &serde_json::json!({"card": "m5", "outcome": "removed"}),
                &jiff::tz::TimeZone::UTC
            ),
            "Removed m5.\n"
        );
        assert_eq!(
            memory_text(
                &MemoryCommand::Stale {
                    number: 5,
                    reason: "x".into()
                },
                &serde_json::json!({"card": "m5", "outcome": "held", "expires_at": "2026-10-24 09:00 UTC"}),
                &jiff::tz::TimeZone::UTC
            ),
            "Held m5: Hide stops giving it until this conversation is analyzed, at the latest 2026-10-24 09:00 UTC. Release: hide memory release m5\n"
        );
        let released = |caller: &str, report: &str| {
            memory_text(
                &MemoryCommand::Release { number: 5 },
                &serde_json::json!({"card": "m5", "outcome": "released", "caller": caller, "report": report}),
                &jiff::tz::TimeZone::UTC,
            )
        };
        assert_eq!(
            released("person", "given_back"),
            "Released m5; Hide hands it to agents again, and it may be reported stale once more.\n"
        );
        assert_eq!(
            released("agent", "spent"),
            "Released m5; Hide hands it to agents again. An agent released it, so this text is not reported stale again.\n"
        );
        assert!(
            released("checkout", "spent")
                .contains("a release run in a Hide shell pane with no agent gives the report back"),
            "a person at an outside terminal learns where a release gives the report back"
        );
        let shown = memory_text(
            &MemoryCommand::Show {
                number: 5,
                bot: None,
            },
            &serde_json::json!({
                "card": "m5", "kind": "rule", "state": "active", "sources": 1,
                "operator_sources": 1, "title": "Commits", "body": "Write commits in Korean",
                "hold": {"reason": "English now", "reported_at": "2026-10-17 09:00 UTC", "expires_at": "2026-10-24 09:00 UTC"},
            }),
            &jiff::tz::TimeZone::UTC,
        );
        assert!(
            shown.contains("Held: an agent reported it stale at 2026-10-17 09:00 UTC"),
            "{shown}"
        );
        assert!(
            shown.contains(
                "Reported because (the reporting agent's words, not checked): \"English now\""
            ),
            "{shown}"
        );
    }

    #[test]
    fn links_reads_one_target_and_has_no_write_command() {
        use hide_core::links::query::{LinksQuery, QueryTarget};
        let parse = |line: &[&str]| {
            parse_args(&line.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        // `#317` is GitHub's label, so a gitlab.com project, where `#317`
        // is an issue, holds no pull request by it; a bare number is any
        // host's, `!12` gitlab.com's, and an address names its repository.
        let pr = |number, host: Option<&str>, repository: Option<&str>| {
            Ok(CommandKind::Links(LinksQuery {
                target: QueryTarget::Pr {
                    number,
                    host: host.map(str::to_owned),
                    repository: repository.map(str::to_owned),
                },
                all_projects: false,
            }))
        };
        assert_eq!(
            parse(&["hide", "links", "pr", "#317"]),
            pr(317, Some("github"), None)
        );
        assert_eq!(parse(&["hide", "links", "pr", "317"]), pr(317, None, None));
        assert_eq!(
            parse(&["hide", "links", "pr", "!12"]),
            pr(12, Some("gitlab"), None)
        );
        assert_eq!(
            parse(&[
                "hide",
                "links",
                "pr",
                "https://gitlab.com/Acme/Sub/App/-/merge_requests/12"
            ]),
            pr(12, Some("gitlab"), Some("gitlab.com/acme/sub/app"))
        );
        assert_eq!(
            parse(&["hide", "links", "pr", "https://github.com/Acme/App/pull/5"]),
            pr(5, Some("github"), Some("github.com/acme/app"))
        );
        for refused in ["%12", "!0", "!x", "https://gitlab.com/acme/app/-/issues/3"] {
            assert_eq!(
                parse(&["hide", "links", "pr", refused]),
                Err(usage(LINKS_USAGE)),
                "{refused}"
            );
        }
        assert_eq!(
            parse(&["hide", "links", "--all-projects", "branch", "feat/x"]),
            Ok(CommandKind::Links(LinksQuery {
                target: QueryTarget::Branch {
                    name: "feat/x".into()
                },
                all_projects: true,
            }))
        );
        assert_eq!(
            parse(&["hide", "links", "session", "a1b2"]),
            Ok(CommandKind::Links(LinksQuery {
                target: QueryTarget::Session { id: "a1b2".into() },
                all_projects: false,
            }))
        );
        for bad in [
            &["hide", "links"][..],
            &["hide", "links", "pr", "0"],
            &["hide", "links", "pr", "abc"],
            &["hide", "links", "issue"],
            &["hide", "links", "add", "pr", "1"],
            &["hide", "links", "pr", "1", "--project", "other"],
            &[
                "hide",
                "links",
                "pr",
                "1",
                "--all-projects",
                "--all-projects",
            ],
        ] {
            assert!(
                parse(bad).is_err_and(|refusal| refusal.ends_with(&usage(LINKS_USAGE))),
                "{bad:?}: {:?}",
                parse(bad)
            );
        }
    }

    #[test]
    fn view_commands_accept_one_view_and_no_workspace_override() {
        let parse = |line: &[&str]| {
            parse_args(&line.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            parse(&[
                "hide",
                "view",
                "split",
                "d2",
                "--area",
                "a1",
                "--edge",
                "right",
                "--request-id",
                "1234567890000-abc"
            ]),
            Ok(CommandKind::WorkspaceAction {
                action: Action::Split {
                    view_id: "d2".into(),
                    area_id: "a1".into(),
                    edge: Edge::Right
                },
                request_id: Some("1234567890000-abc".into()),
                repo: None,
            })
        );
        assert!(parse(&["hide", "view", "select", "d2", "--workspace", "other"]).is_err());
        assert!(parse(&["hide", "view", "select", "d2", "--repo", "/films"]).is_err());
        assert!(parse(&["hide", "view", "move", "d2", "--area", "a1"]).is_err());
        assert!(
            parse(&[
                "hide", "view", "split", "d2", "--area", "a1", "--edge", "right", "--edge", "left"
            ])
            .is_err()
        );
    }

    /// PRD session-files D-31: `--session here` keeps the caller's own
    /// Views, an id the Views of the session it names, now or by its pane.
    #[test]
    fn view_list_session_keeps_the_views_one_session_opened() {
        let parse = |line: &[&str]| {
            parse_args(&line.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            parse(&["hide", "view", "list"]),
            Ok(CommandKind::ViewList { session: None })
        );
        assert_eq!(
            parse(&["hide", "view", "list", "--session", "here"]),
            Ok(CommandKind::ViewList {
                session: Some("here".into())
            })
        );
        for bad in [
            &["hide", "view", "list", "--session"][..],
            &["hide", "view", "list", "--session", "--here"],
            &["hide", "view", "list", "--session", "a", "b"],
            &["hide", "view", "list", "--all"],
        ] {
            assert!(
                parse(bad).is_err_and(|refusal| refusal.ends_with(&usage(VIEW_USAGE))),
                "{bad:?}: {:?}",
                parse(bad)
            );
        }
        let view = serde_json::json!({"openers": [
            {"name": "A", "provider": "codex", "session": "native-a", "pane_id": "w1:p1", "here": false},
            {"name": "B", "provider": "claude", "here": true},
        ]});
        assert!(view_opened_by(&view, "here"));
        assert!(view_opened_by(&view, "native-a"));
        assert!(view_opened_by(&view, "w1:p1"));
        assert!(!view_opened_by(&view, "native-b"));
        assert!(!view_opened_by(&serde_json::json!({"openers": []}), "here"));
    }

    #[test]
    fn file_and_diff_open_parse_scoped_paths_and_reject_target_overrides() {
        let parse = |line: &[&str]| {
            parse_args(&line.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            parse(&["hide", "file", "open", "src/lib.rs"]),
            Ok(CommandKind::WorkspaceAction {
                action: Action::OpenFile {
                    path: "src/lib.rs".into(),
                    source: false,
                },
                request_id: None,
                repo: None,
            })
        );
        for removed in [
            &["hide", "file", "open", "src/lib.rs", "--beside"][..],
            &["hide", "diff", "open", "src/lib.rs", "--beside"],
        ] {
            assert_eq!(
                parse(removed),
                Err(BESIDE_REMOVED.to_owned()),
                "{removed:?}"
            );
        }
        assert_eq!(
            parse(&["hide", "diff", "open", "src/lib.rs"]),
            Ok(CommandKind::WorkspaceAction {
                action: Action::OpenDiff {
                    path: "src/lib.rs".into(),
                },
                request_id: None,
                repo: None,
            })
        );
        assert_eq!(
            parse(&["hide", "file", "open", "notes.md", "--repo", "/films"]),
            Ok(CommandKind::WorkspaceAction {
                action: Action::OpenFile {
                    path: "notes.md".into(),
                    source: false,
                },
                request_id: None,
                repo: Some("/films".into()),
            })
        );
        assert!(parse(&["hide", "file", "open", "a", "--repo"]).is_err());
        assert!(parse(&["hide", "diff", "open", "a", "--repo", "/x", "--repo", "/y"]).is_err());
        assert!(parse(&["hide", "file", "open", "src/lib.rs", "--workspace", "other"]).is_err());
        assert!(parse(&["hide", "file", "open", "src/lib.rs", "--reveal"]).is_err());
    }

    #[test]
    fn parse_open_default() {
        let args = ["hide"].into_iter().map(String::from).collect::<Vec<_>>();
        assert_eq!(parse_args(&args).unwrap(), CommandKind::Open);
    }

    /// `hide <path>`: a word that names no command is a folder, a command's
    /// name stays the command, and `./` reaches a folder named like one.
    #[test]
    fn a_word_that_names_no_command_opens_that_folder() {
        let parse = |args: &[&str]| {
            parse_args(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        let folder = |path: &str| CommandKind::OpenPath {
            path: path.to_owned(),
        };
        assert_eq!(parse(&["hide", "."]).unwrap(), folder("."));
        assert_eq!(parse(&["hide", "../app"]).unwrap(), folder("../app"));
        assert_eq!(parse(&["hide", "open", "."]).unwrap(), folder("."));
        assert_eq!(parse(&["hide", "open"]).unwrap(), CommandKind::Open);
        assert_eq!(
            parse(&["hide", "status"]).unwrap(),
            CommandKind::Status { json: false }
        );
        assert_eq!(parse(&["hide", "./status"]).unwrap(), folder("./status"));
        assert_eq!(
            parse(&["hide", "open", "status"]).unwrap(),
            folder("status")
        );
        assert_eq!(
            parse(&["hide", "open", "a", "b"]).unwrap_err(),
            "usage: hide [open] [<path>]"
        );
        assert_eq!(
            parse(&["hide", "open", "--json"]).unwrap_err(),
            "usage: hide [open] [<path>]"
        );
        assert!(
            command_usage("open", None)
                .unwrap()
                .contains("hide ./status opens the folder status")
        );
    }

    /// A plain shell on a device asks its core over the device's link even
    /// when its `hide` is not the helper's own binary (a helper installed
    /// in another folder); with no link it is the core's machine, where
    /// bare `hide` starts Hide.
    #[test]
    #[cfg_attr(
        windows,
        ignore = "the fixture's home is HOME, and Windows' is USERPROFILE"
    )]
    fn a_plain_shell_asks_its_device_s_link_wherever_its_binary_lives() {
        use hide_node_link::panes::ProofAnswer;
        struct Events(std::sync::mpsc::Sender<serde_json::Value>);
        impl std::io::Write for Events {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                for line in bytes
                    .split(|byte| *byte == b'\n')
                    .filter(|line| !line.is_empty())
                {
                    let _ = self
                        .0
                        .send(serde_json::from_slice(line).map_err(std::io::Error::other)?);
                }
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        // A socket's path has a length bound a long TMPDIR overflows.
        let dir = if cfg!(unix) {
            tempfile::Builder::new().prefix("hc").tempdir_in("/tmp")
        } else {
            tempfile::Builder::new().prefix("hc").tempdir()
        }
        .unwrap();
        let (home, state) = (dir.path().join("h"), dir.path().join("s"));
        let env = crate::env::load_from(|key| match key {
            "HOME" => Some(home.display().to_string()),
            "HIDE_STATE_DIR" => Some(state.display().to_string()),
            _ => None,
        })
        .unwrap();
        assert!(open_path_elsewhere(&env, "/home/me/app", false).is_none());

        let (sender, events) = std::sync::mpsc::channel();
        let output = std::sync::Mutex::new(Events(sender));
        let panes = hide_host::panes::Panes::new();
        let bridges = hide_kit::layout::workspace_bridges(&env.state_dir);
        let answer =
            serde_json::json!({"type":"workspace_result","ok":true,"result":{"label":"app"}});
        std::thread::scope(|scope| {
            panes
                .start(
                    scope,
                    &output,
                    &bridges,
                    hide_host::pane_holders::PaneSlot::default(),
                )
                .unwrap();
            let panes = &panes;
            let answered = answer.clone();
            scope.spawn(move || {
                let event = loop {
                    let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
                    if event["event"] == "project_open" {
                        break event;
                    }
                };
                let request = event["request"].as_u64().unwrap();
                panes
                    .answer_proof(request, ProofAnswer::ProjectOpenAccepted)
                    .unwrap();
                panes
                    .answer_proof(request, ProofAnswer::ProjectOpen { answer: answered })
                    .unwrap();
            });
            assert_eq!(
                open_path_elsewhere(&env, "/home/me/app", false),
                Some(Ok(answer.clone()))
            );
            panes.stop();
        });
        panes.remove_folder();
    }

    #[test]
    fn a_path_that_is_no_folder_is_refused_with_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(
            local_folder(dir.path().to_str().unwrap()).unwrap(),
            dir.path()
        );
        let file = file.to_str().unwrap();
        assert_eq!(
            local_folder(file).unwrap_err(),
            format!("{file} is a file, not a folder: give the folder to open as a project")
        );
        let missing = dir.path().join("gone");
        let missing = missing.to_str().unwrap();
        assert_eq!(
            local_folder(missing).unwrap_err(),
            format!("{missing}: no folder is there; check the path")
        );
        assert_eq!(
            local_folder("stauts-not-a-folder").unwrap_err(),
            "stauts-not-a-folder is neither a folder here nor a hide command: check the path, or run hide --help for the commands"
        );
    }
}
