//! Hide's entries in each agent runtime's hook file, through
//! `hide-agent-hooks`, which owns the file format and the rule that another
//! tool's entry is never rewritten (D-15).
//!
//! The entry runs `<kit_dir>/hide-agent-hooks` (`.exe` on Windows) and exits
//! quietly when that file is gone (D-11), so it points at the kit folder that
//! outlives a build: the app bundle on this Mac, the helper root's `current`
//! on a device.

use std::path::{Path, PathBuf};

use hide_agent_hooks::account::AccountAt;
use hide_agent_hooks::route::HookTarget;
use hide_agent_hooks::{AgentRuntime, HookStatus, InstallFailure};

use crate::{KitTarget, Observed, PartCause, Reason, RemoveOutcome};

fn helper(target: &KitTarget) -> PathBuf {
    target.kit_dir.join(hide_agent_hooks::HELPER_BINARY_NAME)
}

/// The hook in the account `at`: the default account under the target's
/// home, or a profile's.
pub(crate) fn observe(target: &KitTarget, runtime: AgentRuntime, at: AccountAt<'_>) -> Observed {
    let wanted = helper(target);
    let state = crate::layout::state_dir_from_process(&target.home);
    let hook_target =
        match HookTarget::new(&wanted, &state).and_then(|hook| hook.of_install(&target.install)) {
            Ok(target) => target,
            Err(reason) => return Observed::Blocked(Reason::not_changed(reason)),
        };
    let install = Some(target.install.as_str());
    let status = hide_agent_hooks::install::status(runtime, at, install);
    let observed = match status {
        HookStatus::RuntimeAbsent => {
            return Observed::Absent(Reason::new(
                PartCause::AgentAbsent,
                format!("{} is not set up on this machine", runtime.label()),
            ));
        }
        // Reading a file never says Off: the kit's record does (`HookStatus::Off`).
        HookStatus::NotInstalled | HookStatus::Off
            if hide_agent_hooks::install::others_hold(runtime, at, install) =>
        {
            Observed::Taken
        }
        HookStatus::NotInstalled | HookStatus::Off => Observed::Missing,
        HookStatus::Outdated { version } => Observed::Stale(Reason::new(
            PartCause::OlderVersion,
            format!(
                "version {version} of the hook is there; this build writes version {}",
                hide_agent_hooks::HOOK_ENTRY_VERSION
            ),
        )),
        HookStatus::Failed {
            reason: InstallFailure::HelperMissing { helper, .. },
        } => Observed::Stale(Reason::with(
            PartCause::HelperGone,
            helper.clone(),
            format!("the hook points at {helper}, which is gone"),
        )),
        HookStatus::Failed { reason } => {
            return Observed::Blocked(Reason::new(PartCause::Unreadable, reason.message()));
        }
        HookStatus::Installed { .. } => {
            match hide_agent_hooks::installed_helper_path(runtime, at, install) {
                Some(found) if Path::new(&found) == wanted => {
                    if hide_agent_hooks::install::matches_install(runtime, at, hook_target) {
                        Observed::Current
                    } else if HookTarget::new(&wanted, &state).is_ok_and(|unnamed| {
                        hide_agent_hooks::install::matches_install(runtime, at, unnamed)
                    }) {
                        // An earlier build's entries, the same but for naming
                        // no installation (docs/agent-hooks.md, More than one
                        // Hide on an account).
                        Observed::Stale(Reason::new(
                            PartCause::OlderVersion,
                            "the hook was written by a build that names no installation",
                        ))
                    } else if hide_agent_hooks::install::matches_helper(
                        runtime, at, &wanted, install,
                    ) {
                        Observed::Stale(Reason::new(
                            PartCause::RouteChanged,
                            "the hook's captured state route changed",
                        ))
                    } else {
                        Observed::Edited(Reason::new(
                            PartCause::Edited,
                            "Hide's hook entries were edited; Reinstall puts Hide's back",
                        ))
                    }
                }
                Some(found) => Observed::Stale(Reason::with(
                    PartCause::OtherBuild,
                    found.clone(),
                    format!(
                        "the hook runs {found}, not this build's {}",
                        wanted.display()
                    ),
                )),
                None => Observed::Stale(Reason::new(
                    PartCause::NotHides,
                    "the hook's command is not one Hide wrote",
                )),
            }
        }
    };
    if matches!(observed, Observed::Current) {
        return observed;
    }
    if !helper(target).is_file() {
        return Observed::Blocked(Reason::with(
            PartCause::NoHelper,
            helper(target).display().to_string(),
            format!(
                "this build has no hook helper at {}",
                helper(target).display()
            ),
        ));
    }
    // Only a CLI that answers with a version older than the hook needs is a
    // reason not to install; one Hide cannot find does not run in a pane
    // either, and a hook for it does no harm. The program asked is the one
    // the operator's shell runs (`agents::search_path`).
    if let Some(adapter) = crate::agents::adapter(runtime.id())
        && let Some(program) =
            hide_agent_hooks::runtime_program(runtime, &crate::agents::search_path(target))
        && let Some(reason) = crate::agents::too_old(adapter, &program, "hook")
    {
        return Observed::Blocked(reason);
    }
    observed
}

