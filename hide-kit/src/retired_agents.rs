//! The sixteen agents Hide stopped supporting (PRD settings-cleanup D-06;
//! OpenCode in 1.3.0): the one-time pass that takes out what an earlier build
//! put on a machine for them.
//!
//! An earlier kit wrote a skill stub and, for seven of them, a SessionStart
//! guidance hook, and for OpenCode a plugin in its default account and in
//! each profile account, and recorded each in `~/.hide/kit/installed.json`.
//! This pass reads that record for ownership: only a piece the record names
//! is looked at, and then only what carries Hide's own marker is taken (the
//! stub's marker line, the hook entry's `hide-guidance` source, a plugin
//! file's marker line over an unedited body), so a file the operator wrote or
//! edited stays. Each piece leaves the record once it is out, and an agent
//! with nothing left in the record is not looked at again, so a later pass
//! asks nothing and rescans nothing; a piece that could not be taken out
//! stays in the record and the next pass tries again.
//!
//! A transition path: it goes with the release after the one that ships it,
//! together with the layouts of the seven hooks in `hide_agent_hooks::guidance`
//! and `hide_agent_hooks::plugin::RETIRED_OPENCODE`. OpenCode joined last, so
//! the release after 1.3.0 is the one the whole path waits for.

use std::path::{Path, PathBuf};

use hide_agent_adapter::AccountRef;
use hide_agent_hooks::guidance::GuidanceAgent;
use hide_agent_hooks::plugin::{RETIRED_OPENCODE, RetiredPlugin};

use crate::Retirement;
use crate::agents::{SkillDir, remove_skill, remove_skill_in};
use crate::record::{Record, TargetRecord};
use crate::{KitTarget, RemoveOutcome};

