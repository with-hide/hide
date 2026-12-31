//! What each runtime's pre-tool payload says a call does, for the
//! guardrails: a shell command, the files a tool writes, or the files it
//! reads (PRD agent-guardrails D-05, B23).
//!
//! The tool names and input keys are each runtime's own, observed on the
//! versions Hide installs into: Claude Code 2.1.300 (`Edit`, `Write`,
//! `NotebookEdit`, `Read` with `file_path` or `notebook_path`), Codex 0.162.1
//! (`apply_patch` with the patch text in `command`), Cursor 2026.10.14
//! (`Read` and `Write`, an edit included, with `file_path`), Grok 1.0.52 (`read_file`
//! with `path`, `search_replace` and `write` with `file_path`), Pi 1.9.1 and
//! omp 19.4.11 (`read`, `edit`, `write` with
//! `path`), Hermes 1.1.1 (`terminal` with `command`, `read_file` and
//! `write_file` with `path`, `patch` with `path` or a patch text in `patch`,
//! and the tools of its own below, from `CODE_TOOLS` to `HERMES_UNJUDGED`),
//! OpenCode 2.6.7 (`shell` with `command`, `read`, `write` and `edit` with
//! `path`, `patch` with the patch text in `patchText`),
//! agy 1.3.6 (`run_command` with `CommandLine` and `Cwd`,
//! `view_file` with `AbsolutePath`, `write_to_file`, `replace_file_content`
//! and `multi_replace_file_content` with `TargetFile`). A key another version
//! renames reads as no path, and the call runs.

use std::path::{Path, PathBuf};

use hide_agent_adapter::{HookDialect, HookInstall};
use serde_json::Value;

use super::Action;

/// A tool call: what it does, and the folder it runs in when the payload
/// names one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolCall {
    pub action: Action,
    pub cwd: Option<PathBuf>,
}

/// The shell tools by name, across runtimes; Claude Code's `PowerShell`
/// carries the `Bash` tool's fields, and so does Pi's `powershell`, off unless
/// a start names it and handed on under that name (Pi 1.9.1 on Windows).
const SHELL_TOOLS: [&str; 9] = [
    "Bash",
    "PowerShell",
    "powershell",
    "run_terminal_command",
    "Shell",
    "shell",
    "bash",
    "run_command",
    "terminal",
];

/// The keys agy's file writes carry their new text under, ahead of the
/// call's name in agy's sorted payload.
const AGY_WRITE_CONTENT_KEYS: [&str; 3] =
    ["CodeContent", "ReplacementContent", "ReplacementChunks"];

/// The keys a shell tool's input carries its command under.
const COMMAND_KEYS: [&str; 2] = ["command", "CommandLine"];

/// The tools that write a file by name, across runtimes.
const WRITE_TOOLS: [&str; 16] = [
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "apply_patch",
    "search_replace",
    "write",
    "edit",
    "StrReplace",
    "Delete",
    "EditNotebook",
    "write_to_file",
    "replace_file_content",
    "multi_replace_file_content",
    "write_file",
    "patch",
];

const READ_TOOLS: [&str; 4] = ["Read", "read_file", "read", "view_file"];

/// The keys a tool's input names its file under, across runtimes.
const PATH_KEYS: [&str; 6] = [
    "file_path",
    "path",
    "notebook_path",
    "target_file",
    "TargetFile",
    "AbsolutePath",
];

/// The keys a tool's input lists its files under: omp hands an `edit` of
/// several files, and `ast_edit`, no single path.
const PATH_LIST_KEYS: [&str; 1] = ["paths"];

/// The keys a patch tool's input carries its text under (omp's `edit` in its
/// patch form, `input`, and OpenCode's `patch`, `patchText`).
const PATCH_KEYS: [&str; 4] = ["command", "patch", "input", "patchText"];

/// The tools that run a text of code, judged as the shell call that runs the
/// same text inline ([`inline`]): Hermes's two, and the `eval` of omp and omo.
const CODE_TOOLS: [&str; 3] = ["execute_code", "browser_exec", "eval"];
const CODE_KEY: &str = "code";
const LANGUAGE_KEY: &str = "language";
const CODE_KEYS: [&str; 2] = [CODE_KEY, LANGUAGE_KEY];

