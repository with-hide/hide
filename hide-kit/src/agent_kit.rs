//! What the kit does for each agent the operator switched on: the skill stub
//! and, for an agent with a guidance hook, that hook (issue #517), and for
//! Pi and omp, the script file of Hide's in their own folder.
//!
//! It follows the rules every other part follows (`crate` docs): what
//! another tool wrote is never touched, a piece that failed does not stop
//! the others and says why, and a piece the kit installed and the operator
//! then took away stays away until Reinstall. The record's `agents` map is
//! the operator's choice; its `installed` set holds `hook:<agent>` and
//! `skill:<folder>` for what the kit has put down.
//!
//! Claude Code and Codex keep their hook as a kit part ([`HookSupport::Part`])
//! because Memory, pane diagnosis and the device rows read it there. Their
//! switch gates that part here ([`part_gate`]); everything else about the
//! part is the code that already ran.

use std::path::Path;

use hide_agent_adapter::PluginDialect;
use hide_agent_hooks::account::AccountAt;
use hide_agent_hooks::guidance::GuidanceAgent;
use hide_agent_hooks::plugin::{self, PluginObserved};
use hide_agent_hooks::route::HookTarget;
use hide_agent_hooks::{HookStatus, InstallFailure};

use crate::agents::{
    ADAPTERS, AgentAdapter, AgentReport, Detection, HookSupport, PieceReport, SkillDir,
    SkillObserved, adapter, adapter_of_part, availability, install_skill, observe_skill,
    remove_skill, skill_location, too_old,
};
use crate::record::Record;
use crate::{
    ComponentId, ComponentState, KitTarget, Observed, PartCause, PartWhy, Reason, RemoveOutcome,
    Retirement, Scope, retired_agents,
};

/// A kit part's id, state, reason, why and location, as the agent whose hook
/// it is reports it.
pub(crate) type PartView = (
    ComponentId,
    ComponentState,
    Option<String>,
    Option<PartWhy>,
    Option<String>,
);

/// One piece as the report states it, its reason split into the sentence
/// and the cause.
pub(crate) fn piece_report(
    state: ComponentState,
    reason: Option<Reason>,
    location: Option<String>,
) -> PieceReport {
    let (reason, why) = Reason::split(reason);
    PieceReport {
        state,
        reason,
        why,
        location,
        settings: None,
    }
}

pub(crate) fn hook_code(adapter: &AgentAdapter) -> String {
    format!("hook:{}", adapter.id)
}

pub(crate) fn skill_code(dir: SkillDir) -> String {
    format!("skill:{}", dir.code())
}

/// Whether the agent is on: the operator's choice made in `scope` now, else
/// the one on record, else what its adapter does without a choice.
pub(crate) fn enabled(record: &Record, scope: &Scope, adapter: &AgentAdapter) -> bool {
    if scope.agent_off.contains(adapter.id) {
        return false;
    }
    if scope.agent_on.contains(adapter.id) {
        return true;
    }
    record
        .agent_choice(adapter.id)
        .unwrap_or(adapter.default_on)
}

/// A machine the kit has never been applied to waits for the operator's first
/// choice before any agent gets anything: the agents that are on by default
/// are recorded off, the record is marked as awaiting the choice, and an
/// operator's switch on in the same pass still wins. A machine with a record
/// keeps what it had, so an upgrade changes nothing. The mark lives in the
/// record, so it outlasts a quit between the hold and the answer.
/// True when this pass changed the record.
pub(crate) fn hold_for_onboarding(record: &mut Record) -> bool {
    if !record.is_fresh() {
        return false;
    }
    for adapter in ADAPTERS.iter().filter(|adapter| adapter.default_on) {
        record.set_agent_choice(adapter.id, false);
    }
    record.await_choice()
}

/// A scope that names an agent is the operator's explicit choice, which
/// answers the first-run question (the choices themselves are recorded by
/// [`apply`]).
fn answers_choice(scope: &Scope) -> bool {
    scope
        .agent_on
        .iter()
        .chain(&scope.agent_off)
        .any(|id| adapter(id).is_some())
}

/// The most agents a definition file adds that the record keeps switched
/// off: as many as the operator's folder reads files
/// (`hide_agent_adapter::definition::MAX_USER_FILES`). Past it a switch off
/// is not kept, and is logged.
const MAX_ADDED_OFF: usize = hide_agent_adapter::definition::MAX_USER_FILES;

/// The operator's switch of an agent a definition file adds, by an id no
/// adapter has (mission-164): the kit installs nothing for one, so only its
/// choice is recorded, off as an entry under its own key and on as none, which is what the
/// core's Hide Bot reads (`KitReport::added_off`). An agent switched off so
/// before it had an adapter is forgotten too once it is switched on. True when
/// the record changed.
fn record_added_choices(scope: &Scope, record: &mut Record) -> bool {
    let mut changed = false;
    for id in &scope.agent_on {
        changed |= record.set_added_off(id, false);
    }
    for id in scope.agent_off.iter().filter(|id| adapter(id).is_none()) {
        let off = record.added_off();
        if off.contains(id) {
            continue;
        }
        if off.len() >= MAX_ADDED_OFF {
            hide_platform::diagnostic!(serde_json::json!({
                "component": "kit",
                "kind": "kit.added_off_full",
                "agent": id,
                "limit": MAX_ADDED_OFF,
            }));
            continue;
        }
        changed |= record.set_added_off(id, true);
    }
    changed
}