/// Writes this installation's entries; `before_write` hears first which
/// other installations' entries the write takes over
/// ([`crate::record::taking_over`]).
pub(crate) fn install(
    target: &KitTarget,
    runtime: AgentRuntime,
    at: AccountAt<'_>,
    before_write: impl FnOnce(&hide_agent_hooks::Taken) -> Result<(), String>,
) -> Result<(), String> {
    let helper = helper(target);
    let state = crate::layout::state_dir_from_process(&target.home);
    let hook_target = HookTarget::new(&helper, &state)?.of_install(&target.install)?;
    hide_agent_hooks::install_with(runtime, at, hook_target, before_write)
        .map(|_| ())
        .map_err(|failure| failure.message())
}

/// Takes out Hide's hook entries and, with them, the folder trust Hide
/// recorded for the worktrees it started this agent in, as switching agy off
/// does (docs/agent-hooks.md, Folder trust for the folders Hide starts agents in).
///
/// In a profile's account (`at`) only the hook entries come out here: its
/// folder trust goes with the account's other pieces once they are judged
/// (`targets::take_out`).
///
/// `before_write` hears first which other installations' entries go with
/// this installation's ([`crate::record::taking_over`]).
pub(crate) fn remove(
    target: &KitTarget,
    runtime: AgentRuntime,
    at: AccountAt<'_>,
    before_write: impl FnOnce(&hide_agent_hooks::Taken) -> Result<(), String>,
) -> RemoveOutcome {
    use hide_agent_hooks::folder_trust::{self, Agent, Tools};
    let install = Some(target.install.as_str());
    let outcome = if target.hooks_only() {
        hide_agent_hooks::install::remove_unedited(runtime, at, install, before_write)
    } else {
        hide_agent_hooks::remove_with(runtime, at, install, before_write)
    };
    let removed = match outcome {
        Ok(outcome) if outcome.edited_entries > 0 => {
            return RemoveOutcome::Kept {
                reason: format!(
                    "{} of Hide's entries in {} were changed by hand and stay; {} came off",
                    outcome.edited_entries,
                    runtime.config_path(at).display(),
                    outcome.removed_entries
                ),
            };
        }
        Ok(outcome) => outcome.removed_entries,
        Err(failure) => {
            return RemoveOutcome::Failed {
                reason: failure.message(),
            };
        }
    };
    // The folder trust Hide recorded is the account's one record, kept by
    // the account's own Hide for the worktrees it made: a profile's account
    // is judged by its own pass, and an installation that keeps hook
    // entries alone (a guest's) leaves the record as it is.
    if !at.is_default() || target.hooks_only() {
        return if removed > 0 {
            RemoveOutcome::Removed
        } else {
            RemoveOutcome::Absent
        };
    }
    // The trust Hide recorded for the agent, when its definition declares a
    // trust file. Codex's is taken out by Codex itself; with no Codex left
    // to ask, its entries and Hide's record of them stay for a later pass
    // that finds one, and nothing reads them meanwhile.
    let Some(agent) = Agent::of_kind(runtime.id())
        .filter(|agent| agent.program().is_none() || target.codex.is_some())
    else {
        return if removed > 0 {
            RemoveOutcome::Removed
        } else {
            RemoveOutcome::Absent
        };
    };
    let tools = Tools {
        codex: target.codex.as_ref(),
        stop: &target.stop,
    };
    match folder_trust::forget_all(agent, &target.home, tools) {
        Ok(forgotten) if removed + forgotten > 0 => RemoveOutcome::Removed,
        Ok(_) => RemoveOutcome::Absent,
        Err(failure) => RemoveOutcome::Failed {
            reason: failure.message(),
        },
    }
}

/// An agent switched off: Hide's entries come out, and only Hide's. The
/// part then reads Off, and no pass puts it back until the operator switches
/// the agent on.
pub(crate) fn turn_off(
    target: &KitTarget,
    runtime: AgentRuntime,
    before_write: impl FnOnce(&hide_agent_hooks::Taken) -> Result<(), String>,
) -> Result<(), String> {
    match remove(target, runtime, (&target.home).into(), before_write) {
        RemoveOutcome::Removed | RemoveOutcome::Absent => Ok(()),
        RemoveOutcome::Kept { reason } | RemoveOutcome::Failed { reason } => Err(reason),
    }
}