/// The shell words that run a text `tool` was given in `language`: `eval`
/// names it (omp 19.4.11 `py` and `js`, omo 5.1.193 `rb` and `jl` too), and
/// Hermes's tools run Python.
fn inline(tool: &str, language: Option<&str>) -> &'static str {
    match (tool, language) {
        ("eval", Some("rb")) => "ruby -e",
        ("eval", Some("jl")) => "julia -e",
        ("eval", language) if !matches!(language, Some("py" | "python")) => "node -e",
        _ => "python3 -c",
    }
}

/// omp's tool that rewrites every place a pattern of code matches in the files,
/// folders and patterns of files its `paths` list.
const REWRITE_TOOLS: [&str; 1] = ["ast_edit"];

/// OpenCode's tool that takes a worktree away with every file in it, judged as
/// a change to the files of its folder.
const REMOVE_TOOLS: [&str; 1] = ["opencode_worktree_remove"];
const REMOVE_KEYS: [&str; 1] = ["directory"];

/// omp's tool that asks a language server, and its actions that change files:
/// a rename unless `apply` is false, a code action where it is true, and a
/// request of the caller's own, which Hide does not read.
const SERVER_TOOLS: [&str; 1] = ["lsp"];
const SERVER_KEYS: [&str; 4] = ["action", "file", "new_name", "apply"];
const SERVER_ACTIONS: [&str; 4] = ["rename", "rename_file", "code_actions", "request"];

/// Hermes's tool that types a text into a command `terminal` left running,
/// judged as a shell call of its own for the actions that type.
const INPUT_TOOLS: [&str; 1] = ["process_manage"];
const INPUT_KEYS: [&str; 1] = ["data"];
const INPUT_ACTIONS: [&str; 2] = ["write", "submit"];

/// Hermes's tool that writes a file only where the call names one.
const OUTPUT_TOOLS: [&str; 1] = ["text_to_speech"];
const OUTPUT_KEYS: [&str; 1] = ["output_path"];

/// Hermes's tools that read a picture or a video by an address, which is a
/// file's path unless it starts with one of `MEDIA_ADDRESSES`.
const MEDIA_TOOLS: [&str; 2] = ["vision_analyze", "video_analyze"];
const MEDIA_KEYS: [&str; 2] = ["image_url", "video_url"];
const MEDIA_ADDRESSES: [&str; 3] = ["data:", "http://", "https://"];

/// Every other tool of Hermes 1.1.1, its own plugins' included, which no
/// guard judges: they search, talk to a service, a page, another program's
/// window or another agent, or keep Hermes's own records, as such tools of
/// every agent go unjudged. A tool of Hermes's in none of these lists is one
/// nobody has decided on.
pub const HERMES_UNJUDGED: [&str; 60] = [
    "a2a_call",
    "a2a_discover",
    "a2a_history",
    "a2a_list",
    "a2a_orchestrate",
    "annotate_preview",
    "browser_cdp",
    "browser_dialog",
    "browser_vault",
    "clarify",
    "close_terminal",
    "computer_use",
    "cronjob_manage",
    "delegate_task",
    "desktop_preview",
    "desktop_project",
    "discord",
    "discord_admin",
    "drive_preview",
    "focus_pane",
    "gui_tour",
    "image_generate",
    "kanban_attach",
    "kanban_attach_url",
    "kanban_attachments",
    "kanban_block",
    "kanban_comment",
    "kanban_complete",
    "kanban_create",
    "kanban_heartbeat",
    "kanban_link",
    "kanban_list",
    "kanban_request_changes",
    "kanban_request_review",
    "kanban_schedule",
    "kanban_show",
    "kanban_unblock",
    "manage_catalog",
    "manage_connections",
    "memory",
    "react_to_message",
    "read_terminal",
    "read_window_below",
    "search_files",
    "session_search",
    "set_theme",
    "setup_beat",
    "show_tip",
    "skill_manage",
    "skill_view",
    "skills_list",
    "todo_list",
    "tool_call",
    "tool_search",
    "video_generate",
    "web_extract",
    "web_search",
    "x_search",
    "xai_video_edit",
    "xai_video_extend",
];

/// Pi 1.9.1's other built-in tools, which no guard judges: they search and
/// list, as such tools of every agent go unjudged.
pub const PI_UNJUDGED: [&str; 3] = ["find", "grep", "ls"];