/// What the agent switch says about the kit part that is its hook.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PartGate {
    /// The agent is on, so the part may be installed.
    pub(crate) enabled: bool,
    /// The operator is switching the agent off in this scope.
    pub(crate) turning_off: bool,
    /// The operator is switching the agent on in this scope.
    pub(crate) turning_on: bool,
}

/// The gate of a part an agent switch governs, `None` for any other part.
/// The hook parts follow their agent's switch in every way.
pub(crate) fn part_gate(record: &Record, scope: &Scope, part: ComponentId) -> Option<PartGate> {
    let adapter = adapter_of_part(part)?;
    Some(PartGate {
        enabled: enabled(record, scope, adapter),
        turning_off: scope.agent_off.contains(adapter.id),
        turning_on: scope.agent_on.contains(adapter.id),
    })
}

/// Whether a part that is gone is the operator's switch rather than a
/// removal by hand: only when the agent that governs it is off.
pub(crate) fn part_is_off(record: &Record, part: ComponentId) -> bool {
    part_gate(record, &Scope::default(), part).is_some_and(|gate| !gate.enabled)
}

// --- A guidance hook -----------------------------------------------------------

pub(crate) fn helper(target: &KitTarget) -> std::path::PathBuf {
    target.kit_dir.join(hide_agent_hooks::HELPER_BINARY_NAME)
}

