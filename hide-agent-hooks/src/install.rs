//! Reading, appending to, and removing from a runtime's global hook file.
//!
//! Every rule here exists because the array Hide appends to is already
//! occupied. On the machine this was designed against, `SubagentStart`
//! already carried two other tools' hooks (PRD D-26), so:
//!
//! - a file that does not parse is a file Hide never writes (PRD D-46);
//! - an append never rewrites an entry it does not own;
//! - a removal takes only the entries carrying Hide's marker (PRD D-57);
//! - installing twice converges instead of duplicating (PRD B25).

use std::fs;
use std::io::{ErrorKind, Read};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};

use hide_shell::Syntax;
use hide_shell::quote::POWERSHELL_QUOTES;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::account::AccountAt;
use crate::route::HookTarget;
use crate::runtime::{AgentRuntime, HookEvent, hook_source_id, marker_version_in};

/// Why Hide did not change a runtime's hook file.
///
/// Each variant names a cause the operator can act on; none of them is a
/// state Hide papers over by writing anyway.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum InstallFailure {
    /// The file exists but could not be read: permissions, or an I/O error.
    Unreadable { path: String, detail: String },
    /// The file is not valid JSON. Hide cannot append to what it cannot
    /// parse, and rewriting it from scratch would delete another tool's
    /// hooks, so it stops here (PRD D-46).
    Unparsable { path: String, detail: String },
    /// The file parses but `hooks`, or one event under it, is not the shape
    /// the runtime documents.
    UnexpectedShape { path: String, detail: String },
    /// The write itself failed.
    NotWritable { path: String, detail: String },
    /// The file says no to the change: what it holds is the operator's
    /// decision, which Hide does not override.
    Refused { path: String, detail: String },
    /// Hide's entry points at a helper that is no longer on disk, so the hook
    /// runs nothing. Reinstalling from the running app repairs it.
    HelperMissing { path: String, helper: String },
}

impl InstallFailure {
    /// One sentence for the operator, in the Settings diagnosis and the CLI.
    pub fn message(&self) -> String {
        match self {
            Self::Unreadable { path, detail } => format!("{path} could not be read: {detail}"),
            Self::Unparsable { path, detail } => {
                format!("{path} is not valid JSON ({detail}); Hide left it untouched")
            }
            Self::UnexpectedShape { path, detail } => {
                format!("{path} has an unexpected shape: {detail}")
            }
            Self::NotWritable { path, detail } => format!("{path} could not be written: {detail}"),
            Self::Refused { path, detail } => format!("{detail} ({path})"),
            Self::HelperMissing { helper, .. } => {
                format!("the installed hook points at {helper}, which is missing")
            }
        }
    }
}

/// What Hide currently finds in one runtime's hook file.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HookStatus {
    /// The runtime is not set up on this Mac, so there is nothing to install.
    RuntimeAbsent,
    /// Hide's entries are present at the current version.
    Installed { version: u32 },
    /// Hide's entries are present at an older version, or are missing from
    /// some of the events Hide registers, or select other tools than the
    /// ones Hide writes today.
    Outdated { version: u32 },
    /// The runtime is here and carries no entry of Hide's.
    NotInstalled,
    /// The operator switched the agent off in Settings, Agents, so Hide's
    /// hook is meant to be absent. Nothing in the runtime's file says so:
    /// the kit's record does, and whoever holds it sets this.
    Off,
    /// The file could not be read, parsed or written.
    Failed { reason: InstallFailure },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallOutcome {
    /// False when the file already said exactly this; the second install of
    /// the same intent writes nothing (engineering rule 11).
    pub changed: bool,
    /// Entries belonging to other tools that survived the append. The count is
    /// what the regression test asserts.
    pub preserved_entries: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoveOutcome {
    pub changed: bool,
    pub removed_entries: usize,
    pub preserved_entries: usize,
    /// This installation's entries [`remove_unedited`] left because someone
    /// changed them.
    pub edited_entries: usize,
}

/// The `hooks` object every runtime keeps at the top level of its file.
const HOOKS_KEY: &str = "hooks";

/// Judges one runtime's entries of the installation `install` without
/// changing anything; another installation's entries are not looked at.
pub fn status<'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    install: Option<&str>,
) -> HookStatus {
    let at = at.into();
    if !runtime.home_directory(at).is_dir() {
        return HookStatus::RuntimeAbsent;
    }
    let path = runtime.config_path(at);
    let document = match read_document(&path) {
        Ok(Some(document)) => document,
        Ok(None) => return HookStatus::NotInstalled,
        Err(reason) => return HookStatus::Failed { reason },
    };
    let hooks = match hooks_object(&document, &path) {
        Ok(Some(hooks)) => hooks,
        Ok(None) => return HookStatus::NotInstalled,
        Err(reason) => return HookStatus::Failed { reason },
    };
    let mut lowest: Option<u32> = None;
    let mut missing_event = false;
    for event in runtime.events() {
        let groups = hooks.get(event.name()).and_then(Value::as_array);
        // An entry of Hide's that selects other tools than the ones Hide
        // writes today, or gives the helper another time, is outdated
        // whatever its version says: the file does not hold what an install
        // would write.
        missing_event |= groups.is_some_and(|groups| {
            groups.iter().any(|group| {
                group_version(group, install).is_some()
                    && (group.get("matcher").and_then(Value::as_str)
                        != hook_matcher(runtime, event)
                        || group["hooks"][0]["timeout"].as_u64()
                            != Some(hook_timeout(runtime, event)))
            })
        });
        let version = groups
            .map(|groups| owned_versions(groups, install))
            .and_then(|versions| versions.into_iter().min());
        match version {
            Some(version) => lowest = Some(lowest.map_or(version, |best| best.min(version))),
            None => missing_event = true,
        }
    }
    let Some(version) = lowest else {
        return HookStatus::NotInstalled;
    };
    if let Some(helper) = installed_helper(hooks, install)
        && !Path::new(&helper).exists()
    {
        return HookStatus::Failed {
            reason: InstallFailure::HelperMissing {
                path: path.display().to_string(),
                helper,
            },
        };
    }
    if missing_event || version < crate::runtime::HOOK_ENTRY_VERSION {
        HookStatus::Outdated { version }
    } else {
        HookStatus::Installed { version }
    }
}

/// Whether `runtime`'s file in the account `at` holds a Hide entry that the
/// installation `install` does not own ([`hook_is_mine`]): another Hide
/// installation on this account writes the file. An installation whose own
/// entry is missing beside one reads it as taken by that Hide, never as the
/// operator's removal (docs/agent-hooks.md, More than one Hide on an
/// account). A file that does not read holds none.
pub fn others_hold<'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    install: Option<&str>,
) -> bool {
    let path = runtime.config_path(at.into());
    let Ok(Some(document)) = read_document(&path) else {
        return false;
    };
    let Ok(Some(hooks)) = hooks_object(&document, &path) else {
        return false;
    };
    runtime.events().any(|event| {
        hooks
            .get(event.name())
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten()
            .any(|hook| hook_marker_version(hook).is_some() && !hook_is_mine(hook, install))
    })
}

/// Appends Hide's entries to every event it registers, preserving everything
/// already there.
///
/// `helper` is the absolute path of the `hide-agent-hooks` executable the
/// hook will run. It is written into the command verbatim, so the caller
/// hands the path of the bundle that is actually running.
pub fn install<'a, 'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    helper: impl Into<HookTarget<'a>>,
) -> Result<InstallOutcome, InstallFailure> {
    install_with(runtime, at, helper, |_| Ok(()))
}

/// [`install`], telling `before_write` which other installations' entries
/// the write takes over ([`Taken`]) before the file changes: a kit records
/// that it, not the operator, took them, so a write that never lands leaves
/// only a record the owner's next pass mends, never an entry gone that the
/// owner reads as the operator's removal. An error from `before_write`
/// leaves the file as it was.
pub fn install_with<'a, 'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    helper: impl Into<HookTarget<'a>>,
    before_write: impl FnOnce(&Taken) -> Result<(), String>,
) -> Result<InstallOutcome, InstallFailure> {
    let helper = helper.into();
    let path = runtime.config_path(at);
    let mut document =
        read_document(&path)?.unwrap_or_else(|| HookDocument::new(Value::Object(Map::new())));
    let before = document.value.clone();
    let hooks = hooks_object_mut(&mut document, &path)?;
    let mut preserved = 0usize;
    let mut taken = Taken::new();
    for event in runtime.events() {
        let groups = event_array_mut(hooks, event, &path)?;
        // Remove this installation's own entries first so a second install
        // converges on one entry per event rather than appending another
        // (engineering rule 11, PRD B25); another installation's stay.
        strip_owned(groups, helper.install(), &mut taken, |_| false);
        preserved += groups.len();
        groups.push(hook_group(helper, runtime, event));
    }
    if before == document.value {
        return Ok(InstallOutcome {
            changed: false,
            preserved_entries: preserved,
        });
    }
    if !taken.is_empty() {
        before_write(&taken).map_err(|detail| InstallFailure::NotWritable {
            path: path.display().to_string(),
            detail,
        })?;
    }
    write_document(&path, &document)?;
    Ok(InstallOutcome {
        changed: true,
        preserved_entries: preserved,
    })
}