/// omp 19.4.11's other built-in tools, its hidden ones last, which no guard
/// judges: they search, ask, plan, wait, talk to a service (`github` and
/// `gitlab`, off by default, can push there) or keep omp's own notes, memory
/// and skills. `task` starts an agent whose own calls are judged, and `debug`
/// runs a program as a script a shell runs does.
pub const OMP_UNJUDGED: [&str; 26] = [
    "ask",
    "ast_grep",
    "checkpoint",
    "context_notes",
    "debug",
    "find",
    "github",
    "gitlab",
    "glob",
    "grep",
    "learn",
    "manage_skill",
    "memory_edit",
    "new_context",
    "recall",
    "reflect",
    "retain",
    "rewind",
    "security_scan",
    "task",
    "todo",
    "wait",
    "web_search",
    "goal",
    "think",
    "yield",
];

/// gjc 0.24.1's tools whose calls Hide's extension hands on as another tool's
/// (`pi_extension/gjc_host.js`), so the lists above judge them: `monitor` and
/// `bisect` as `bash`, `python` as `eval` and `vim` as `edit`.
pub const GJC_READ_AS_ANOTHER: [&str; 5] = ["bisect", "generate_image", "monitor", "python", "vim"];

/// gjc 0.24.1's other built-in tools, its hidden ones last, which no guard
/// judges: they search, ask, plan, wait, drive a page or a screen, talk to a
/// service (`github` can push there, `ssh` runs a command on another machine)
/// or keep gjc's own notes, goals and skills. `task` starts an agent whose own
/// calls are judged, `cron` keeps a prompt whose turn is judged as any, and
/// `recipe` and `debug` run a project's own program as a script a shell runs
/// does.
pub const GJC_UNJUDGED: [&str; 35] = [
    "ask",
    "ast_grep",
    "browser",
    "calc",
    "checkpoint",
    "computer",
    "cron",
    "debug",
    "find",
    "github",
    "goal",
    "irc",
    "job",
    "move_session",
    "recall",
    "recipe",
    "reflect",
    "render_mermaid",
    "report_issue",
    "retain",
    "rewind",
    "search",
    "search_tool_bm25",
    "skill",
    "skill_discovery",
    "ssh",
    "subagent",
    "task",
    "telegram_send",
    "todo_write",
    "web_search",
    "report_finding",
    "report_metric",
    "resolve",
    "yield",
];

/// OpenCode 2.6.7's other built-in tools and 2.7.0's `handoff`, which no guard
/// judges: they search, read, ask, reach the web, or name, list and make
/// things of OpenCode's own.
/// Four kinds of them make others act, and what those do is judged by itself:
///
/// - `execute` runs JavaScript whose only way to a file or a program is
///   another tool, and each one it calls comes to the guards as a call;
/// - `subagent` and `opencode_session_*` start, prompt, stop or move a
///   conversation, whose own calls are judged by the folder they run in, and
///   `handoff` gives a `/btw` side thread's message to its main conversation
///   once the person allows it;
/// - `automation_*` keep a prompt for later, whose conversation runs in the
///   same server and through the same guards;
/// - `opencode_worktree_create` makes a new folder and changes no file that is
///   there, as `git worktree add` does, which runs too.
pub const OPENCODE_UNJUDGED: [&str; 26] = [
    "automation_create",
    "automation_delete",
    "automation_list",
    "automation_pause",
    "automation_resume",
    "automation_update",
    "execute",
    "glob",
    "grep",
    "handoff",
    "opencode_list_mcp_events",
    "opencode_list_mcp_resources",
    "opencode_models",
    "opencode_read_mcp_resource",
    "opencode_session_create",
    "opencode_session_interrupt",
    "opencode_session_move",
    "opencode_session_prompt",
    "opencode_session_rename",
    "opencode_worktree_create",
    "opencode_worktree_list",
    "question",
    "skill",
    "subagent",
    "webfetch",
    "websearch",
];