/// Where a retired agent read skills from.
#[derive(Clone, Copy)]
enum Skills {
    /// The shared folder, which live agents read as well.
    Shared,
    /// A folder only that agent read, `~/<folder>/skills`.
    Own(&'static str),
}

/// What an earlier kit wrote into a retired agent's own files.
#[derive(Clone, Copy)]
enum Hook {
    /// A SessionStart entry in the agent's hook file, in its default account.
    Guidance(GuidanceAgent),
    /// Plugin files in the agent's plugin folder, in its default account and
    /// in each profile account the record names.
    Plugin(&'static RetiredPlugin),
}

impl Hook {
    /// Takes the installation's own entries out of the default account. True
    /// when one went.
    fn remove(self, target: &KitTarget) -> Result<bool, String> {
        match self {
            Hook::Guidance(agent) => {
                hide_agent_hooks::guidance::remove(agent, &target.home, Some(&target.install))
                    .map(|done| done.removed_entries > 0)
                    .map_err(|failure| failure.message())
            }
            Hook::Plugin(plugin) => {
                plugin.remove(&plugin.default_folder(&target.home), Some(&target.install))
            }
        }
    }
}

struct Retired {
    id: &'static str,
    label: &'static str,
    skills: Skills,
    hook: Option<Hook>,
}

const fn retired(
    id: &'static str,
    label: &'static str,
    skills: Skills,
    hook: Option<Hook>,
) -> Retired {
    Retired {
        id,
        label,
        skills,
        hook,
    }
}

const RETIRED: [Retired; 16] = [
    Retired {
        id: "cursor",
        label: "Cursor",
        skills: Skills::Shared,
        hook: Some(Hook::Guidance(GuidanceAgent::Cursor)),
    },
    retired(
        "copilot-cli",
        "GitHub Copilot CLI",
        Skills::Shared,
        Some(Hook::Guidance(GuidanceAgent::Copilot)),
    ),
    retired("amp", "Amp", Skills::Shared, None),
    retired(
        "factory-droid",
        "Factory Droid",
        Skills::Shared,
        Some(Hook::Guidance(GuidanceAgent::Droid)),
    ),
    retired(
        "kiro",
        "Kiro",
        Skills::Own(".kiro"),
        Some(Hook::Guidance(GuidanceAgent::Kiro)),
    ),
    retired(
        "qwen-code",
        "Qwen Code",
        Skills::Own(".qwen"),
        Some(Hook::Guidance(GuidanceAgent::Qwen)),
    ),
    retired("goose", "Goose", Skills::Shared, None),
    retired("cline", "Cline", Skills::Own(".cline"), None),
    retired("kilo-code", "Kilo Code", Skills::Shared, None),
    retired("crush", "Crush", Skills::Shared, None),
    retired(
        "junie",
        "Junie",
        Skills::Shared,
        Some(Hook::Guidance(GuidanceAgent::Junie)),
    ),
    retired(
        "augment",
        "Augment",
        Skills::Shared,
        Some(Hook::Guidance(GuidanceAgent::Augment)),
    ),
    retired("kimi-code", "Kimi Code", Skills::Shared, None),
    retired("mistral-vibe", "Mistral Vibe", Skills::Shared, None),
    retired(
        "gemini-cli",
        "Gemini CLI",
        Skills::Shared,
        Some(Hook::Guidance(GuidanceAgent::Gemini)),
    ),
    retired(
        "opencode",
        "OpenCode",
        Skills::Shared,
        Some(Hook::Plugin(&RETIRED_OPENCODE)),
    ),
];

/// Whether `agent` is one Hide stopped supporting, whose recorded profile
/// accounts this pass owns ([`release_target`]), not the profile pass.
pub(crate) fn is_retired(agent: &str) -> bool {
    RETIRED.iter().any(|retired| retired.id == agent)
}

/// Takes the installation's plugin files out of the recorded profile account
/// `known` of a retired agent. True when a file went. A retired agent without
/// a plugin put nothing in a profile account, and no retired agent names an
/// account by anything but its folder.
pub(crate) fn release_target(target: &KitTarget, known: &TargetRecord) -> Result<bool, String> {
    let plugin = RETIRED
        .iter()
        .find(|retired| retired.id == known.agent)
        .and_then(|retired| match retired.hook {
            Some(Hook::Plugin(plugin)) => Some(plugin),
            _ => None,
        });
    match (plugin, &known.account) {
        (Some(plugin), AccountRef::Folder(folder)) => plugin.remove(
            &plugin.profile_folder(Path::new(folder)),
            Some(&target.install),
        ),
        (None, _) | (_, AccountRef::Name(_)) => Ok(false),
    }
}

fn own_skill_code(folder: &str) -> String {
    format!("skill:{}", folder.trim_start_matches('.'))
}

fn own_skill_root(target: &KitTarget, folder: &str) -> PathBuf {
    target.home.join(folder).join("skills")
}

/// What one pass did.
#[derive(Default)]
pub(crate) struct Outcome {
    pub(crate) report: Retirement,
    /// The record changed and must be saved.
    pub(crate) changed: bool,
}

/// Takes out what the record says Hide put down for each retired agent that
/// is not marked retired yet. `live_reads_shared` says that an agent that is
/// on and installed still reads the shared skills folder, whose stub then
/// stays. A pass whose record could not be read stops before this
/// (`record::load`): without it the kit cannot tell its own files from the
/// operator's (engineering rule 4).
pub(crate) fn retire(target: &KitTarget, record: &mut Record, live_reads_shared: bool) -> Outcome {
    let mut outcome = Outcome::default();
    for agent in &RETIRED {
        let hook_code = format!("hook:{}", agent.id);
        let own_skill = match agent.skills {
            Skills::Own(folder) => Some(own_skill_code(folder)),
            Skills::Shared => None,
        };
        // An earlier build's Herdr integration piece is only a name now: it
        // leaves the record with the agent, and its files stay.
        if record.forget_piece(&format!("herdr:{}", agent.id)) {
            outcome.changed = true;
        }
        let profile_targets: Vec<(String, TargetRecord)> = record
            .targets()
            .iter()
            .filter(|(_, known)| known.agent == agent.id)
            .map(|(key, known)| (key.clone(), known.clone()))
            .collect();
        // Nothing in the record names this agent: nothing of it is Hide's.
        let owned = record.agent_choice(agent.id).is_some()
            || (agent.hook.is_some() && record.contains_piece(&hook_code))
            || !profile_targets.is_empty()
            || own_skill
                .as_deref()
                .is_some_and(|code| record.contains_piece(code));
        if !owned {
            continue;
        }
        if let Some(hook) = agent.hook
            && record.contains_piece(&hook_code)
        {
            match hook.remove(target) {
                Ok(removed) => {
                    if removed {
                        outcome.report.removed.push(format!("{} hook", agent.label));
                    }
                    outcome.changed |= record.forget_piece(&hook_code);
                }
                Err(reason) => {
                    outcome
                        .report
                        .failures
                        .push(format!("{} hook: {reason}", agent.label));
                    continue;
                }
            }
        }
        // Each profile account's plugin goes on its own: one that could not
        // be taken out keeps its target, and the agent with it.
        let mut kept_target = false;
        for (key, known) in profile_targets {
            match release_target(target, &known) {
                Ok(removed) => {
                    if removed {
                        outcome
                            .report
                            .removed
                            .push(format!("{} hook in a profile", agent.label));
                    }
                    outcome.changed |= record.forget_target(&key);
                }
                Err(reason) => {
                    outcome
                        .report
                        .failures
                        .push(format!("{} hook in a profile: {reason}", agent.label));
                    kept_target = true;
                }
            }
        }
        if kept_target {
            continue;
        }
        if let Skills::Own(folder) = agent.skills
            && let Some(code) = &own_skill
            && record.contains_piece(code)
        {
            match remove_skill_in(&own_skill_root(target, folder)) {
                Ok(removed) => {
                    if removed {
                        outcome
                            .report
                            .removed
                            .push(format!("{} skill", agent.label));
                    }
                    outcome.changed |= record.forget_piece(code);
                }
                Err(reason) => {
                    outcome
                        .report
                        .failures
                        .push(format!("{} skill: {reason}", agent.label));
                    continue;
                }
            }
        }
        outcome.changed |= record.forget_agent_choice(agent.id);
    }
    // The shared stub was Hide's for the agents that read it. It stays while
    // an agent that is still supported reads it; otherwise nothing Hide
    // switched on needs it. This is judged from what the record still names,
    // not from which retired agent was on in this pass: a stub that could not
    // be removed keeps its record entry, so every later pass tries again even
    // though the retired agents that owned it have left the record.
    if !live_reads_shared && record.contains_piece(&format!("skill:{}", SkillDir::Shared.code())) {
        match remove_skill(SkillDir::Shared, &target.home) {
            Ok(removed) => {
                if removed {
                    outcome.report.removed.push("shared skill".to_owned());
                }
                outcome.changed |=
                    record.forget_piece(&format!("skill:{}", SkillDir::Shared.code()));
            }
            Err(reason) => outcome
                .report
                .failures
                .push(format!("shared skill: {reason}")),
        }
    }
    outcome
}

/// What taking Hide off a machine removes for the retired agents in the
/// default account: their marked hook entries, their plugin files and their
/// own skill folders. Their profile accounts go with the other recorded
/// targets (`targets::remove`, through [`release_target`]).
pub(crate) fn remove(target: &KitTarget) -> Vec<(String, RemoveOutcome)> {
    let mut outcomes = Vec::new();
    for agent in &RETIRED {
        if let Some(hook) = agent.hook {
            let outcome = match hook.remove(target) {
                Ok(true) => RemoveOutcome::Removed,
                Ok(false) => RemoveOutcome::Absent,
                Err(reason) => RemoveOutcome::Failed { reason },
            };
            outcomes.push((format!("hook:{}", agent.id), outcome));
        }
        if let Skills::Own(folder) = agent.skills {
            let outcome = match remove_skill_in(&own_skill_root(target, folder)) {
                Ok(true) => RemoveOutcome::Removed,
                Ok(false) => RemoveOutcome::Absent,
                Err(reason) => RemoveOutcome::Failed { reason },
            };
            outcomes.push((own_skill_code(folder), outcome));
        }
    }
    outcomes
}