/// The other installations whose entries a write takes over, by the name
/// each entry carried: entries [`crate::route::owns_entry`] gives the
/// account's own Hide because the helper they run is gone.
pub type Taken = std::collections::BTreeSet<String>;

/// Whether each owned entry is exactly the command this target installs.
pub fn matches_install<'a, 'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    helper: impl Into<HookTarget<'a>>,
) -> bool {
    let helper = helper.into();
    let Ok(Some(document)) = read_document(&runtime.config_path(at)) else {
        return false;
    };
    runtime.events().all(|event| {
        let Some(groups) = document
            .get(HOOKS_KEY)
            .and_then(|hooks| hooks.get(event.name()))
            .and_then(Value::as_array)
        else {
            return false;
        };
        let mut owned = groups
            .iter()
            .filter(|group| group_version(group, helper.install()).is_some());
        owned.next() == Some(&hook_group(helper, runtime, event)) && owned.next().is_none()
    })
}

/// A generated entry for this helper at a previous state route is stale;
/// arbitrary edits are not permission for the kit to replace the entry.
pub fn matches_helper<'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    helper: &Path,
    install: Option<&str>,
) -> bool {
    let at = at.into();
    let Ok(Some(document)) = read_document(&runtime.config_path(at)) else {
        return false;
    };
    let mut state = None;
    let Some(hooks) = document.get(HOOKS_KEY).and_then(Value::as_object) else {
        return false;
    };
    for group in hooks
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .filter(|group| group_version(group, install).is_some())
    {
        for hook in group
            .get("hooks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for text in hook_texts(hook) {
                match crate::route::in_command(text) {
                    Ok(Some(found)) => {
                        if state.as_ref().is_some_and(|state| state != &found) {
                            return false;
                        }
                        state = Some(found);
                    }
                    Ok(None) => {}
                    Err(()) => return false,
                }
            }
        }
    }
    match state {
        // The entries are this helper's at another route, named for this
        // installation or written by a build that named none.
        Some(state) => HookTarget::new(helper, &state).is_ok_and(|target| {
            matches_install(runtime, at, target)
                || install
                    .and_then(|install| target.of_install(install).ok())
                    .is_some_and(|target| matches_install(runtime, at, target))
        }),
        // This version always installs a route. Removing it is an edit;
        // older unbound versions are upgraded by the marker-version check.
        None => false,
    }
}

/// Takes out only the entries carrying Hide's marker that are the
/// installation `install`'s ([`hook_is_mine`]).
pub fn remove<'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    install: Option<&str>,
) -> Result<RemoveOutcome, InstallFailure> {
    remove_with(runtime, at, install, |_| Ok(()))
}

/// [`remove`], telling `before_write` which other installations' entries
/// the removal takes out with this installation's ([`Taken`]) before the
/// file changes, as [`install_with`] does for a write. An error from
/// `before_write` leaves the file as it was.
pub fn remove_with<'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    install: Option<&str>,
    before_write: impl FnOnce(&Taken) -> Result<(), String>,
) -> Result<RemoveOutcome, InstallFailure> {
    remove_but(runtime, at.into(), install, before_write, |_| false)
}

/// [`remove_with`] for an installation that leaves an account another one
/// keeps: an entry someone changed ([`edited`]) stays, counted in
/// [`RemoveOutcome::edited_entries`].
pub fn remove_unedited<'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    install: Option<&str>,
    before_write: impl FnOnce(&Taken) -> Result<(), String>,
) -> Result<RemoveOutcome, InstallFailure> {
    remove_but(runtime, at.into(), install, before_write, edited)
}

fn remove_but(
    runtime: AgentRuntime,
    at: AccountAt<'_>,
    install: Option<&str>,
    before_write: impl FnOnce(&Taken) -> Result<(), String>,
    spare: fn(&Value) -> bool,
) -> Result<RemoveOutcome, InstallFailure> {
    let path = runtime.config_path(at);
    let Some(mut document) = read_document(&path)? else {
        return Ok(RemoveOutcome {
            changed: false,
            removed_entries: 0,
            preserved_entries: 0,
            edited_entries: 0,
        });
    };
    let hooks = hooks_object_mut(&mut document, &path)?;
    let mut removed = 0usize;
    let mut preserved = 0usize;
    let mut left = 0usize;
    let mut emptied = Vec::new();
    let mut others = Taken::new();
    for (event, value) in hooks.iter_mut() {
        let Some(groups) = value.as_array_mut() else {
            continue;
        };
        let taken = strip_owned(groups, install, &mut others, spare);
        removed += taken;
        preserved += groups.len();
        left += groups
            .iter()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten()
            .filter(|hook| hook_is_mine(hook, install))
            .count();
        if taken != 0 && groups.is_empty() {
            emptied.push(event.clone());
        }
    }
    for event in emptied {
        // Only an event Hide emptied is dropped; an event another tool left
        // empty was already empty before this ran.
        if HookEvent::parse(&event).is_some() {
            hooks.shift_remove(&event);
        }
    }
    if removed == 0 {
        return Ok(RemoveOutcome {
            changed: false,
            removed_entries: 0,
            preserved_entries: preserved,
            edited_entries: left,
        });
    }
    if !others.is_empty() {
        before_write(&others).map_err(|detail| InstallFailure::NotWritable {
            path: path.display().to_string(),
            detail,
        })?;
    }
    write_document(&path, &document)?;
    Ok(RemoveOutcome {
        changed: true,
        removed_entries: removed,
        preserved_entries: preserved,
        edited_entries: left,
    })
}

/// The entry Hide writes: one command hook, carrying its own marker, in the
/// form this system's runtimes run a hook command (`docs/agent-hooks.md`,
/// Installing).
///
/// The command runs the helper only while it is there. A hook outlives the
/// bundle or helper folder that wrote it: the app is moved to the Trash, a
/// device is removed while it is offline, a helper folder is cleaned by hand.
/// A bare path would then fail every one of the agent's turns with `No such
/// file or directory`, which is what happened on 2026-09-10; guarded, a
/// missing helper is a hook that does nothing and succeeds (PRD
/// device-parity D-11, B3).
fn hook_group<'a>(
    helper: impl Into<HookTarget<'a>>,
    runtime: AgentRuntime,
    event: HookEvent,
) -> Value {
    let helper = helper.into();
    let hook = if cfg!(windows) {
        windows_hook(helper, runtime, event)
    } else {
        posix_hook(helper, runtime, event)
    };
    let mut group = serde_json::json!({ "hooks": [hook] });
    if let Some(matcher) = hook_matcher(runtime, event) {
        group["matcher"] = Value::from(matcher);
    }
    group
}

/// The matcher Hide writes on the group of `event`'s entry, `None` for an
/// entry that fires on every occurrence. Both the writer above and the Codex
/// trust step read it here, so an event that has a matcher is written and
/// recognised as Hide's by the same line.
///
/// Claude Code's `PreToolUse` has none: every tool call reaches the helper, so
/// a turn waiting on an approval reads working again at the next call of any
/// tool, an MCP tool, a search or a subagent included. Codex's selects the
/// shell, native questions and the file tools the guardrails read (PRD
/// agent-guardrails D-12): Codex 0.162.1's `apply_patch`, which its `Edit`
/// and `Write` aliases also select. Pinned Codex 0.160.1
/// sends real plan-mode request_user_input through PreToolUse as well, and
/// 0.162.1 asks with `request_user_input_async`. Codex matches a tool by its
/// whole name (a hook on `request_user_input` stayed silent for the async
/// tool, measured 2026-10-15), so each question tool is named.
pub(crate) fn hook_matcher(runtime: AgentRuntime, event: HookEvent) -> Option<&'static str> {
    match (runtime, event) {
        // Claude Code's end of every call reaches the helper: the end of the
        // call a permission waited on is what says the turn runs again.
        (AgentRuntime::ClaudeCode, HookEvent::PostToolUse | HookEvent::PostToolUseFailure) => None,
        (_, HookEvent::PostToolUse | HookEvent::PostToolUseFailure) => Some("Bash|PowerShell"),
        // Claude Code's notifications that a turn waits on the operator,
        // rests at the prompt after an interrupt, or goes on by itself once a
        // usage limit it waited on reset.
        (AgentRuntime::ClaudeCode, HookEvent::Notification) => {
            Some("permission_prompt|elicitation_dialog|idle_prompt|quota_auto_resume_fired")
        }
        (AgentRuntime::Codex, HookEvent::PreToolUse) => {
            Some("Bash|request_user_input|request_user_input_async|apply_patch|Edit|Write")
        }
        _ => None,
    }
}