/// The lists above as Hide's extension for Pi and omp and its plugins for
/// Hermes and OpenCode read them, so a tool or a key added here is one they ask about: each
/// kind of call with its tools, the arguments sent as they are, those that
/// list files and those sent by their file lines alone.
/// `bound` is what a plan's record calls the kind
/// ([`crate::plan_record::Bounds`]), absent where no plan refuses it;
/// `actions` are the only ones of the tool's asked about, and `skip` is how a
/// value that names no file starts.
pub(crate) fn script_tools() -> Value {
    serde_json::json!({
        "shell": {"tools": SHELL_TOOLS, "keys": COMMAND_KEYS, "bound": "shell"},
        "code": {"tools": CODE_TOOLS, "keys": CODE_KEYS},
        "input": {"tools": INPUT_TOOLS, "keys": INPUT_KEYS, "bound": "shell", "actions": INPUT_ACTIONS},
        "write": {"tools": WRITE_TOOLS, "keys": PATH_KEYS, "bound": "write", "lists": PATH_LIST_KEYS, "patch": PATCH_KEYS},
        "rewrite": {"tools": REWRITE_TOOLS, "keys": [], "bound": "write", "lists": PATH_LIST_KEYS},
        "remove": {"tools": REMOVE_TOOLS, "keys": REMOVE_KEYS, "bound": "write"},
        "server": {"tools": SERVER_TOOLS, "keys": SERVER_KEYS, "bound": "write", "actions": SERVER_ACTIONS},
        "output": {"tools": OUTPUT_TOOLS, "keys": OUTPUT_KEYS, "bound": "write"},
        "read": {"tools": READ_TOOLS, "keys": PATH_KEYS},
        "media": {"tools": MEDIA_TOOLS, "keys": MEDIA_KEYS, "skip": MEDIA_ADDRESSES},
    })
}

/// The pre-tool payload of a command hook (Claude Code, Codex, Cursor,
/// Grok, agy). A payload cut at the read limit is
/// read for its tool and path from the bytes that arrived.
pub fn read_hook(payload: &[u8], truncated: bool, dialect: HookDialect) -> Option<ToolCall> {
    if truncated {
        return read_cut(payload, dialect);
    }
    let value: Value = serde_json::from_slice(payload).ok()?;
    let (tool, input, cwd) = match dialect {
        HookDialect::Grok => (
            value.get("toolName").and_then(Value::as_str),
            value.get("toolInput"),
            value.get("cwd").and_then(Value::as_str),
        ),
        // agy names no cwd beside the call: a shell call carries its own
        // `Cwd`, and the conversation's workspace is the first of
        // `workspacePaths`.
        HookDialect::Antigravity => (
            value.pointer("/toolCall/name").and_then(Value::as_str),
            value.pointer("/toolCall/args"),
            value.pointer("/workspacePaths/0").and_then(Value::as_str),
        ),
        _ => (
            value.get("tool_name").and_then(Value::as_str),
            value.get("tool_input"),
            value.get("cwd").and_then(Value::as_str),
        ),
    };
    let input_cwd = input
        .and_then(|input| {
            ["working_directory", "cwd", "Cwd"]
                .into_iter()
                .find_map(|key| input.get(key))
        })
        .and_then(Value::as_str);
    let workspace = value
        .get("workspace_roots")
        .and_then(Value::as_array)
        .and_then(|roots| roots.first())
        .and_then(Value::as_str);
    let cwd = [input_cwd, cwd, workspace]
        .into_iter()
        .flatten()
        .find(|cwd| !cwd.is_empty())
        .map(PathBuf::from);
    let action = action(dialect, tool?, input?)?;
    Some(ToolCall { action, cwd })
}