/// The guidance hook in the account `at`: the default account under the
/// target's home, or a profile's.
pub(crate) fn observe_guidance(
    target: &KitTarget,
    adapter: &AgentAdapter,
    agent: GuidanceAgent,
    detection: &Detection,
    at: AccountAt<'_>,
) -> Observed {
    use hide_agent_hooks::guidance;
    if let Err(why) = agent.supported_here() {
        return Observed::Unsupported(Reason::new(
            PartCause::Unsupported,
            format!("{}'s hook is not written here: {why}", adapter.label),
        ));
    }
    let wanted = helper(target);
    let state = crate::layout::state_dir_from_process(&target.home);
    let hook_target =
        match HookTarget::new(&wanted, &state).and_then(|hook| hook.of_install(&target.install)) {
            Ok(target) => target,
            Err(reason) => return Observed::Blocked(Reason::not_changed(reason)),
        };
    let install = Some(target.install.as_str());
    let observed = match guidance::status(agent, at, install) {
        // Installed, but the agent has not made its settings folder yet; the
        // hook goes in on the pass after it has.
        HookStatus::RuntimeAbsent => {
            let folder = agent.home_directory(at).display().to_string();
            return Observed::Absent(Reason::with(
                PartCause::NotCreatedYet,
                folder.clone(),
                format!(
                    "{} has not created {folder} yet; the hook is put in once it has",
                    adapter.label
                ),
            ));
        }
        // Reading a file never says Off: the kit's record does (`HookStatus::Off`).
        HookStatus::NotInstalled | HookStatus::Off if guidance::others_hold(agent, at, install) => {
            Observed::Taken
        }
        HookStatus::NotInstalled | HookStatus::Off => Observed::Missing,
        HookStatus::Outdated { version } => Observed::Stale(Reason::new(
            PartCause::OlderVersion,
            format!(
                "version {version} of the hook is there; this build writes version {}",
                agent.version()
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
            match guidance::installed_helper_path(agent, at, install) {
                Some(found) if Path::new(&found) != wanted => Observed::Stale(Reason::with(
                    PartCause::OtherBuild,
                    found.clone(),
                    format!(
                        "the hook runs {found}, not this build's {}",
                        wanted.display()
                    ),
                )),
                // Hide AI's agy folder goes in with agy's hook, so a pass
                // after it went missing or lost agy's trust writes it again.
                Some(_)
                    if agent == GuidanceAgent::Antigravity
                        && hide_agent_hooks::antigravity_trust::read_only_due(&target.home) =>
                {
                    Observed::Stale(Reason::new(
                        PartCause::AiFolder,
                        "Hide AI's tool-free folder for agy is missing or untrusted",
                    ))
                }
                Some(_) if guidance::matches_install(agent, at, hook_target) => Observed::Current,
                // An earlier build's entries, the same but for naming no
                // installation (docs/agent-hooks.md, More than one Hide on an
                // account).
                Some(_)
                    if HookTarget::new(&wanted, &state)
                        .is_ok_and(|unnamed| guidance::matches_install(agent, at, unnamed)) =>
                {
                    Observed::Stale(Reason::new(
                        PartCause::OlderVersion,
                        "the hook was written by a build that names no installation",
                    ))
                }
                Some(_) if guidance::matches_helper(agent, at, &wanted, install) => {
                    Observed::Stale(Reason::new(
                        PartCause::RouteChanged,
                        "the hook's captured state route changed",
                    ))
                }
                // Hide's marker over an entry Hide did not write: the operator
                // edited it, and it is theirs until Reinstall.
                Some(_) => Observed::Edited(Reason::new(
                    PartCause::Edited,
                    "Hide's hook entries were edited after Hide wrote them; Reinstall puts Hide's back",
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
        return Observed::Blocked(no_helper(&helper(target)));
    }
    if let Some(reason) = detection
        .program(adapter)
        .and_then(|program| too_old(adapter, program, "hook"))
    {
        return Observed::Blocked(reason);
    }
    observed
}

/// This build has no hook helper for a piece to point at.
pub(crate) fn no_helper(helper: &Path) -> Reason {
    Reason::with(
        PartCause::NoHelper,
        helper.display().to_string(),
        format!("this build has no hook helper at {}", helper.display()),
    )
}

/// Writes this installation's guidance entry; `before_write` hears first
/// which other installations' entries the write takes over
/// ([`crate::record::taking_over`]).
pub(crate) fn install_guidance(
    target: &KitTarget,
    agent: GuidanceAgent,
    at: AccountAt<'_>,
    before_write: impl FnOnce(&hide_agent_hooks::Taken) -> Result<(), String>,
) -> Result<(), String> {
    let helper = helper(target);
    let state = crate::layout::state_dir_from_process(&target.home);
    let hook_target = HookTarget::new(&helper, &state)?.of_install(&target.install)?;
    hide_agent_hooks::guidance::install_with(agent, at, hook_target, before_write)
        .map(|_| ())
        .map_err(|failure| failure.message())
}

/// Takes this installation's guidance entries out; `before_write` hears
/// first which other installations' entries go with them
/// ([`crate::record::taking_over`]).
fn remove_guidance(
    target: &KitTarget,
    agent: GuidanceAgent,
    before_write: impl FnMut(&hide_agent_hooks::Taken) -> Result<(), String>,
) -> RemoveOutcome {
    let (home, install) = (&target.home, Some(target.install.as_str()));
    let removed = if target.hooks_only() {
        hide_agent_hooks::guidance::remove_entries(agent, home, install, before_write)
    } else {
        hide_agent_hooks::guidance::remove_with(agent, home, install, before_write)
    };
    match removed {
        Ok(outcome) if outcome.removed_entries > 0 => RemoveOutcome::Removed,
        Ok(_) => RemoveOutcome::Absent,
        Err(failure) => RemoveOutcome::Failed {
            reason: failure.message(),
        },
    }
}

// --- Pi's and omp's extension ------------------------------------------------------

/// Takes the plugin out, with the folder trust Hide recorded for the
/// worktrees it started the agent in (Pi's, `Plugin::trust`), as switching
/// the agent off does (docs/agent-hooks.md, Folder trust for the worktrees
/// Hide makes).
fn remove_plugin(target: &KitTarget, dialect: PluginDialect) -> RemoveOutcome {
    match plugin::of(dialect).remove(&target.home, Some(&target.install)) {
        Ok(true) => RemoveOutcome::Removed,
        Ok(false) => RemoveOutcome::Absent,
        Err(reason) => RemoveOutcome::Failed { reason },
    }
}

/// The plugin or extension piece of an agent that is on and installed here.
/// The plugin or extension in the account `at`.
pub(crate) fn plugin_state(
    target: &KitTarget,
    adapter: &AgentAdapter,
    dialect: PluginDialect,
    recorded: bool,
    detection: &Detection,
    at: AccountAt<'_>,
) -> (ComponentState, Option<Reason>) {
    let file = plugin::of(dialect);
    let noun = file.noun();
    let helper = helper(target);
    let state = crate::layout::state_dir_from_process(&target.home);
    let hook_target =
        match HookTarget::new(&helper, &state).and_then(|hook| hook.of_install(&target.install)) {
            Ok(target) => target,
            Err(reason) => return (ComponentState::Failed, Some(Reason::not_changed(reason))),
        };
    let observed = file.observe(at, hook_target);
    if !matches!(
        observed,
        PluginObserved::Current | PluginObserved::ConfigAbsent | PluginObserved::Foreign(_)
    ) && !helper.is_file()
    {
        return (ComponentState::Failed, Some(no_helper(&helper)));
    }
    // A file of Hide's that is already current stays as it is; anything a
    // pass would write is refused for a CLI older than the agent's minimum.
    if !matches!(
        observed,
        PluginObserved::Current | PluginObserved::ConfigAbsent | PluginObserved::Foreign(_)
    ) && let Some(reason) = detection
        .program(adapter)
        .and_then(|program| too_old(adapter, program, noun))
    {
        return (ComponentState::Failed, Some(reason));
    }
    match observed {
        PluginObserved::Current => (ComponentState::Installed, None),
        PluginObserved::Stale(reason) => (
            ComponentState::Outdated,
            Some(Reason::new(PartCause::OlderVersion, reason)),
        ),
        PluginObserved::Edited => (
            ComponentState::Outdated,
            Some(Reason::new(
                PartCause::Edited,
                format!("the {noun} was edited after Hide wrote it; Reinstall puts Hide's back"),
            )),
        ),
        PluginObserved::Missing if recorded => (ComponentState::Removed, Some(Reason::taken_out())),
        PluginObserved::Missing => (ComponentState::NotInstalled, None),
        PluginObserved::ConfigAbsent => {
            let folder = file.config_directory(at).display().to_string();
            (
                ComponentState::Absent,
                Some(Reason::with(
                    PartCause::NotCreatedYet,
                    folder.clone(),
                    format!(
                        "{} has not created {folder} yet; the {noun} is put in once it has",
                        adapter.label
                    ),
                )),
            )
        }
        PluginObserved::Foreign(name) => (
            ComponentState::Absent,
            Some(Reason::with(
                PartCause::Foreign,
                name.clone(),
                format!(
                    "a {noun} named {name} that Hide did not write is already there; Hide left it alone"
                ),
            )),
        ),
        PluginObserved::Unreadable(reason) => (
            ComponentState::Failed,
            Some(Reason::new(PartCause::Unreadable, reason)),
        ),
    }
}

fn plugin_piece(
    target: &KitTarget,
    adapter: &AgentAdapter,
    dialect: PluginDialect,
    record: &Record,
    on: bool,
    detection: &Detection,
    failures: Option<&AgentFailures>,
) -> PieceReport {
    let file = plugin::of(dialect);
    let location = Some(
        file.path(&target.home, Some(&target.install))
            .display()
            .to_string(),
    );
    let failure = failures
        .and_then(|failures| failures.hook.get(adapter.id).cloned())
        .map(Reason::not_changed);
    let (state, reason) = if !on {
        // Hide's unedited file still there after the switch-off: the removal
        // failed or never ran, and the row must not read Off over it. An edited
        // one is the operator's and stays by design.
        let left = failure.or_else(|| {
            let helper = helper(target);
            let state = crate::layout::state_dir_from_process(&target.home);
            let hook_target = match HookTarget::new(&helper, &state).and_then(|hook| hook.of_install(&target.install)) {
                Ok(target) => target,
                Err(reason) => return Some(Reason::not_changed(reason)),
            };
            (record.agent_choice(adapter.id) == Some(false)
                && matches!(
                    file.observe(&target.home, hook_target),
                    PluginObserved::Current | PluginObserved::Stale(_)
                ))
            .then(|| {
                Reason::new(
                    PartCause::StillInPlace,
                    format!(
                        "Hide's {} is still in place; switch the agent on and off again to remove it",
                        file.noun()
                    ),
                )
            })
        });
        match left {
            Some(reason) => (ComponentState::Failed, Some(reason)),
            None => (ComponentState::Off, None),
        }
    } else if !detection.installed(adapter) {
        return piece_report(ComponentState::Absent, Some(not_found(adapter)), None);
    } else if let Some(reason) = failure {
        (ComponentState::Failed, Some(reason))
    } else {
        plugin_state(
            target,
            adapter,
            dialect,
            record.contains_piece(&hook_code(adapter)),
            detection,
            (&target.home).into(),
        )
    };
    PieceReport {
        settings: file
            .settings(&target.home)
            .map(|path| path.display().to_string()),
        ..piece_report(state, reason, location)
    }
}

// --- One pass ------------------------------------------------------------------

/// Why an agent that is on has nothing put in place: none of its programs is
/// found here.
pub(crate) fn not_found(adapter: &AgentAdapter) -> Reason {
    programs_missing(adapter.executables)
}

/// Why nothing is put in a copy's account: its own program is not found.
pub(crate) fn program_missing(program: &str) -> Reason {
    programs_missing(&[program])
}

fn programs_missing(programs: &[&str]) -> Reason {
    let named: Vec<String> = programs.iter().map(|name| format!("`{name}`")).collect();
    Reason::with(
        PartCause::ProgramMissing,
        programs.join(", "),
        format!("{} is not found on this machine", named.join(" or ")),
    )
}

pub(crate) fn dir_state(
    observed: &SkillObserved,
    recorded: bool,
    failure: Option<String>,
) -> (ComponentState, Option<Reason>) {
    if let Some(reason) = failure {
        return (ComponentState::Failed, Some(Reason::not_changed(reason)));
    }
    match observed {
        SkillObserved::Current => (ComponentState::Installed, None),
        SkillObserved::Stale => (
            ComponentState::Outdated,
            Some(Reason::new(
                PartCause::OlderVersion,
                "an older version of the skill is there",
            )),
        ),
        SkillObserved::Edited => (
            ComponentState::Outdated,
            Some(Reason::new(
                PartCause::Edited,
                "the skill was edited after Hide wrote it; Reinstall puts Hide's text back",
            )),
        ),
        SkillObserved::Missing if recorded => (ComponentState::Removed, Some(Reason::taken_out())),
        SkillObserved::Missing => (ComponentState::NotInstalled, None),
        SkillObserved::Foreign(names) => (
            ComponentState::Absent,
            Some(Reason::with(
                PartCause::Foreign,
                names.join(", "),
                match names.as_slice() {
                    [name] => format!(
                        "a skill named {name} that Hide did not write is already there; Hide left it alone"
                    ),
                    _ => format!(
                        "skills named {} that Hide did not write are already there; Hide left them alone",
                        sentence_list(names)
                    ),
                },
            )),
        ),
        SkillObserved::Unreadable(reason) => (
            ComponentState::Failed,
            Some(Reason::new(PartCause::Unreadable, reason.clone())),
        ),
    }
}

/// Names as a sentence lists them: `a, b and c`.
fn sentence_list(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// Judges every agent without changing anything.
pub(crate) fn status(target: &KitTarget, record: &Record, parts: &[PartView]) -> Vec<AgentReport> {
    let scope = Scope::default();
    let detection = Detection::probe(target);
    let dirs = observe_dirs(target, record, &scope, &detection);
    ADAPTERS
        .iter()
        .map(|adapter| {
            let on = enabled(record, &scope, adapter);
            report_agent(target, adapter, record, on, &dirs, &detection, None, parts)
        })
        .collect()
}

/// The skill folders' states, with a folder wanted only while an agent that
/// reads it is on and installed here.
fn observe_dirs(
    target: &KitTarget,
    record: &Record,
    scope: &Scope,
    detection: &Detection,
) -> Vec<(SkillDir, SkillObserved, bool)> {
    SkillDir::ALL
        .into_iter()
        .map(|dir| {
            let wanted = ADAPTERS.iter().any(|adapter| {
                adapter.skill_dir == dir
                    && enabled(record, scope, adapter)
                    && detection.installed(adapter)
                    && dir.writable(&target.home)
            });
            (dir, observe_skill(dir, &target.home), wanted)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn report_agent(
    target: &KitTarget,
    adapter: &AgentAdapter,
    record: &Record,
    on: bool,
    dirs: &[(SkillDir, SkillObserved, bool)],
    detection: &Detection,
    failures: Option<&AgentFailures>,
    parts: &[PartView],
) -> AgentReport {
    let installed = detection.installed(adapter);
    let availability = availability(installed);
    // An installation that keeps nothing reads every piece as the account's
    // own Hide's; a hook part reads as its part does.
    let kept_elsewhere = target.keeps_nothing().then(|| {
        piece_report(
            ComponentState::Absent,
            Some(crate::kept_by_account(String::new())),
            None,
        )
    });
    let skill = if let Some(absent) = &kept_elsewhere {
        absent.clone()
    } else if !on {
        let location = skill_location(adapter.skill_dir, &target.home);
        // A switch-off whose removal failed, or that left Hide's stub behind,
        // is not Off: the stub is still read by the agent.
        let left = failures
            .and_then(|failures| failures.skill.get(&adapter.skill_dir).cloned())
            .map(Reason::not_changed)
            .or_else(|| left_behind(record, adapter, dirs, &location));
        match left {
            Some(reason) => piece_report(ComponentState::Failed, Some(reason), Some(location)),
            None => piece_report(ComponentState::Off, None, Some(location)),
        }
    } else if !installed {
        // On, and its program is gone or was never here: a pass leaves what
        // Hide put down in place, and the switch still takes it out.
        piece_report(ComponentState::Absent, Some(not_found(adapter)), None)
    } else {
        let observed = dirs
            .iter()
            .find(|(dir, _, _)| *dir == adapter.skill_dir)
            .map(|(_, observed, _)| observed.clone())
            .unwrap_or(SkillObserved::Missing);
        let recorded = record.contains_piece(&skill_code(adapter.skill_dir));
        let failure = failures.and_then(|failures| failures.skill.get(&adapter.skill_dir).cloned());
        let (state, reason) = if observed == SkillObserved::Missing
            && failure.is_none()
            && !adapter.skill_dir.writable(&target.home)
        {
            // Hide does not create an agent's own folder, so a Reinstall
            // cannot help until the agent has made it.
            (
                ComponentState::Absent,
                Some(Reason::new(
                    PartCause::NotCreatedYet,
                    format!(
                        "{} has not created its own folder yet; the skill is put in once it has",
                        adapter.label
                    ),
                )),
            )
        } else {
            dir_state(&observed, recorded, failure)
        };
        piece_report(
            state,
            reason,
            Some(skill_location(adapter.skill_dir, &target.home)),
        )
    };
    let hook = match adapter.hook {
        HookSupport::None => None,
        HookSupport::Part(part) => {
            let found = parts.iter().find(|(id, ..)| *id == part);
            Some(match found {
                Some((_, state, reason, why, location)) => PieceReport {
                    state: *state,
                    reason: reason.clone(),
                    why: why.clone(),
                    location: location.clone(),
                    settings: None,
                },
                None => piece_report(ComponentState::Absent, None, None),
            })
        }
        HookSupport::Guidance(_) | HookSupport::Plugin(_) if kept_elsewhere.is_some() => {
            kept_elsewhere.clone()
        }
        HookSupport::Guidance(agent) => Some(guidance_piece(
            target, adapter, agent, record, on, detection, failures,
        )),
        HookSupport::Plugin(dialect) => Some(plugin_piece(
            target, adapter, dialect, record, on, detection, failures,
        )),
    };
    let refused = [Some(&skill), hook.as_ref()]
        .into_iter()
        .flatten()
        .any(|piece| {
            piece
                .why
                .as_ref()
                .is_some_and(|why| why.cause == PartCause::UpdateAgent)
        });
    let update = (!on || refused)
        .then(|| detection.program(adapter))
        .flatten()
        .and_then(|program| crate::agent_update::needed(adapter, program, &target.home));
    AgentReport {
        id: adapter.id.to_owned(),
        label: adapter.label.to_owned(),
        availability,
        enabled: on,
        chosen: record.agent_choice(adapter.id).is_some(),
        skill,
        hook,
        update,
        doc_url: adapter.doc_url.to_owned(),
    }
}

/// Hide's skill stub is still in the folder of an agent the operator switched
/// off, with no agent that is on and installed reading it: the removal failed
/// or never ran, and the row must not read Off over it.
fn left_behind(
    record: &Record,
    adapter: &AgentAdapter,
    dirs: &[(SkillDir, SkillObserved, bool)],
    location: &str,
) -> Option<Reason> {
    if record.agent_choice(adapter.id) != Some(false)
        || !record.contains_piece(&skill_code(adapter.skill_dir))
    {
        return None;
    }
    let (_, observed, wanted) = dirs.iter().find(|(dir, _, _)| *dir == adapter.skill_dir)?;
    (!wanted && matches!(observed, SkillObserved::Current | SkillObserved::Stale)).then(|| {
        Reason::new(
            PartCause::StillInPlace,
            format!(
                "Hide's skill is still in {location}; switch the agent on and off again to remove it"
            ),
        )
    })
}

fn guidance_piece(
    target: &KitTarget,
    adapter: &AgentAdapter,
    agent: GuidanceAgent,
    record: &Record,
    on: bool,
    detection: &Detection,
    failures: Option<&AgentFailures>,
) -> PieceReport {
    let location = Some(agent.config_path(&target.home).display().to_string());
    if !on {
        let left = failures
            .and_then(|failures| failures.hook.get(adapter.id).cloned())
            .map(Reason::not_changed)
            .or_else(|| {
                matches!(
                    hide_agent_hooks::guidance::status(
                        agent,
                        &target.home,
                        Some(&target.install)
                    ),
                    HookStatus::Installed { .. } | HookStatus::Outdated { .. }
                )
                .then(|| {
                    Reason::new(
                        PartCause::StillInPlace,
                        "Hide's entry is still in the file; switch the agent on and off again to remove it",
                    )
                })
            });
        return match left {
            Some(reason) => piece_report(ComponentState::Failed, Some(reason), location),
            None => piece_report(ComponentState::Off, None, location),
        };
    }
    if !detection.installed(adapter) {
        return piece_report(ComponentState::Absent, Some(not_found(adapter)), None);
    }
    let recorded = record.contains_piece(&hook_code(adapter));
    let (state, reason) = match failures.and_then(|failures| failures.hook.get(adapter.id)) {
        Some(reason) => (
            ComponentState::Failed,
            Some(Reason::not_changed(reason.clone())),
        ),
        None => match observe_guidance(target, adapter, agent, detection, (&target.home).into()) {
            Observed::Current => (ComponentState::Installed, None),
            Observed::Stale(reason) | Observed::Edited(reason) => {
                (ComponentState::Outdated, Some(reason))
            }
            observed @ (Observed::Missing | Observed::Taken)
                if crate::kept(recorded, &observed, record.takeovers_told()) =>
            {
                (ComponentState::Removed, Some(Reason::taken_out()))
            }
            Observed::Missing | Observed::Taken => (ComponentState::NotInstalled, None),
            Observed::Blocked(reason) => (ComponentState::Failed, Some(reason)),
            Observed::Absent(reason) | Observed::Unsupported(reason) => {
                (ComponentState::Absent, Some(reason))
            }
        },
    };
    piece_report(state, reason, location)
}

/// Why a piece that was tried failed, by agent and folder.
#[derive(Default)]
struct AgentFailures {
    hook: std::collections::BTreeMap<&'static str, String>,
    skill: std::collections::BTreeMap<SkillDir, String>,
}

/// What a pass did to the agents' own pieces, before anyone reports it: the
/// pass sets Codex's trust between this and [`reports`].
pub(crate) struct Applied {
    failures: AgentFailures,
    pub(crate) detection: Detection,
    pub(crate) changed: bool,
    pub(crate) retirement: Retirement,
}

/// Applies the operator's per-agent choices in `scope` and what the pass
/// owes every agent that is on.
pub(crate) fn apply(target: &KitTarget, scope: &Scope, record: &mut Record) -> Applied {
    let mut changed = false;
    let mut failures = AgentFailures::default();
    // Looked for once: every decision below reads this, not the PATH.
    let detection = Detection::probe(target);

    // The agents Hide stopped supporting: what the record says an earlier
    // build put down for them goes first, so the shared skill folder below is
    // judged for the agents that are left.
    // An agent the operator switched on keeps its pieces whether or not its
    // program is found (D-20, D-26), so the stub stays for it too; one that is
    // only on by default needs its program found to count.
    let live_reads_shared = ADAPTERS.iter().any(|adapter| {
        adapter.skill_dir == SkillDir::Shared
            && enabled(record, scope, adapter)
            && (detection.installed(adapter) || record.agent_choice(adapter.id) == Some(true))
    });
    let retirement = retired_agents::retire(target, record, live_reads_shared);
    changed |= retirement.changed;

    // What the operator chose now is the record's, whatever else this pass
    // can or cannot do for the agent. A switch on for an agent that is not
    // installed here has nothing to switch.
    if answers_choice(scope) {
        changed |= record.answer_choice();
    }
    for adapter in ADAPTERS {
        if scope.agent_on.contains(adapter.id) && detection.installed(adapter) {
            changed |= record.set_agent_choice(adapter.id, true);
        } else if scope.agent_off.contains(adapter.id) {
            changed |= record.set_agent_choice(adapter.id, false);
        }
    }
    changed |= record_added_choices(scope, record);

    // Guidance hooks.
    for adapter in ADAPTERS {
        let HookSupport::Guidance(agent) = adapter.hook else {
            continue;
        };
        let on = enabled(record, scope, adapter);
        let code = hook_code(adapter);
        if !on {
            if scope.agent_off.contains(adapter.id) {
                // Another installation's entries taken out with this one's
                // are recorded first, as a write records them.
                match hide_agent_hooks::guidance::remove_with(
                    agent,
                    &target.home,
                    Some(&target.install),
                    crate::record::taking_over(record, &target.home, &code, None),
                ) {
                    Ok(_) => changed |= record.forget_piece(&code),
                    Err(failure) => {
                        failures.hook.insert(adapter.id, failure.message());
                    }
                }
            }
            continue;
        }
        // An agent whose program is gone keeps the hook Hide wrote: only the
        // operator's switch takes it out (D-20, D-26).
        if !detection.installed(adapter) {
            continue;
        }
        let observed = observe_guidance(target, adapter, agent, &detection, (&target.home).into());
        let recorded = crate::kept(
            record.contains_piece(&code),
            &observed,
            record.takeovers_told(),
        );
        let restore = scope.agent_on.contains(adapter.id);
        let install_now = match &observed {
            Observed::Stale(_) => true,
            // The operator's edit is theirs until Reinstall.
            Observed::Edited(_) => restore,
            Observed::Missing | Observed::Taken => restore || !recorded,
            _ => false,
        };
        if install_now
            && let Err(reason) = install_guidance(
                target,
                agent,
                (&target.home).into(),
                crate::record::taking_over(record, &target.home, &code, None),
            )
        {
            failures.hook.insert(adapter.id, reason);
            continue;
        }
        let after = if install_now {
            observe_guidance(target, adapter, agent, &detection, (&target.home).into())
        } else {
            observed
        };
        if matches!(after, Observed::Current) {
            changed |= record.insert_piece(&code);
        }
    }

    // Pi's and omp's extension: a file of Hide's own, kept like the skill
    // stub.
    for adapter in ADAPTERS {
        let HookSupport::Plugin(dialect) = adapter.hook else {
            continue;
        };
        let file = plugin::of(dialect);
        let code = hook_code(adapter);
        if !enabled(record, scope, adapter) {
            if scope.agent_off.contains(adapter.id) {
                match file.remove(&target.home, Some(&target.install)) {
                    Ok(_) => changed |= record.forget_piece(&code),
                    Err(reason) => {
                        failures.hook.insert(adapter.id, reason);
                    }
                }
            }
            continue;
        }
        // An agent whose program is gone keeps the file Hide wrote: only the
        // operator's switch takes it out (D-20, D-26).
        if !detection.installed(adapter) {
            continue;
        }
        let helper = helper(target);
        let state = crate::layout::state_dir_from_process(&target.home);
        let hook_target = match HookTarget::new(&helper, &state)
            .and_then(|hook| hook.of_install(&target.install))
        {
            Ok(target) => target,
            Err(reason) => {
                failures.hook.insert(adapter.id, reason.to_owned());
                continue;
            }
        };
        let observed = file.observe(&target.home, hook_target);
        let recorded = record.contains_piece(&code);
        let restore = scope.agent_on.contains(adapter.id);
        let install_now = helper.is_file()
            && match &observed {
                PluginObserved::Stale(_) => true,
                // The operator's edit is theirs until Reinstall.
                PluginObserved::Edited => restore,
                PluginObserved::Missing => restore || !recorded,
                _ => false,
            }
            && detection
                .program(adapter)
                .and_then(|program| too_old(adapter, program, file.noun()))
                .is_none();
        if install_now && let Err(reason) = file.install(&target.home, hook_target) {
            failures.hook.insert(adapter.id, reason);
            continue;
        }
        let current = if install_now {
            file.observe(&target.home, hook_target) == PluginObserved::Current
        } else {
            observed == PluginObserved::Current
        };
        if current {
            changed |= record.insert_piece(&code);
        }
    }

    // Skill folders, shared by every agent that reads one, and by every
    // Hide of the account: an installation that keeps only its hooks here
    // leaves them to the account's own Hide.
    let skill_dirs: &[SkillDir] = if target.hooks_only() {
        &[]
    } else {
        &SkillDir::ALL
    };
    for &dir in skill_dirs {
        let readers = || {
            ADAPTERS
                .iter()
                .filter(move |adapter| adapter.skill_dir == dir)
        };
        let wanted = readers().any(|adapter| {
            enabled(record, scope, adapter)
                && detection.installed(adapter)
                && dir.writable(&target.home)
        });
        let switched_off = readers().any(|adapter| scope.agent_off.contains(adapter.id));
        let switched_on = readers()
            .any(|adapter| scope.agent_on.contains(adapter.id) && detection.installed(adapter));
        let code = skill_code(dir);
        if wanted {
            let observed = observe_skill(dir, &target.home);
            let recorded = record.contains_piece(&code);
            let install_now = match &observed {
                SkillObserved::Stale => true,
                // The operator's edit is theirs until Reinstall.
                SkillObserved::Edited => switched_on,
                SkillObserved::Missing => switched_on || !recorded,
                _ => false,
            };
            if install_now && let Err(reason) = install_skill(dir, &target.home, switched_on) {
                failures.skill.insert(dir, reason);
                continue;
            }
            let after = if install_now {
                observe_skill(dir, &target.home)
            } else {
                observed
            };
            if matches!(after, SkillObserved::Current) {
                changed |= record.insert_piece(&code);
            }
        } else if switched_off {
            match remove_skill(dir, &target.home) {
                Ok(_) => changed |= record.forget_piece(&code),
                Err(reason) => {
                    failures.skill.insert(dir, reason);
                }
            }
        }
    }

    Applied {
        failures,
        detection,
        changed,
        retirement: retirement.report,
    }
}

/// Every agent after a pass, as [`apply`] left it. `parts` are the kit parts'
/// reports, for the agents whose hook is one.
pub(crate) fn reports(
    target: &KitTarget,
    scope: &Scope,
    record: &Record,
    applied: &Applied,
    parts: &[PartView],
) -> Vec<AgentReport> {
    let dirs = observe_dirs(target, record, scope, &applied.detection);
    ADAPTERS
        .iter()
        .map(|adapter| {
            let on = enabled(record, scope, adapter);
            report_agent(
                target,
                adapter,
                record,
                on,
                &dirs,
                &applied.detection,
                Some(&applied.failures),
                parts,
            )
        })
        .collect()
}

/// Takes every Hide piece off a machine: each guidance hook's marked
/// entries, each unedited script file of Hide's, each skill stub that is
/// Hide's and the folder trust Hide recorded.
pub(crate) fn remove(
    target: &KitTarget,
    record: &mut Result<crate::record::Record, crate::KitRefusal>,
) -> Vec<(String, RemoveOutcome)> {
    let mut outcomes = Vec::new();
    for adapter in ADAPTERS {
        match adapter.hook {
            HookSupport::Guidance(agent) => {
                let code = hook_code(adapter);
                let taking_over = crate::record::taking_over_read(record, &target.home, &code);
                let outcome = remove_guidance(target, agent, taking_over);
                outcomes.push((code, outcome));
            }
            HookSupport::Plugin(dialect) => {
                outcomes.push((hook_code(adapter), remove_plugin(target, dialect)));
            }
            HookSupport::Part(_) | HookSupport::None => {}
        }
    }
    // The skill stubs and what an earlier build left for a retired agent
    // are the account's, not one installation's: an installation that keeps
    // only its hooks here takes neither with it.
    if target.hooks_only() {
        return outcomes;
    }
    for dir in SkillDir::ALL {
        let outcome = match remove_skill(dir, &target.home) {
            Ok(true) => RemoveOutcome::Removed,
            Ok(false) => RemoveOutcome::Absent,
            Err(reason) => RemoveOutcome::Failed { reason },
        };
        outcomes.push((skill_code(dir), outcome));
    }
    outcomes.extend(retired_agents::remove(target));
    outcomes.extend(remove_folder_trust(target));
    outcomes
}

/// Takes out the folder trust Hide recorded in the account's default
/// account, for every writer (`folder_trust::Agent::ALL`): each agent whose
/// definition declares a trust file, whether or not it has a hook or plugin
/// of its own whose removal took its trust already (Qwen Code has neither).
/// Codex's entries go through a Codex; with none, they stay, as with its
/// hook (`hooks::remove`).
fn remove_folder_trust(target: &KitTarget) -> Vec<(String, RemoveOutcome)> {
    use hide_agent_hooks::folder_trust::{self, Agent, Tools};
    Agent::ALL
        .into_iter()
        .filter(|agent| agent.program().is_none() || target.codex.is_some())
        .map(|agent| {
            let tools = Tools {
                codex: target.codex.as_ref(),
                stop: &target.stop,
            };
            let outcome = match folder_trust::forget_all(agent, &target.home, tools) {
                Ok(0) => RemoveOutcome::Absent,
                Ok(_) => RemoveOutcome::Removed,
                Err(failure) => RemoveOutcome::Failed {
                    reason: failure.message(),
                },
            };
            (format!("trust:{}", agent.code()), outcome)
        })
        .collect()
}

/// The kit parts' reports, in the shape [`apply`] and [`status`] take.
pub(crate) fn part_views(components: &[crate::ComponentReport]) -> Vec<PartView> {
    components
        .iter()
        .map(|part| {
            (
                part.id,
                part.state,
                part.reason.clone(),
                part.why.clone(),
                part.location.clone(),
            )
        })
        .collect()
}