/// The arguments the helper runs with, after its path. The guard reads no
/// Memory, so its entry does not ask for the Memory input.
fn helper_arguments(helper: HookTarget<'_>, runtime: AgentRuntime, event: HookEvent) -> String {
    let memory = if matches!(
        event,
        HookEvent::PreToolUse
            | HookEvent::PostToolUse
            | HookEvent::PostToolUseFailure
            | HookEvent::PermissionRequest
            | HookEvent::Notification
            | HookEvent::Interrupt
            | HookEvent::StopFailure
    ) {
        ""
    } else {
        " --memory-injection"
    };
    format!(
        "hook --runtime {} --event {}{memory} --source {}{}",
        runtime.id(),
        event.name(),
        hook_source_id(),
        helper.arguments()
    )
}

/// macOS and Linux: both runtimes hand the command to a POSIX shell (Claude
/// Code `sh -c`, Codex the session's shell, zsh or bash, with `-c`).
fn posix_hook<'a>(
    helper: impl Into<HookTarget<'a>>,
    runtime: AgentRuntime,
    event: HookEvent,
) -> Value {
    let helper = helper.into();
    serde_json::json!({
        "type": "command",
        "command": posix_command(helper, runtime, event),
        "timeout": hook_timeout(runtime, event),
    })
}

fn posix_command<'a>(
    helper: impl Into<HookTarget<'a>>,
    runtime: AgentRuntime,
    event: HookEvent,
) -> String {
    let helper = helper.into();
    let quoted = Syntax::Posix.single_quoted(&helper.display().to_string());
    posix_guard(&quoted, &helper_arguments(helper, runtime, event))
}

/// The guard a POSIX entry is: the helper at `quoted` runs with `arguments`
/// while it is there. [`edited`] knows an entry of Hide's by the same words.
fn posix_guard(quoted: &str, arguments: &str) -> String {
    format!("if [ -x {quoted} ]; then exec {quoted} {arguments}; fi")
}

/// Windows: one PowerShell guard for both runtimes. Codex runs a command in
/// the session's shell, which on Windows is PowerShell (`-NoProfile
/// -Command`), so the guard is the command. Claude Code runs a command
/// through Git Bash when it is installed and PowerShell otherwise, so its
/// entry names PowerShell itself in exec form (`args`), which no shell
/// re-parses and which runs the same on every machine.
fn windows_hook<'a>(
    helper: impl Into<HookTarget<'a>>,
    runtime: AgentRuntime,
    event: HookEvent,
) -> Value {
    let helper = helper.into();
    let guard = windows_guard(helper, runtime, event);
    match runtime {
        AgentRuntime::ClaudeCode => serde_json::json!({
            "type": "command",
            "command": "powershell.exe",
            "args": ["-NoProfile", "-NonInteractive", "-Command", guard],
            "timeout": hook_timeout(runtime, event),
        }),
        AgentRuntime::Codex => serde_json::json!({
            "type": "command",
            "command": guard,
            "timeout": hook_timeout(runtime, event),
        }),
    }
}

/// The seconds an entry gives the helper. Codex runs an `Interrupt` hook for
/// at most three seconds and warns at its start when an entry asks for more
/// (Codex 0.166.0); the helper's report there ends well inside it.
pub(crate) fn hook_timeout(runtime: AgentRuntime, event: HookEvent) -> u64 {
    match (runtime, event) {
        (AgentRuntime::Codex, HookEvent::Interrupt) => 3,
        _ => 8,
    }
}

/// The PowerShell test that the helper at `quoted` (a quoted path) is a
/// file. It is a .NET call, not a cmdlet: Windows PowerShell loads a
/// cmdlet's module on its first use and, on an account whose module cache is
/// empty, first builds that cache for every installed module, which can
/// outlast a hook's timeout (with-hide/hide-private#318).
pub(crate) fn helper_exists(quoted: &str) -> String {
    format!("[System.IO.File]::Exists({quoted})")
}

fn windows_guard<'a>(
    helper: impl Into<HookTarget<'a>>,
    runtime: AgentRuntime,
    event: HookEvent,
) -> String {
    let helper = helper.into();
    let quoted = Syntax::PowerShell.single_quoted(&helper.display().to_string());
    powershell_guard(&quoted, &helper_arguments(helper, runtime, event))
}

/// [`posix_guard`] as PowerShell says it.
fn powershell_guard(quoted: &str, arguments: &str) -> String {
    format!(
        "if ({}) {{ & {quoted} {arguments} }}",
        helper_exists(quoted)
    )
}

/// The `command` of the Codex entry [`install`] writes for `event` on this
/// system. Codex takes the command string itself on every system, so this is
/// the whole of what Codex hashes and shows for the entry; the trust step
/// compares against it instead of rebuilding it (`crate::codex_trust`).
pub(crate) fn codex_command<'a>(helper: impl Into<HookTarget<'a>>, event: HookEvent) -> String {
    let helper = helper.into();
    if cfg!(windows) {
        windows_guard(helper, AgentRuntime::Codex, event)
    } else {
        posix_command(helper, AgentRuntime::Codex, event)
    }
}

/// `value` quoted for this system's own shell (PowerShell on Windows, a
/// POSIX shell elsewhere), for a command the operator is shown to type.
pub fn quote_for_shell(value: &str) -> String {
    NATIVE.single_quoted(value)
}

/// `words` as one command line for this system's own shell, each word one
/// argument: a word the shell would read as it is stays bare, any other is
/// quoted, so `sh -c 'echo a b'` keeps its three arguments.
pub fn command_line_for_shell(words: &[String]) -> String {
    command_line(NATIVE, words)
}

/// The shell this system's commands are written for: PowerShell on Windows,
/// a POSIX shell elsewhere.
pub(crate) const NATIVE: Syntax = if cfg!(windows) {
    Syntax::PowerShell
} else {
    Syntax::Posix
};