/// What `tool` of `dialect`'s runtime with `input` does, for a hook payload
/// and for the scripts of Pi, omp, gjc, Hermes and OpenCode alike. A shell call carries
/// the syntax its tool runs in, as `hide_session::call_shell::syntax` decides it.
pub fn action(dialect: HookDialect, tool: &str, input: &Value) -> Option<Action> {
    let text = |keys: &[&str]| {
        let value = keys.iter().find_map(|key| input.get(*key));
        value
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    };
    let shell = |command: String| Action::Shell {
        command,
        syntax: hide_session::call_shell::syntax(dialect, tool),
    };
    if SHELL_TOOLS.contains(&tool) {
        return text(&COMMAND_KEYS).map(|command| shell(command.to_owned()));
    }
    if CODE_TOOLS.contains(&tool) {
        let syntax = hide_session::call_shell::syntax(dialect, tool);
        let run = inline(tool, text(&[LANGUAGE_KEY]));
        return text(&[CODE_KEY])
            .map(|code| shell(format!("{run} {}", syntax.single_quoted(code))));
    }
    if dialect == HookDialect::Hermes {
        if INPUT_TOOLS.contains(&tool) {
            let types = text(&["action"]).is_some_and(|action| INPUT_ACTIONS.contains(&action));
            return text(&INPUT_KEYS)
                .filter(|_| types)
                .map(|typed| shell(typed.to_owned()));
        }
        if OUTPUT_TOOLS.contains(&tool) {
            return text(&OUTPUT_KEYS).map(|path| Action::Write(vec![path.to_owned()]));
        }
        if MEDIA_TOOLS.contains(&tool) {
            let address = text(&MEDIA_KEYS)?.trim();
            let named = !MEDIA_ADDRESSES
                .iter()
                .any(|start| address.starts_with(start));
            let path = address.strip_prefix("file://").unwrap_or(address);
            return named.then(|| Action::Read(vec![path.to_owned()]));
        }
    }
    if SERVER_TOOLS.contains(&tool) {
        return server_action(input);
    }
    if REMOVE_TOOLS.contains(&tool) {
        return text(&REMOVE_KEYS).map(|folder| Action::Rewrite(vec![folder.to_owned()]));
    }
    let mut paths = paths(input);
    if dialect == HookDialect::Gjc {
        for path in &mut paths {
            *path = super::gjc_path::named(tool, path);
        }
    }
    if REWRITE_TOOLS.contains(&tool) {
        return Some(match paths.is_empty() {
            true => Action::UnreadWrite,
            false => Action::Rewrite(paths),
        });
    }
    if WRITE_TOOLS.contains(&tool) {
        // A script of Hide's asks about a write in a shape it cannot read too.
        let script = matches!(dialect.adapter().hook, HookInstall::Plugin(_));
        return match (paths.is_empty(), script) {
            (false, _) => Some(Action::Write(paths)),
            (true, true) => Some(Action::UnreadWrite),
            (true, false) => None,
        };
    }
    if READ_TOOLS.contains(&tool) {
        return (!paths.is_empty()).then_some(Action::Read(paths));
    }
    None
}

/// What a call of omp's `lsp` changes: files the server picks, from the folder
/// of the file it names, and the folder a file is moved to.
fn server_action(input: &Value) -> Option<Action> {
    let action = input.get("action").and_then(Value::as_str)?;
    let apply = input.get("apply").and_then(Value::as_bool);
    let writes = match action {
        "code_actions" => apply == Some(true),
        "rename" | "rename_file" => apply != Some(false),
        "request" => true,
        _ => false,
    };
    let folder = |key: &str| {
        let file = Path::new(input.get(key)?.as_str()?);
        let folder = file.parent()?.to_str()?;
        Some(if folder.is_empty() { "." } else { folder }.to_owned())
    };
    let moved = (action == "rename_file").then(|| folder("new_name"));
    writes.then(|| {
        Action::Rewrite(
            std::iter::once(folder("file").unwrap_or_else(|| ".".to_owned()))
                .chain(moved.flatten())
                .collect(),
        )
    })
}

fn paths(input: &Value) -> Vec<String> {
    let mut paths: Vec<String> = PATH_KEYS
        .iter()
        .filter_map(|key| input.get(*key).and_then(Value::as_str))
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect();
    for key in PATH_LIST_KEYS {
        let listed = input.get(key).and_then(Value::as_array);
        paths.extend(
            listed
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|path| !path.is_empty())
                .map(str::to_owned),
        );
    }
    for key in PATCH_KEYS {
        if let Some(patch) = input.get(key).and_then(Value::as_str) {
            paths.extend(patch_paths(patch));
        }
    }
    paths
}

/// The files a patch in the `*** Begin Patch` form names (Codex's
/// `apply_patch`, Hermes's `patch`): added, updated, deleted and moved. The
/// spaces after the stars and between the words are read as loosely as
/// Hermes reads them, and its `*** Move File: a -> b` names both.
pub fn patch_paths(patch: &str) -> Vec<String> {
    // Python's `\s` has the four separators below a space, too.
    let space = |c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c);
    patch
        .split('\n')
        .filter_map(|line| {
            let line = line.strip_prefix("***")?.trim_start_matches(space);
            let (operation, rest) = line.split_once(space)?;
            let rest = rest.trim_start_matches(space);
            match operation {
                "Add" | "Update" | "Delete" => rest.strip_prefix("File:").map(|path| vec![path]),
                "Move" => rest.strip_prefix("to:").map(|path| vec![path]).or_else(|| {
                    let moved = rest.strip_prefix("File:")?;
                    Some(moved.split("->").collect())
                }),
                _ => None,
            }
        })
        .flatten()
        .map(|path| path.trim_matches(space).to_owned())
        .filter(|path| !path.is_empty())
        .collect()
}