/// `words` as one command line for `syntax`, a word only of characters no
/// supported shell expands left bare. PowerShell reads a quoted first word as
/// a string rather than a command, so the line then starts with `& `.
pub(crate) fn command_line(syntax: Syntax, words: &[String]) -> String {
    let bare = |word: &String| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':'))
    };
    let line = words
        .iter()
        .map(|word| {
            if bare(word) {
                word.clone()
            } else {
                syntax.single_quoted(word)
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    match words.first() {
        Some(first) if syntax == Syntax::PowerShell && !bare(first) => format!("& {line}"),
        _ => line,
    }
}

/// The first single-quoted word of `command`, unquoted as `syntax` reads it:
/// the helper path, in the guarded command and in the bare one versions
/// before 6 wrote.
pub(crate) fn first_quoted(syntax: Syntax, command: &str) -> Option<String> {
    let start = command.find('\'')? + 1;
    let mut rest = &command[start..];
    let mut path = String::new();
    match syntax {
        Syntax::Posix => loop {
            let end = rest.find('\'')?;
            path.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix("\\''") {
                Some(after) => {
                    path.push('\'');
                    rest = after;
                }
                None => return Some(path),
            }
        },
        Syntax::PowerShell => {
            let mut characters = rest.chars().peekable();
            while let Some(character) = characters.next() {
                if !POWERSHELL_QUOTES.contains(&character) {
                    path.push(character);
                } else if characters.peek() == Some(&character) {
                    path.push(character);
                    characters.next();
                } else {
                    return Some(path);
                }
            }
            None
        }
    }
}

/// The strings of one hook a runtime runs: its `command`, then its exec-form
/// `args`, where Claude Code's Windows entry carries the guard.
fn hook_texts(hook: &Value) -> impl Iterator<Item = &str> {
    let command = hook.get("command").and_then(Value::as_str);
    let args = hook
        .get("args")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    command.into_iter().chain(args)
}

/// The version of the entries of `group` that are the installation
/// `install`'s ([`hook_is_mine`]), when it holds any.
fn group_version(group: &Value, install: Option<&str>) -> Option<u32> {
    group
        .get("hooks")?
        .as_array()?
        .iter()
        .filter(|hook| hook_is_mine(hook, install))
        .filter_map(hook_marker_version)
        .min()
}

fn hook_marker_version(hook: &Value) -> Option<u32> {
    hook_texts(hook).filter_map(marker_version_in).min()
}

/// Whether `hook` is a Hide entry the installation `install` may judge and
/// replace, by the one rule of [`crate::route::owns_entry`]: its own, and
/// for the account's own Hide one an earlier build wrote without naming any
/// or one whose helper is gone. Another installation's entry on the same
/// account is that installation's, and stays (docs/agent-hooks.md, More
/// than one Hide on an account). With no `install` (a caller that names
/// none), every Hide entry is.
pub(crate) fn hook_is_mine(hook: &Value, install: Option<&str>) -> bool {
    if hook_marker_version(hook).is_none() {
        return false;
    }
    let Some(install) = install else {
        return true;
    };
    let named = hook_install(hook);
    crate::route::owns_entry(install, named.as_deref(), || {
        hook_texts(hook)
            .filter(|text| text.contains('\''))
            .find_map(|text| first_quoted(NATIVE, text))
            .is_some_and(|helper| !Path::new(&helper).exists())
    })
}

/// Whether someone changed the command of a Hide entry: it names its
/// installation, as every entry since 2026-11 does, and is not the guard
/// around the helper's own arguments that every such build writes. A command
/// wrapped, extended or pointed elsewhere is that person's to keep or drop.
/// An entry from before names is not judged.
pub(crate) fn edited(hook: &Value) -> bool {
    if hook_install(hook).is_none() {
        return false;
    }
    !hook_texts(hook).any(|text| {
        let Some(helper) = first_quoted(NATIVE, text) else {
            return false;
        };
        let quoted = NATIVE.single_quoted(&helper);
        // No path or argument holds a NUL, so it marks where the arguments go.
        let guard = if cfg!(windows) {
            powershell_guard(&quoted, "\0")
        } else {
            posix_guard(&quoted, "\0")
        };
        let Some((start, end)) = guard.split_once('\0') else {
            return false;
        };
        text.strip_prefix(start)
            .and_then(|rest| rest.strip_prefix("hook "))
            .and_then(|rest| rest.strip_suffix(end))
            .is_some_and(|arguments| {
                arguments
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " -_@.".contains(c))
            })
    })
}

/// The installation an entry names, when it names one.
fn hook_install(hook: &Value) -> Option<String> {
    hook_texts(hook)
        .map(crate::route::install_in_command)
        .find_map(|found| found.ok().flatten())
}

/// A group can belong to several writers. Only a marked command of the
/// installation `install` ([`hook_is_mine`]) is taken; the name of another
/// installation whose entry is taken with them goes into `taken`.
/// One `spare` says true of stays.
fn strip_owned(
    groups: &mut Vec<Value>,
    install: Option<&str>,
    taken: &mut Taken,
    spare: fn(&Value) -> bool,
) -> usize {
    let mut removed = 0;
    groups.retain_mut(|group| {
        let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let before = hooks.len();
        hooks.retain(|hook| {
            if !hook_is_mine(hook, install) || spare(hook) {
                return true;
            }
            if let Some(other) =
                hook_install(hook).filter(|named| install.is_some_and(|install| install != named))
            {
                taken.insert(other);
            }
            false
        });
        let gone = before - hooks.len();
        removed += gone;
        gone == 0 || !hooks.is_empty()
    });
    removed
}

fn owned_versions(groups: &[Value], install: Option<&str>) -> Vec<u32> {
    groups
        .iter()
        .filter_map(|group| group_version(group, install))
        .collect()
}

/// The helper path recorded in the first entry of the installation
/// `install`.
fn installed_helper(hooks: &Map<String, Value>, install: Option<&str>) -> Option<String> {
    hooks
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .filter(|group| group_version(group, install).is_some())
        .filter_map(|group| group.get("hooks")?.as_array())
        .flatten()
        .filter(|hook| hook_is_mine(hook, install))
        .find_map(|hook| {
            hook_texts(hook)
                .filter(|text| text.contains('\''))
                .find_map(|text| first_quoted(NATIVE, text))
        })
}

/// The helper Hide's entries in `runtime`'s file name, when there are any.
/// The kit compares it with the helper it would install, so an entry left by
/// an app at another path is replaced rather than taken as current.
pub fn installed_helper_path<'h>(
    runtime: AgentRuntime,
    at: impl Into<AccountAt<'h>>,
    install: Option<&str>,
) -> Option<String> {
    let path = runtime.config_path(at);
    let document = read_document(&path).ok()??;
    let hooks = hooks_object(&document, &path).ok()??;
    installed_helper(hooks, install)
}

/// The common read/modify/write boundary for instrumented and guidance hooks.
/// Keep the source alongside the semantic value until replacement; rereading
/// only after mutation cannot distinguish an intervening writer's changes.
pub(crate) struct HookDocument {
    value: Value,
    source: Option<String>,
    target: Option<PathBuf>,
}

impl HookDocument {
    pub(crate) fn new(value: Value) -> Self {
        Self {
            value,
            source: None,
            target: None,
        }
    }
}

impl Deref for HookDocument {
    type Target = Value;

    fn deref(&self) -> &Value {
        &self.value
    }
}

impl DerefMut for HookDocument {
    fn deref_mut(&mut self) -> &mut Value {
        &mut self.value
    }
}

impl Serialize for HookDocument {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

// Configuration reads and all source/tree allocations have a finite input
// bound, in addition to serde_json's nesting limit. Oversized files are left
// untouched and reported through the existing installation failure surface.
pub(crate) const MAX_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn read_source(path: &Path) -> std::io::Result<Option<String>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut raw = String::new();
    file.take(MAX_DOCUMENT_BYTES + 1).read_to_string(&mut raw)?;
    if raw.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(std::io::Error::other(
            "the hook file exceeds the 16 MiB configuration limit",
        ));
    }
    Ok(Some(raw))
}

pub(crate) fn read_document(path: &Path) -> Result<Option<HookDocument>, InstallFailure> {
    let unreadable = |error: std::io::Error| InstallFailure::Unreadable {
        path: path.display().to_string(),
        detail: error.to_string(),
    };
    let target = match hide_platform::fs::identity::canonical(path) {
        Ok(target) => target,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unreadable(error)),
    };
    let Some(raw) = read_source(&target).map_err(unreadable)? else {
        return Err(unreadable(std::io::Error::other(
            "the hook file disappeared while Hide was reading it; retry",
        )));
    };
    if raw.trim().is_empty() {
        return Ok(None);
    }
    crate::lossless_json::parse(&raw)
        .map(|value| {
            Some(HookDocument {
                value,
                source: Some(raw),
                target: Some(target),
            })
        })
        .map_err(|error| InstallFailure::Unparsable {
            path: path.display().to_string(),
            detail: error.to_string(),
        })
}

fn hooks_object<'a>(
    document: &'a Value,
    path: &Path,
) -> Result<Option<&'a Map<String, Value>>, InstallFailure> {
    let Some(object) = document.as_object() else {
        return Err(InstallFailure::UnexpectedShape {
            path: path.display().to_string(),
            detail: "the document is not a JSON object".to_owned(),
        });
    };
    match object.get(HOOKS_KEY) {
        None => Ok(None),
        Some(Value::Object(hooks)) => Ok(Some(hooks)),
        Some(_) => Err(InstallFailure::UnexpectedShape {
            path: path.display().to_string(),
            detail: "\"hooks\" is not an object".to_owned(),
        }),
    }
}

pub(crate) fn hooks_object_mut<'a>(
    document: &'a mut Value,
    path: &Path,
) -> Result<&'a mut Map<String, Value>, InstallFailure> {
    let unexpected = |detail: &str| InstallFailure::UnexpectedShape {
        path: path.display().to_string(),
        detail: detail.to_owned(),
    };
    let object = document
        .as_object_mut()
        .ok_or_else(|| unexpected("the document is not a JSON object"))?;
    let entry = object
        .entry(HOOKS_KEY.to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    entry
        .as_object_mut()
        .ok_or_else(|| unexpected("\"hooks\" is not an object"))
}

fn event_array_mut<'a>(
    hooks: &'a mut Map<String, Value>,
    event: HookEvent,
    path: &Path,
) -> Result<&'a mut Vec<Value>, InstallFailure> {
    let entry = hooks
        .entry(event.name().to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    entry
        .as_array_mut()
        .ok_or_else(|| InstallFailure::UnexpectedShape {
            path: path.display().to_string(),
            detail: format!("\"hooks.{}\" is not an array", event.name()),
        })
}

/// Writes through a temporary file beside the file it replaces, so a failure
/// part way through leaves the operator's original file intact. The file
/// keeps its permission bits, because a settings file kept at 0600 can hold
/// tokens, and a new one is 0600. A settings file that is a link, as a
/// dotfile manager makes it, is written where the link leads, so the link
/// stays the operator's.
pub(crate) fn write_document(path: &Path, document: &HookDocument) -> Result<(), InstallFailure> {
    let failure = |detail: String| InstallFailure::NotWritable {
        path: path.display().to_string(),
        detail,
    };
    let target = match hide_platform::fs::identity::canonical(path) {
        Ok(real) => real,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
                return Err(failure(
                    "the settings symlink has no existing target; repair it and retry".to_owned(),
                ));
            }
            path.to_path_buf()
        }
        Err(error) => return Err(failure(error.to_string())),
    };
    if document
        .target
        .as_ref()
        .is_some_and(|original| original != &target)
    {
        return Err(failure(
            "the settings symlink changed while Hide was editing it; retry".to_owned(),
        ));
    }
    let serialized = if let Some(source) = &document.source {
        crate::lossless_json::rewrite(source, &document.value)
            .map_err(|error| failure(error.to_string()))?
    } else {
        let mut serialized = serde_json::to_string_pretty(&document.value)
            .map_err(|error| failure(error.to_string()))?;
        serialized.push('\n');
        serialized
    };
    if serialized.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(failure(
            "the edited hook file exceeds the 16 MiB configuration limit".to_owned(),
        ));
    }
    // The kit already holds its account lock across this whole operation.
    // This comparison also refuses an observed edit by a noncooperating
    // writer, but is not an OS compare-and-swap against an external writer
    // racing the atomic replacement after this check.
    let current = read_source(&target).map_err(|error| failure(error.to_string()))?;
    let unchanged = match (&document.source, &current) {
        (Some(before), Some(current)) => before == current,
        (None, current) => current
            .as_ref()
            .is_none_or(|source| source.trim().is_empty()),
        _ => false,
    };
    if !unchanged {
        return Err(failure(
            "the hook file changed while Hide was editing it; retry".to_owned(),
        ));
    }
    let parent = target
        .parent()
        .ok_or_else(|| failure("the path has no parent directory".to_owned()))?;
    fs::create_dir_all(parent).map_err(|error| failure(error.to_string()))?;
    hide_platform::fs::atomic::write_file(
        &target,
        serialized.as_bytes(),
        hide_platform::fs::Access::KeepOrPrivate,
    )
    .map(drop)
    .map_err(|error| failure(error.to_string()))
}

#[cfg(test)]
/// The commands of a PowerShell `guard` other than the helper at `helper`,
/// a `[Type]::Method` call and a test of a variable: what it would start
/// or load besides the helper.
pub(crate) fn powershell_commands(guard: &str, helper: &Path) -> Vec<String> {
    hide_shell::simple_commands(guard, Syntax::PowerShell)
        .into_iter()
        .filter_map(|words| words.into_iter().next())
        .filter(|first| {
            first.as_str() != helper.to_str().unwrap()
                && !first.starts_with('[')
                && !first.starts_with('$')
                && first != "exit"
        })
        .collect()
}

#[cfg(test)]
/// The strings `after` holds beyond those `before` held, every one of which
/// must still be there, an entry's command among them: what a pass added to
/// a settings file, and that it rewrote nothing of what was there. Whole
/// strings are compared and no path is looked for in the file, because a
/// path is spelled there as its system and shell write it.
pub(crate) fn strings_added(before: &Value, after: &Value) -> Vec<String> {
    fn strings(value: &Value, into: &mut Vec<String>) {
        match value {
            Value::String(text) => into.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| strings(item, into)),
            Value::Object(fields) => fields.values().for_each(|field| strings(field, into)),
            _ => {}
        }
    }
    let (mut kept, mut left) = (Vec::new(), Vec::new());
    strings(before, &mut kept);
    strings(after, &mut left);
    for text in kept {
        let at = left
            .iter()
            .position(|held| *held == text)
            .unwrap_or_else(|| panic!("the file no longer holds {text}"));
        left.swap_remove(at);
    }
    left
}

#[cfg(test)]
#[path = "install/byte_contract_tests.rs"]
mod byte_contract_tests;

#[cfg(test)]
#[path = "install/source_conflict_tests.rs"]
mod source_conflict_tests;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_command_line_keeps_each_word_one_argument_in_both_shells() {
        let words = |line: &[&str]| {
            line.iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let call = words(&["sh", "-c", "echo a b", "it's", ""]);
        assert_eq!(
            command_line(Syntax::Posix, &call),
            r#"sh -c 'echo a b' 'it'\''s' ''"#
        );
        assert_eq!(
            command_line(Syntax::PowerShell, &call),
            "sh -c 'echo a b' 'it''s' ''"
        );
        // Words no shell expands stay as typed.
        let plain = words(&["npm", "run", "dev", "./src/a.ts", "--port", "3000"]);
        assert_eq!(
            command_line(Syntax::Posix, &plain),
            "npm run dev ./src/a.ts --port 3000"
        );
        assert_eq!(
            command_line(Syntax::PowerShell, &plain),
            "npm run dev ./src/a.ts --port 3000"
        );
        // A program path with a space is still the command in PowerShell.
        let spaced = words(&["/opt/my tools/run", "$HOME"]);
        assert_eq!(
            command_line(Syntax::Posix, &spaced),
            "'/opt/my tools/run' '$HOME'"
        );
        assert_eq!(
            command_line(Syntax::PowerShell, &spaced),
            "& '/opt/my tools/run' '$HOME'"
        );
    }