/// A payload cut at the read limit: its tool name and its file path, read
/// from the bytes that arrived. A shell command cut short is not decided on.
fn read_cut(payload: &[u8], dialect: HookDialect) -> Option<ToolCall> {
    let tool_key = match dialect {
        HookDialect::Grok => "toolName",
        // agy sorts its keys, so the call's `name` follows its arguments: a
        // payload cut inside a long `CodeContent` has lost the name and the
        // `TargetFile` after it, and is judged as a write Hide cannot read.
        HookDialect::Antigravity => "name",
        _ => "tool_name",
    };
    let Some(tool) = string_after(payload, tool_key) else {
        let writes = dialect == HookDialect::Antigravity
            && AGY_WRITE_CONTENT_KEYS.iter().any(|key| {
                let needle = format!("\"{key}\"");
                payload
                    .windows(needle.len())
                    .any(|window| window == needle.as_bytes())
            });
        return writes.then_some(ToolCall {
            action: Action::UnreadWrite,
            cwd: None,
        });
    };
    if SHELL_TOOLS.contains(&tool.as_str()) {
        return None;
    }
    let mut paths: Vec<String> = PATH_KEYS
        .iter()
        .filter_map(|key| string_after(payload, key))
        .filter(|path| !path.is_empty())
        .collect();
    // A patch is cut inside its own text, so its file lines are read from
    // the escaped bytes, each one that ended before the cut.
    paths.extend(cut_patch_paths(payload));
    let action = if WRITE_TOOLS.contains(&tool.as_str()) && !paths.is_empty() {
        Action::Write(paths)
    } else if READ_TOOLS.contains(&tool.as_str()) && !paths.is_empty() {
        Action::Read(paths)
    } else {
        return None;
    };
    Some(ToolCall {
        action,
        cwd: string_after(payload, "cwd")
            .or_else(|| string_after(payload, "Cwd"))
            .filter(|cwd| !cwd.is_empty())
            .map(PathBuf::from),
    })
}

/// The file lines of a patch inside a JSON string that may be cut short:
/// each marker's path up to the escaped newline (`\n`) or the string's end.
fn cut_patch_paths(payload: &[u8]) -> Vec<String> {
    let mut paths = Vec::new();
    for marker in [
        "*** Add File: ",
        "*** Update File: ",
        "*** Delete File: ",
        "*** Move to: ",
    ] {
        let marker = marker.as_bytes();
        let mut from = 0;
        while let Some(at) = payload[from..]
            .windows(marker.len())
            .position(|window| window == marker)
        {
            let start = from + at + marker.len();
            let rest = &payload[start..];
            let Some(end) = rest
                .windows(2)
                .position(|pair| pair == b"\\n" || pair[0] == b'"')
            else {
                break;
            };
            if let Ok(path) = std::str::from_utf8(&rest[..end]) {
                let path = path.trim();
                if !path.is_empty() {
                    paths.push(path.to_owned());
                }
            }
            from = start + end;
        }
    }
    paths
}

/// The whole JSON string value of the first `"key":` in `bytes`.
fn string_after(bytes: &[u8], key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let at = bytes
        .windows(needle.len())
        .position(|window| window == needle.as_bytes())?;
    let rest = &bytes[at + needle.len()..];
    let rest = &rest[rest.iter().position(|byte| !byte.is_ascii_whitespace())?..];
    let rest = rest.strip_prefix(b":")?;
    let start = rest.iter().position(|byte| !byte.is_ascii_whitespace())?;
    serde_json::Deserializer::from_slice(&rest[start..])
        .into_iter::<String>()
        .next()?
        .ok()
}

/// The shell call `command` as each runtime's shell tool sends it, read the
/// way its hook or script reads it: one entry per runtime and shell tool.
#[cfg(test)]
pub(crate) fn every_runtimes_shell_call(command: &str) -> Vec<(&'static str, Action)> {
    use serde_json::json;
    let hook = |payload: Value, dialect| {
        read_hook(payload.to_string().as_bytes(), false, dialect)
            .expect("a shell call is read")
            .action
    };
    let script = |dialect, tool| {
        action(dialect, tool, &json!({ "command": command })).expect("a shell call is read")
    };
    let calls = vec![
        (
            "Claude Code Bash",
            hook(
                json!({"cwd": "/r", "tool_name": "Bash", "tool_input": {"command": command}}),
                HookDialect::ClaudeCode,
            ),
        ),
        (
            "Claude Code PowerShell",
            hook(
                json!({"cwd": "/r", "tool_name": "PowerShell", "tool_input": {"command": command}}),
                HookDialect::ClaudeCode,
            ),
        ),
        (
            "Codex",
            hook(
                json!({"cwd": "/r", "tool_name": "Bash", "tool_input": {"command": command}}),
                HookDialect::Codex,
            ),
        ),
        (
            "Cursor",
            hook(
                json!({"hook_event_name": "preToolUse", "tool_name": "Shell", "tool_input": {"command": command, "cwd": ""}, "workspace_roots": ["/r"]}),
                HookDialect::Cursor,
            ),
        ),
        (
            "Grok",
            hook(
                json!({"cwd": "/r", "toolName": "Bash", "toolInput": {"command": command}}),
                HookDialect::Grok,
            ),
        ),
        (
            "Antigravity",
            hook(
                json!({"toolCall": {"name": "run_command", "args": {"CommandLine": command, "Cwd": "/r"}}, "workspacePaths": ["/r"]}),
                HookDialect::Antigravity,
            ),
        ),
        ("Pi", script(HookDialect::Pi, "bash")),
        ("omp", script(HookDialect::Omp, "bash")),
        ("Gajae-Code", script(HookDialect::Gjc, "bash")),
        ("Hermes", script(HookDialect::Hermes, "terminal")),
        ("OpenCode", script(HookDialect::OpenCode, "shell")),
    ];
    // An agent whose row says its calls are guarded and that has none here is
    // one whose shell nobody ever read.
    for row in guarded_rows() {
        assert!(
            calls
                .iter()
                .filter_map(|(name, _)| name.strip_prefix(row.label))
                .any(|tool| tool.is_empty() || tool.starts_with(' ')),
            "{}: its row declares `guard`, and no shell call of it is read here",
            row.id
        );
    }
    calls
}

/// The declared agents whose tool calls the guards judge, the ones Hide does
/// not offer yet among them.
#[cfg(test)]
pub(crate) fn guarded_rows() -> impl Iterator<Item = &'static hide_agent_adapter::AgentAdapter> {
    hide_agent_adapter::ADAPTERS
        .iter()
        .filter(|row| row.guard.is_some())
}

/// A write of the file `path` as each runtime's plainest file tool sends it,
/// read as [`every_runtimes_shell_call`] reads a command: every guarded agent
/// has one.
#[cfg(test)]
pub(crate) fn every_runtimes_file_write(path: &str) -> Vec<(&'static str, Option<Action>)> {
    use serde_json::json;
    guarded_rows()
        .map(|row| {
            let hook = |payload: Value, dialect| {
                read_hook(payload.to_string().as_bytes(), false, dialect).map(|call| call.action)
            };
            let dialect = row.guard.expect("a guarded row names its dialect");
            let named = json!({ "path": path, "content": "x" });
            let patch = format!("*** Begin Patch\n*** Add File: {path}\n+x\n*** End Patch");
            let action = match dialect {
                HookDialect::ClaudeCode => hook(
                    json!({"cwd": "/r", "tool_name": "Write", "tool_input": {"file_path": path, "content": "x"}}),
                    dialect,
                ),
                HookDialect::Codex => hook(
                    json!({"cwd": "/r", "tool_name": "apply_patch", "tool_input": {"command": patch}}),
                    dialect,
                ),
                HookDialect::Cursor => hook(
                    json!({"tool_name": "Write", "tool_input": {"file_path": path}, "workspace_roots": ["/r"]}),
                    dialect,
                ),
                HookDialect::Grok => hook(
                    json!({"cwd": "/r", "toolName": "write", "toolInput": {"file_path": path, "content": "x"}}),
                    dialect,
                ),
                HookDialect::Antigravity => hook(
                    json!({"toolCall": {"name": "write_to_file", "args": {"TargetFile": path, "CodeContent": "x"}}, "workspacePaths": ["/r"]}),
                    dialect,
                ),
                HookDialect::Pi | HookDialect::Omp | HookDialect::Gjc | HookDialect::OpenCode => {
                    action(dialect, "write", &named)
                }
                HookDialect::Hermes => action(dialect, "write_file", &named),
            };
            (row.id, action)
        })
        .collect()
}