    #[test]
    fn hide_can_take_out_its_own_entries_after_the_helper_they_name_is_gone() {
        let fixture = Fixture::new("helper-gone");
        let runtime = AgentRuntime::ClaudeCode;
        fs::create_dir_all(runtime.home_directory(fixture.home())).unwrap();
        let helper = fixture
            .home()
            .join("hide.app/Contents/Resources/hide-agent-hooks");
        fs::create_dir_all(helper.parent().unwrap()).unwrap();
        fs::write(&helper, b"binary").unwrap();
        install(runtime, fixture.home(), &helper).unwrap();

        // The build directory goes away, which is the whole incident.
        fs::remove_file(&helper).unwrap();
        let diagnosed = crate::Diagnosis::read(fixture.home(), std::ffi::OsStr::new(""));
        let row = diagnosed
            .runtimes
            .iter()
            .find(|row| row.runtime == runtime)
            .expect("the runtime is diagnosed");
        assert!(
            matches!(
                row.status,
                HookStatus::Failed {
                    reason: InstallFailure::HelperMissing { .. }
                }
            ),
            "got {:?}",
            row.status
        );
        assert!(
            row.offers_removal(),
            "the operator can take out entries whose helper is gone"
        );

        // And removal works without the binary, because it reads the file.
        let outcome = remove(runtime, fixture.home(), None).unwrap();
        assert!(outcome.changed);
        assert_eq!(outcome.removed_entries, runtime.events().count());
        assert!(matches!(
            status(runtime, fixture.home(), None),
            HookStatus::NotInstalled
        ));
    }

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "hide-agent-hooks-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|value| value.as_nanos())
                    .unwrap_or_default()
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join(".claude")).unwrap();
            fs::create_dir_all(root.join(".codex")).unwrap();
            Self(root)
        }

        fn home(&self) -> &Path {
            &self.0
        }

        fn write(&self, runtime: AgentRuntime, body: &str) {
            fs::write(runtime.config_path(self.home()), body).unwrap();
        }

        fn read(&self, runtime: AgentRuntime) -> Value {
            let raw = fs::read_to_string(runtime.config_path(self.home())).unwrap();
            serde_json::from_str(&raw).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn helper(fixture: &Fixture) -> PathBuf {
        let path = fixture.home().join(crate::HELPER_BINARY_NAME);
        fs::write(&path, "#!/bin/sh\n").unwrap();
        path
    }

    /// The occupied array is the whole reason this crate exists: two other
    /// tools already sit on `SubagentStart` (PRD D-26).
    const OCCUPIED: &str = r#"{
      "model": "opus",
      "hooks": {
        "SubagentStart": [
          {"hooks": [{"type": "command", "command": "/opt/principles/inject.sh SubagentStart", "timeout": 5}]},
          {"hooks": [{"type": "command", "command": "/opt/other-tool/codex-hook.sh", "timeout": 10}]}
        ],
        "Stop": [
          {"hooks": [{"type": "command", "command": "/opt/checkpoint.sh"}]}
        ]
      }
    }"#;

    #[test]
    fn installing_appends_and_leaves_every_other_tools_entry_exactly_as_it_was() {
        let fixture = Fixture::new("append");
        fixture.write(AgentRuntime::Codex, OCCUPIED);
        let before = fixture.read(AgentRuntime::Codex);

        let outcome = install(AgentRuntime::Codex, fixture.home(), &helper(&fixture)).unwrap();
        assert!(outcome.changed);
        assert_eq!(outcome.preserved_entries, 3);

        let after = fixture.read(AgentRuntime::Codex);
        for event in ["SubagentStart", "Stop"] {
            let original = before["hooks"][event].as_array().unwrap();
            let current = after["hooks"][event].as_array().unwrap();
            assert_eq!(
                current.len(),
                original.len() + 1,
                "{event} gained one entry"
            );
            assert_eq!(
                &current[..original.len()],
                original.as_slice(),
                "{event} kept its own"
            );
        }
        assert_eq!(after["model"], before["model"], "unrelated keys survive");
        assert!(after["hooks"]["SessionStart"].as_array().unwrap().len() == 1);
        assert!(after["hooks"]["SubagentStop"].as_array().unwrap().len() == 1);
        let session_start_command = after["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert!(session_start_command.contains("--runtime codex"));
        assert!(session_start_command.contains("--memory-injection"));
        assert!(session_start_command.contains("--source hide-subagents@13"));
        let guard = if cfg!(windows) {
            "if ([System.IO.File]::Exists('"
        } else {
            "if [ -x '"
        };
        assert!(
            session_start_command.starts_with(guard),
            "the command runs the helper only while it is there"
        );
    }

    /// The unbound command bytes on macOS and Linux. Changing them makes
    /// every installed entry read as another build's, so they are pinned as
    /// independent literals, quote escaping included.
    #[test]
    fn the_posix_entry_is_exactly_what_macos_and_linux_have_installed() {
        let helper =
            Path::new("/Users/example/o'brien/hide.app/Contents/Resources/hide-agent-hooks");
        let pinned = [
            (
                AgentRuntime::ClaudeCode,
                HookEvent::SessionStart,
                r#"{"type":"command","command":"if [ -x '/Users/example/o'\\''brien/hide.app/Contents/Resources/hide-agent-hooks' ]; then exec '/Users/example/o'\\''brien/hide.app/Contents/Resources/hide-agent-hooks' hook --runtime claude-code --event SessionStart --memory-injection --source hide-subagents@13; fi","timeout":8}"#,
            ),
            (
                AgentRuntime::Codex,
                HookEvent::Stop,
                r#"{"type":"command","command":"if [ -x '/Users/example/o'\\''brien/hide.app/Contents/Resources/hide-agent-hooks' ]; then exec '/Users/example/o'\\''brien/hide.app/Contents/Resources/hide-agent-hooks' hook --runtime codex --event Stop --memory-injection --source hide-subagents@13; fi","timeout":8}"#,
            ),
        ];
        for (runtime, event, bytes) in pinned {
            let written = posix_hook(helper, runtime, event);
            assert_eq!(serde_json::to_string(&written).unwrap(), bytes);
            let command = written["command"].as_str().unwrap();
            assert_eq!(
                first_quoted(Syntax::Posix, command).as_deref(),
                helper.to_str()
            );
        }
        if !cfg!(windows) {
            assert_eq!(
                hook_group(helper, AgentRuntime::Codex, HookEvent::Stop),
                serde_json::json!({ "hooks": [posix_hook(helper, AgentRuntime::Codex, HookEvent::Stop)] })
            );
        }
    }

    /// with-hide/hide-private#318: a Windows guard runs no command but the
    /// helper. Read as PowerShell reads it, each of its commands is the
    /// helper, a .NET call or a variable's test; a cmdlet (`Test-Path`), whose
    /// first use loads its module, would be a command of its own.
    #[test]
    fn a_windows_guard_calls_no_cmdlet() {
        let helper = Path::new("C:\\kit path\\it's\\hide-agent-hooks.exe");
        for runtime in AgentRuntime::ALL {
            for event in runtime.events() {
                let guard = windows_guard(helper, runtime, event);
                assert_eq!(
                    super::powershell_commands(&guard, helper),
                    Vec::<String>::new(),
                    "{runtime:?} {event:?}: {guard}"
                );
            }
        }
    }

    /// Windows: Claude Code's entry runs PowerShell in exec form, Codex's
    /// command is the PowerShell guard its session shell runs. A path with
    /// a space, a quote and a typographic quote PowerShell also takes for
    /// one is read back as it was written, and the marker is found in
    /// either shape.
    #[test]
    fn the_windows_entries_are_powershell_guards_hide_reads_back() {
        let helper = Path::new("C:\\Users\\example\\a b'c\\it\u{2019}s\\hide-agent-hooks.exe");
        let quoted = "'C:\\Users\\example\\a b''c\\it\u{2019}\u{2019}s\\hide-agent-hooks.exe'";
        let guard = |runtime: &str| {
            format!(
                "if ([System.IO.File]::Exists({quoted})) {{ & {quoted} hook --runtime {runtime} --event Stop --memory-injection --source hide-subagents@13 }}"
            )
        };
        let codex = windows_hook(helper, AgentRuntime::Codex, HookEvent::Stop);
        assert_eq!(
            codex,
            serde_json::json!({ "type": "command", "command": guard("codex"), "timeout": 8 })
        );
        let claude = windows_hook(helper, AgentRuntime::ClaudeCode, HookEvent::Stop);
        assert_eq!(
            claude,
            serde_json::json!({
                "type": "command",
                "command": "powershell.exe",
                "args": ["-NoProfile", "-NonInteractive", "-Command", guard("claude-code")],
                "timeout": 8,
            })
        );
        for hook in [claude, codex] {
            let group = serde_json::json!({ "hooks": [hook] });
            assert_eq!(
                group_version(&group, None),
                Some(crate::runtime::HOOK_ENTRY_VERSION)
            );
            let text = hook_texts(&group["hooks"][0])
                .find(|text| text.contains('\''))
                .unwrap();
            assert_eq!(
                first_quoted(Syntax::PowerShell, text).as_deref(),
                helper.to_str()
            );
        }
        if cfg!(windows) {
            assert_eq!(
                hook_group(helper, AgentRuntime::Codex, HookEvent::Stop),
                serde_json::json!({ "hooks": [windows_hook(helper, AgentRuntime::Codex, HookEvent::Stop)] })
            );
        }
    }

    #[test]
    fn installing_the_same_thing_twice_leaves_one_entry_per_event() {
        let fixture = Fixture::new("idempotent");
        fixture.write(AgentRuntime::Codex, OCCUPIED);
        let path = helper(&fixture);
        install(AgentRuntime::Codex, fixture.home(), &path).unwrap();
        let first = fixture.read(AgentRuntime::Codex);
        let second_outcome = install(AgentRuntime::Codex, fixture.home(), &path).unwrap();
        assert!(
            !second_outcome.changed,
            "a converged install writes nothing"
        );
        assert_eq!(fixture.read(AgentRuntime::Codex), first);
        for event in AgentRuntime::Codex.events() {
            let groups = first["hooks"][event.name()].as_array().unwrap();
            assert_eq!(
                owned_versions(groups, None).len(),
                1,
                "{} has one Hide entry",
                event.name()
            );
        }
    }

    #[test]
    fn the_codex_command_the_trust_step_expects_is_what_install_writes() {
        // Codex hashes the command string it finds in the file, so the trust
        // step recognises Hide's entry by `codex_command` alone: on every
        // system it must be exactly what `install` wrote for each event, with
        // the matcher `hook_matcher` names.
        let fixture = Fixture::new("codex-command");
        let path = helper(&fixture);
        install(AgentRuntime::Codex, fixture.home(), &path).unwrap();
        let written = fixture.read(AgentRuntime::Codex);
        for event in AgentRuntime::Codex.events() {
            let group = &written["hooks"][event.name()][0];
            assert_eq!(
                group["hooks"][0]["command"],
                codex_command(&path, event),
                "{}",
                event.name()
            );
            assert_eq!(
                group.get("matcher").and_then(Value::as_str),
                hook_matcher(AgentRuntime::Codex, event),
                "{}",
                event.name()
            );
        }
    }

    /// Another tool's `PreToolUse` entries, which the guard's event shares.
    const OTHER_PRE_TOOL_USE: &str = r#"{
      "hooks": {
        "PreToolUse": [
          {"matcher": "Bash", "hooks": [{"type": "command", "command": "/opt/guard/root-only.sh", "timeout": 10}]},
          {"hooks": [{"type": "command", "command": "/opt/audit/every-tool.sh"}]}
        ]
      }
    }"#;

    #[test]
    fn the_guard_entry_reaches_every_claude_tool_and_codex_shell_and_questions_and_asks_for_no_memory()
     {
        for runtime in AgentRuntime::ALL {
            let fixture = Fixture::new("guard-entry");
            install(runtime, fixture.home(), &helper(&fixture)).unwrap();
            let written = fixture.read(runtime);
            let group = &written["hooks"]["PreToolUse"][0];
            match runtime {
                AgentRuntime::ClaudeCode => assert!(group.get("matcher").is_none(), "{group}"),
                AgentRuntime::Codex => assert_eq!(
                    group["matcher"],
                    "Bash|request_user_input|request_user_input_async|apply_patch|Edit|Write"
                ),
            }
            let hook = &group["hooks"][0];
            let text = hook_texts(hook).collect::<Vec<_>>().join(" ");
            assert!(text.contains("--event PreToolUse"), "{text}");
            assert!(!text.contains("--memory-injection"), "{text}");
            assert!(text.contains(&hook_source_id()), "{text}");
            // The other five events keep the form version 6 wrote.
            let start = hook_texts(&written["hooks"]["SessionStart"][0]["hooks"][0])
                .collect::<Vec<_>>()
                .join(" ");
            assert!(start.contains("--memory-injection"), "{start}");
            assert!(written["hooks"]["SessionStart"][0].get("matcher").is_none());
        }
    }

    #[test]
    fn installing_beside_another_tools_pre_tool_use_entries_keeps_them_and_converges() {
        for runtime in AgentRuntime::ALL {
            let fixture = Fixture::new("guard-shared");
            fixture.write(runtime, OTHER_PRE_TOOL_USE);
            let path = helper(&fixture);
            let first = install(runtime, fixture.home(), &path).unwrap();
            assert!(first.changed);
            let after = fixture.read(runtime);
            let groups = after["hooks"]["PreToolUse"].as_array().unwrap();
            assert_eq!(groups.len(), 3, "two of theirs and one of Hide's");
            assert_eq!(groups[0]["hooks"][0]["command"], "/opt/guard/root-only.sh");
            assert_eq!(groups[1]["hooks"][0]["command"], "/opt/audit/every-tool.sh");
            assert!(group_version(&groups[2], None).is_some());
            let second = install(runtime, fixture.home(), &path).unwrap();
            assert!(!second.changed, "a second install writes nothing");
            assert_eq!(fixture.read(runtime), after);
            let removed = remove(runtime, fixture.home(), None).unwrap();
            assert_eq!(removed.removed_entries, runtime.events().count());
            let left = fixture.read(runtime);
            assert_eq!(
                left["hooks"]["PreToolUse"].as_array().unwrap().len(),
                2,
                "only Hide's entry left with the guard, theirs stay"
            );
        }
    }

    #[test]
    fn a_file_with_the_five_earlier_events_reads_outdated_until_the_guard_is_added() {
        // What every machine that installed Hide before the guard has.
        for runtime in AgentRuntime::ALL {
            let fixture = Fixture::new("guard-upgrade");
            let path = helper(&fixture);
            install(runtime, fixture.home(), &path).unwrap();
            let mut document = fixture.read(runtime);
            document["hooks"]
                .as_object_mut()
                .unwrap()
                .remove("PreToolUse");
            fixture.write(runtime, &serde_json::to_string_pretty(&document).unwrap());
            assert!(
                matches!(status(runtime, fixture.home(), None), HookStatus::Outdated { version } if version == crate::runtime::HOOK_ENTRY_VERSION),
                "{runtime:?}"
            );
            install(runtime, fixture.home(), &path).unwrap();
            assert!(matches!(
                status(runtime, fixture.home(), None),
                HookStatus::Installed { .. }
            ));
        }
    }

    #[test]
    fn an_entry_written_with_an_earlier_matcher_reads_outdated_until_it_is_rewritten() {
        // What every Codex machine that installed Hide before
        // `request_user_input_async` has: Codex matches a tool by its whole
        // name (measured 2026-10-15, codex-cli 0.162.1), so `request_user_input`
        // never selects the async tool.
        for runtime in AgentRuntime::ALL {
            let fixture = Fixture::new("matcher-upgrade");
            let path = helper(&fixture);
            install(runtime, fixture.home(), &path).unwrap();
            let mut document = fixture.read(runtime);
            // Claude Code's entry selected eight tools before it took every
            // tool, so an approval of any other tool cleared.
            let current = hook_matcher(runtime, HookEvent::PreToolUse);
            let earlier = match runtime {
                AgentRuntime::ClaudeCode => {
                    "Bash|AskUserQuestion|ExitPlanMode|Edit|Write|MultiEdit|NotebookEdit|Read"
                }
                AgentRuntime::Codex => "Bash|request_user_input",
            };
            document["hooks"]["PreToolUse"][0]["matcher"] = Value::from(earlier);
            fixture.write(runtime, &serde_json::to_string_pretty(&document).unwrap());
            assert!(
                matches!(
                    status(runtime, fixture.home(), None),
                    HookStatus::Outdated { version } if version == crate::runtime::HOOK_ENTRY_VERSION
                ),
                "{runtime:?}"
            );
            install(runtime, fixture.home(), &path).unwrap();
            assert!(
                matches!(
                    status(runtime, fixture.home(), None),
                    HookStatus::Installed { .. }
                ),
                "{runtime:?}"
            );
            assert_eq!(
                fixture.read(runtime)["hooks"]["PreToolUse"][0]
                    .get("matcher")
                    .and_then(Value::as_str),
                current
            );
        }
    }

    #[test]
    fn a_file_that_does_not_parse_is_never_written() {
        let fixture = Fixture::new("unparsable");
        let broken = "{\"hooks\": {\"Stop\": [ } ";
        fixture.write(AgentRuntime::Codex, broken);
        let error = install(AgentRuntime::Codex, fixture.home(), &helper(&fixture)).unwrap_err();
        assert!(matches!(error, InstallFailure::Unparsable { .. }));
        assert_eq!(
            fs::read_to_string(AgentRuntime::Codex.config_path(fixture.home())).unwrap(),
            broken,
            "the operator's bytes are untouched"
        );
        assert!(matches!(
            status(AgentRuntime::Codex, fixture.home(), None),
            HookStatus::Failed {
                reason: InstallFailure::Unparsable { .. }
            }
        ));
    }

    #[test]
    fn removal_takes_only_hides_entries_and_leaves_the_events_it_did_not_empty() {
        let fixture = Fixture::new("remove");
        fixture.write(AgentRuntime::Codex, OCCUPIED);
        install(AgentRuntime::Codex, fixture.home(), &helper(&fixture)).unwrap();

        let outcome = remove(AgentRuntime::Codex, fixture.home(), None).unwrap();
        assert!(outcome.changed);
        assert_eq!(
            outcome.removed_entries,
            AgentRuntime::Codex.events().count()
        );
        assert_eq!(outcome.preserved_entries, 3);

        let after = fixture.read(AgentRuntime::Codex);
        let subagent_start = after["hooks"]["SubagentStart"].as_array().unwrap();
        assert_eq!(subagent_start.len(), 2);
        assert!(
            subagent_start[0]["hooks"][0]["command"]
                .as_str()
                .unwrap()
                .contains("inject.sh")
        );
        assert_eq!(after["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert!(
            after["hooks"].get("SessionStart").is_none(),
            "an event Hide emptied is dropped"
        );
        assert!(matches!(
            status(AgentRuntime::Codex, fixture.home(), None),
            HookStatus::NotInstalled
        ));
    }

    #[test]
    fn a_missing_runtime_directory_is_reported_rather_than_created() {
        let fixture = Fixture::new("absent");
        fs::remove_dir_all(fixture.home().join(".codex")).unwrap();
        assert_eq!(
            status(AgentRuntime::Codex, fixture.home(), None),
            HookStatus::RuntimeAbsent
        );
        assert!(!AgentRuntime::Codex.config_path(fixture.home()).exists());
    }

    #[test]
    fn an_older_marker_version_reads_as_outdated() {
        let fixture = Fixture::new("outdated");
        let helper_path = helper(&fixture);
        let quoted = NATIVE.single_quoted(&helper_path.display().to_string());
        let mut document = serde_json::json!({ "hooks": {} });
        for event in AgentRuntime::Codex.events() {
            document["hooks"][event.name()] = serde_json::json!([{
                "hooks": [{
                    "type": "command",
                    "command": format!("{quoted} hook --event {} --source hide-subagents@0", event.name()),
                }]
            }]);
        }
        fixture.write(AgentRuntime::Codex, &document.to_string());
        assert_eq!(
            status(AgentRuntime::Codex, fixture.home(), None),
            HookStatus::Outdated { version: 0 }
        );
    }

    #[test]
    fn an_entry_whose_helper_is_gone_is_a_failure_not_a_healthy_install() {
        let fixture = Fixture::new("helper-gone");
        let helper_path = helper(&fixture);
        install(AgentRuntime::Codex, fixture.home(), &helper_path).unwrap();
        fs::remove_file(&helper_path).unwrap();
        assert!(matches!(
            status(AgentRuntime::Codex, fixture.home(), None),
            HookStatus::Failed {
                reason: InstallFailure::HelperMissing { .. }
            }
        ));
    }

    /// A guest's installation owns only the entries that carry its own name
    /// ([`crate::route::owns_entry`]). One an earlier build of the account's
    /// own Hide wrote without naming an installation is not the guest's to
    /// replace or take out, not even with its helper gone: the guest's pass
    /// adds its own beside it, and its removal takes its own alone.
    #[test]
    fn a_guests_installation_leaves_an_entry_that_names_no_installation() {
        for runtime in [AgentRuntime::ClaudeCode, AgentRuntime::Codex] {
            let fixture = Fixture::new("guest-nameless");
            let own = helper(&fixture);
            install(runtime, fixture.home(), &own).unwrap();
            assert!(
                matches_install(runtime, fixture.home(), &own),
                "{runtime:?}"
            );
            let before = fixture.read(runtime);

            let state = fixture.home().join("state");
            let root = state.join("g").join("0123456789abcdef").join("i");
            let guest_helper = root.join("current").join(crate::HELPER_BINARY_NAME);
            fs::create_dir_all(guest_helper.parent().unwrap()).unwrap();
            fs::write(&guest_helper, "#!/bin/sh\n").unwrap();
            let name = crate::route::install_of_guest_root(&root);
            let guest = HookTarget::new(&guest_helper, &state)
                .unwrap()
                .of_install(&name)
                .unwrap();
            // The account's own Hide would take an entry over once its
            // helper is gone; a guest does not.
            fs::remove_file(&own).unwrap();

            install(runtime, fixture.home(), guest).unwrap();
            // Everything the file held is still there, and the guest's own
            // entries are beside it.
            let added = strings_added(&before, &fixture.read(runtime));
            assert!(!added.is_empty(), "{runtime:?}");
            assert!(
                matches_install(runtime, fixture.home(), guest),
                "{runtime:?}"
            );

            let removed = remove(runtime, fixture.home(), Some(&name)).unwrap();
            assert!(removed.removed_entries > 0, "{runtime:?}");
            assert_eq!(fixture.read(runtime), before, "{runtime:?}");
        }
    }

    /// An installation that leaves an account takes out every entry it wrote
    /// as this system's guard writes it, a helper whose path the shell quotes
    /// included, and keeps one whose command someone changed, counted.
    #[test]
    fn an_installation_that_leaves_keeps_an_entry_someone_changed() {
        for runtime in [AgentRuntime::ClaudeCode, AgentRuntime::Codex] {
            let fixture = Fixture::new("leaves-changed");
            let helper = fixture
                .home()
                .join("it's here")
                .join(crate::HELPER_BINARY_NAME);
            fs::create_dir_all(helper.parent().unwrap()).unwrap();
            fs::write(&helper, "#!/bin/sh\n").unwrap();
            let state = fixture.home().join("state");
            let app = crate::route::APP_INSTALL;
            let target = HookTarget::new(&helper, &state)
                .unwrap()
                .of_install(app)
                .unwrap();
            let leave = || remove_unedited(runtime, fixture.home(), Some(app), |_| Ok(())).unwrap();

            install(runtime, fixture.home(), target).unwrap();
            let untouched = leave();
            assert!(untouched.removed_entries > 1, "{runtime:?}");
            assert_eq!(untouched.edited_entries, 0, "{runtime:?}");

            install(runtime, fixture.home(), target).unwrap();
            let mut document = fixture.read(runtime);
            let entry = &mut document["hooks"]["Stop"][0]["hooks"][0];
            // Claude Code's entry on Windows names PowerShell and gives it
            // the guard as an argument; every other is the guard itself.
            let guard = if entry["args"].is_array() {
                &mut entry["args"][3]
            } else {
                &mut entry["command"]
            };
            let changed = format!("echo stopping; {}", guard.as_str().unwrap());
            *guard = Value::from(changed.clone());
            fixture.write(runtime, &document.to_string());
            for removed in [untouched.removed_entries - 1, 0] {
                let left = leave();
                assert_eq!(left.removed_entries, removed, "{runtime:?}");
                assert_eq!(left.edited_entries, 1, "{runtime:?}");
            }
            let kept = strings_added(&Value::Null, &fixture.read(runtime));
            assert!(kept.contains(&changed), "{runtime:?}: {kept:?}");
        }
    }

    /// The command as `/bin/sh -c` runs it, which is how both runtimes run a
    /// command hook on Unix.
    #[cfg(unix)]
    fn run_hook_command(command: &str) -> std::process::ExitStatus {
        std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(command)
            .stdin(std::process::Stdio::null())
            .status()
            .unwrap()
    }

    /// The guard is shell syntax and the helper here is a shell script, so
    /// this runs where `/bin/sh` does.
    #[cfg(unix)]
    #[test]
    fn a_hook_whose_helper_is_gone_succeeds_and_one_that_is_there_runs() {
        let fixture = Fixture::new("guard");
        // A quote in the folder name is the case the path reader must undo.
        let helper = fixture
            .home()
            .join("it's here")
            .join(crate::HELPER_BINARY_NAME);
        install(AgentRuntime::Codex, fixture.home(), &helper).unwrap();
        assert_eq!(
            installed_helper_path(AgentRuntime::Codex, fixture.home(), None).as_deref(),
            Some(helper.to_str().unwrap()),
            "the path is read back from the guarded command"
        );
        let command = fixture.read(AgentRuntime::Codex)["hooks"]["Stop"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .to_owned();

        // The app was moved to the Trash: the agent's turn goes on (B3).
        assert!(run_hook_command(&command).success());

        let ran = fixture.home().join("ran");
        fs::create_dir_all(helper.parent().unwrap()).unwrap();
        fs::write(
            &helper,
            format!("#!/bin/sh\nprintf '%s' \"$*\" > '{}'\n", ran.display()),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(run_hook_command(&command).success());
        let arguments = fs::read_to_string(&ran).unwrap();
        assert!(
            arguments.starts_with("hook --runtime codex --event Stop"),
            "{arguments}"
        );
    }

    /// A settings file can hold tokens, and a dotfile manager can own it as
    /// a link: installing and removing keep its permissions and its link.
    #[test]
    fn installing_and_removing_keep_the_files_permissions_and_its_link() {
        use hide_platform::fs::link;
        use hide_platform::fs::permissions::Permissions;
        let kept = |path: &Path| Permissions::of(&fs::File::open(path).unwrap()).unwrap();
        let fixture = Fixture::new("mode-link");
        let claude = AgentRuntime::ClaudeCode.config_path(fixture.home());
        fixture.write(AgentRuntime::ClaudeCode, OCCUPIED);
        let dotfiles = fixture.home().join("dotfiles");
        fs::create_dir_all(&dotfiles).unwrap();
        let real = dotfiles.join("hooks.json");
        fs::write(&real, OCCUPIED).unwrap();
        // The permissions that matter are the mode bits, and only Unix has
        // them; elsewhere the files keep what the system gave them.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&claude, fs::Permissions::from_mode(0o600)).unwrap();
            fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        }
        let codex = AgentRuntime::Codex.config_path(fixture.home());
        match link::create_link(&real, &codex) {
            Ok(()) => {}
            // A Windows account with neither the privilege nor Developer
            // Mode cannot make the link this test needs.
            Err(error) if link::needs_privilege(&error) => return,
            Err(error) => panic!("{error}"),
        }
        let (claude_before, real_before) = (kept(&claude), kept(&real));
        #[cfg(unix)]
        {
            assert_eq!(claude_before.unix_mode(), Some(0o600));
            assert_eq!(real_before.unix_mode(), Some(0o640));
        }

        for runtime in [AgentRuntime::ClaudeCode, AgentRuntime::Codex] {
            assert!(
                install(runtime, fixture.home(), &helper(&fixture))
                    .unwrap()
                    .changed
            );
        }
        assert_eq!(kept(&claude), claude_before);
        assert!(link::is_link_to(&codex, &real));
        assert_eq!(kept(&real), real_before);
        assert!(
            fs::read_to_string(&real)
                .unwrap()
                .contains(crate::HELPER_BINARY_NAME)
        );

        for runtime in [AgentRuntime::ClaudeCode, AgentRuntime::Codex] {
            remove(runtime, fixture.home(), None).unwrap();
        }
        assert_eq!(kept(&claude), claude_before);
        assert!(link::is_link_to(&codex, &real));
        assert_eq!(
            fixture.read(AgentRuntime::Codex),
            serde_json::from_str::<Value>(OCCUPIED).unwrap()
        );
    }

    #[test]
    fn a_runtime_with_no_config_file_yet_installs_into_a_new_one() {
        let fixture = Fixture::new("fresh");
        assert_eq!(
            status(AgentRuntime::ClaudeCode, fixture.home(), None),
            HookStatus::NotInstalled
        );
        install(AgentRuntime::ClaudeCode, fixture.home(), &helper(&fixture)).unwrap();
        assert_eq!(
            status(AgentRuntime::ClaudeCode, fixture.home(), None),
            HookStatus::Installed {
                version: crate::runtime::HOOK_ENTRY_VERSION
            }
        );
    }
}
