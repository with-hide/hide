//! Why a pane's children are visible, or why they are not.
//!
//! Two screens depend on this being one function rather than a guess made at
//! each surface: the tooltip on an uninstrumented mark, and the Settings
//! diagnosis. The order the reasons are tried in is fixed, and the first one
//! that matches is the one shown; nothing falls through to an empty value or
//! an invented cause (PRD B21, B32, D-64).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use hide_agent_adapter::HookInstall;
use hide_platform::process::run_to_end;
use hide_platform::programs::Program;
use serde::{Deserialize, Serialize};

use crate::install::{HookStatus, InstallFailure, status};
use crate::report::{ReportFailure, last_failure_at};
use crate::runtime::{AgentRuntime, HOOK_ENTRY_VERSION, HOOK_VERSION};

/// Why Hide cannot say what a pane's agent has spawned.
///
/// The variant order is the resolution order.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UninstrumentedReason {
    /// The runtime's configuration file could not be read or parsed, so Hide
    /// never installed anything into it.
    ConfigUnreadable,
    /// The runtime is here and carries no hook of Hide's.
    HooksNotInstalled,
    /// The operator switched this agent off in Settings, Agents.
    HooksSwitchedOff,
    /// The hook is installed, but this session was already running when it
    /// was, so it never fired. Restarting the agent instruments it.
    SessionPredatesInstall,
    /// The session is reporting through an older hook than this Hide writes.
    HookOutdated,
    /// None of the above. The cause is genuinely unknown and is said to be,
    /// rather than guessed at or drawn as a zero.
    Unknown,
}

impl UninstrumentedReason {
    /// The stable name every surface keys on, so no screen has to compare
    /// the operator-facing sentence against a literal of its own.
    pub fn code(self) -> &'static str {
        match self {
            Self::ConfigUnreadable => "config_unreadable",
            Self::HooksNotInstalled => "hooks_not_installed",
            Self::HooksSwitchedOff => "hooks_switched_off",
            Self::SessionPredatesInstall => "session_predates_install",
            Self::HookOutdated => "hook_outdated",
            Self::Unknown => "unknown",
        }
    }

    /// Reads a code back, from the same table [`Self::code`] writes. A
    /// caller holding a projected reason can recover the resolution order
    /// without a second list of names.
    pub fn from_code(code: &str) -> Option<Self> {
        [
            Self::ConfigUnreadable,
            Self::HooksNotInstalled,
            Self::HooksSwitchedOff,
            Self::SessionPredatesInstall,
            Self::HookOutdated,
            Self::Unknown,
        ]
        .into_iter()
        .find(|reason| reason.code() == code)
    }

    /// The sentence the tooltip shows. It is the whole explanation: the
    /// operator must be able to tell "installed but this session is old" from
    /// "never installed" without opening anything.
    pub fn message(self) -> &'static str {
        match self {
            Self::ConfigUnreadable => {
                "Hide could not read this runtime's settings file, so its hook is not installed."
            }
            Self::HooksNotInstalled => "This runtime's Hide hook is not installed.",
            Self::HooksSwitchedOff => {
                "This agent is switched off in Settings, Agents, so Hide's hook is not installed."
            }
            Self::SessionPredatesInstall => {
                "This session started before the Hide hook was installed. Restart the agent to instrument it."
            }
            Self::HookOutdated => "This session is reporting through an older Hide hook.",
            Self::Unknown => "Child information is unavailable for this pane.",
        }
    }

    /// The short mark's accessible name, so the symbol never carries the
    /// meaning alone (PRD B37).
    pub fn accessibility_label(self) -> &'static str {
        "Children unknown"
    }
}

/// What the core observed about one pane, in the vocabulary this judgement
/// needs. Everything here comes from the snapshot the core already has. A
/// pane on a device is observed the same way, against that device's hooks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PaneObservation {
    /// The hook dialect of the agent the engine detected in this pane, when Hide
    /// instruments it (Claude Code's and Codex's hooks, Pi's and omp's
    /// extension).
    /// `None` is an agent Hide cannot instrument.
    pub dialect: Option<hide_agent_adapter::HookDialect>,
    /// The version carried by the pane's `hide_hooks` token, when the hook
    /// reported at all.
    pub token_version: Option<u32>,
    pub working: Option<u32>,
    pub done: Option<u32>,
    pub blocked: Option<u32>,
}

/// What one pane's chip row is allowed to say.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaneInstrumentation {
    /// The counts below are true. False means the mark and its reason.
    pub instrumented: bool,
    pub reason: Option<UninstrumentedReason>,
    pub working: Option<u32>,
    pub done: Option<u32>,
    pub blocked: Option<u32>,
}

/// Resolves one pane against the runtime's install state.
///
/// `status` is the state of the pane's own runtime; a pane with no adapter
/// passes `None` and lands on the single fallback reason.
pub fn instrumentation(
    observation: PaneObservation,
    status: Option<&HookStatus>,
) -> PaneInstrumentation {
    let uninstrumented = |reason: UninstrumentedReason| PaneInstrumentation {
        instrumented: false,
        reason: Some(reason),
        working: None,
        done: None,
        blocked: None,
    };
    let Some(status) = status else {
        return uninstrumented(UninstrumentedReason::Unknown);
    };
    match status {
        HookStatus::Failed { .. } => return uninstrumented(UninstrumentedReason::ConfigUnreadable),
        HookStatus::RuntimeAbsent | HookStatus::NotInstalled => {
            return uninstrumented(UninstrumentedReason::HooksNotInstalled);
        }
        HookStatus::Off => return uninstrumented(UninstrumentedReason::HooksSwitchedOff),
        HookStatus::Installed { .. } | HookStatus::Outdated { .. } => {}
    }
    match observation.token_version {
        None => uninstrumented(UninstrumentedReason::SessionPredatesInstall),
        Some(version) if version < HOOK_VERSION => {
            uninstrumented(UninstrumentedReason::HookOutdated)
        }
        Some(_) => PaneInstrumentation {
            instrumented: true,
            reason: None,
            working: observation.working,
            done: observation.done,
            blocked: observation.blocked,
        },
    }
}

/// One runtime's row in the Settings diagnosis and the CLI output.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuntimeDiagnosis {
    pub runtime: AgentRuntime,
    pub label: String,
    pub path: String,
    pub status: HookStatus,
    /// The version this Hide would install.
    pub current_version: u32,
    /// Whether this installed runtime supports the hook output shape used by
    /// Project Memory. This is deliberately separate from hook installation:
    /// updating Hide's entry cannot upgrade the operator's agent runtime.
    pub memory_compatibility: MemoryCompatibility,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MemoryCompatibility {
    Supported {
        version: String,
    },
    UpdateRequired {
        installed_version: Option<String>,
        minimum_version: String,
    },
}

impl MemoryCompatibility {
    pub fn supports_injection(&self) -> bool {
        matches!(self, Self::Supported { .. })
    }
}

impl RuntimeDiagnosis {
    /// The short word beside the runtime's name.
    pub fn headline(&self) -> String {
        if !matches!(self.status, HookStatus::RuntimeAbsent)
            && !self.memory_compatibility.supports_injection()
        {
            return "Update required".to_owned();
        }
        match &self.status {
            HookStatus::RuntimeAbsent => "Not on this Mac".to_owned(),
            HookStatus::Installed { version } => format!("Installed (v{version})"),
            HookStatus::Outdated { version } => {
                format!(
                    "Update required (v{version}, current v{})",
                    self.current_version
                )
            }
            HookStatus::NotInstalled => "Not installed".to_owned(),
            HookStatus::Off => "Off".to_owned(),
            HookStatus::Failed { reason } => reason.message(),
        }
    }

    /// Whether the operator can be offered a reinstall for this runtime
    /// (PRD B28).
    pub fn offers_install(&self) -> bool {
        self.memory_compatibility.supports_injection()
            && matches!(
                self.status,
                HookStatus::NotInstalled | HookStatus::Outdated { .. } | HookStatus::Failed { .. }
            )
    }

    /// Whether the operator can be offered a removal (PRD B29).
    ///
    /// A missing helper counts. Finding it is proof that Hide's own entries
    /// are in the file and readable - that is how the helper path was read in
    /// the first place - and those entries are exactly what the operator
    /// needs taken out when the binary they name is gone. The other failures
    /// do not count: Hide could not parse or read the file, so it has no idea
    /// what removing would touch.
    pub fn offers_removal(&self) -> bool {
        matches!(
            self.status,
            HookStatus::Installed { .. }
                | HookStatus::Outdated { .. }
                | HookStatus::Failed {
                    reason: InstallFailure::HelperMissing { .. }
                }
        )
    }
}

/// The whole hook-install picture, in one value both the app and the CLI
/// render, so the terminal answer cannot drift from the app's (PRD B30).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Diagnosis {
    pub runtimes: Vec<RuntimeDiagnosis>,
    /// The version of each agent that loads Hide's own script (Pi, omp), by
    /// its adapter id, as its program answers it: what a draft in its prompt
    /// is read by (`docs/delivery/bell-and-composer.md`, Catching an agent's
    /// screen change). Grok and agy are left out: what their pickers read as
    /// was not measured against that read. Absent from an older helper.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub versions: BTreeMap<String, String>,
    /// The last hook report that did not reach the core, if the most recent
    /// one failed. An installed hook whose reports are refused looks exactly
    /// like a session that predates the install, and this is what tells the
    /// two apart.
    #[serde(default)]
    pub last_report_failure: Option<ReportFailure>,
    /// Why the hooks' records folder could not be resolved, when it could
    /// not: the failure record was then not read at all, and a hook that
    /// could not write one left `last_report_failure` empty for a reason
    /// that is not "nothing failed" (engineering rule 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records_error: Option<String>,
}

impl Diagnosis {
    /// Reads every runtime under `home`, each runtime's program found on
    /// `search` ([`runtime_compatibility`]), and the last report failure the
    /// hooks of the daemon this process asks recorded
    /// ([`crate::route::pane_records`]). It performs file reads and no
    /// writes, so it is safe to call from a background reader.
    ///
    /// This is `doctor`'s read, and the only one that resolves the folder
    /// from this process's environment; a node, the core and the journey
    /// name the state folder and the installation they own and call
    /// [`read_at`](Self::read_at).
    pub fn read(home: &Path, search: &OsStr) -> Self {
        Self::read_at(home, search, crate::route::pane_records(home))
    }

    /// [`read`](Self::read) for a daemon whose hook records are `records`,
    /// as its node reads them for the state folder it serves
    /// ([`crate::route::records_of_state`]): the one decision of where those
    /// records are, made by the caller that owns the state folder and the
    /// installation, never read from the environment this diagnosis runs in.
    /// The resolution itself may fail, and that failure is kept as
    /// `records_error` rather than refusing the whole diagnosis.
    pub fn read_at(home: &Path, search: &OsStr, records: std::io::Result<PathBuf>) -> Self {
        Self {
            versions: script_agent_versions(search),
            ..Self::read_toward(
                home,
                |runtime| runtime_compatibility(runtime, search),
                records,
            )
        }
    }

    fn read_toward(
        home: &Path,
        probe: impl Fn(AgentRuntime) -> MemoryCompatibility,
        records: std::io::Result<PathBuf>,
    ) -> Self {
        // A folder that does not resolve is kept as its own answer, and so is
        // a failure record that does not read: the last report failure is
        // unread, which is not the same as "nothing failed", and folding the
        // two into one empty read is how a hook's lost record used to look
        // like a clean bill (engineering rule 4).
        let (last_report_failure, records_error) = match records {
            Ok(records) => match last_failure_at(&records) {
                Ok(failure) => (failure, None),
                Err(error) => (
                    None,
                    Some(format!("the hooks' records could not be read: {error}")),
                ),
            },
            Err(error) => (
                None,
                Some(format!(
                    "the hooks' records folder could not be read: {error}"
                )),
            ),
        };
        Self {
            runtimes: AgentRuntime::ALL
                .into_iter()
                .map(|runtime| RuntimeDiagnosis {
                    runtime,
                    label: runtime.label().to_owned(),
                    path: runtime.config_path(home).display().to_string(),
                    status: status(runtime, home, None),
                    current_version: HOOK_ENTRY_VERSION,
                    memory_compatibility: probe(runtime),
                })
                .collect(),
            versions: BTreeMap::new(),
            last_report_failure,
            records_error,
        }
    }

    pub fn status_of(&self, runtime: AgentRuntime) -> Option<&HookStatus> {
        self.runtimes
            .iter()
            .find(|row| row.runtime == runtime)
            .map(|row| &row.status)
    }

    /// Plain text, one line per runtime, for a terminal.
    pub fn render(&self) -> String {
        let width = self
            .runtimes
            .iter()
            .map(|row| row.label.chars().count())
            .max()
            .unwrap_or(0);
        let mut lines = self
            .runtimes
            .iter()
            .map(|row| {
                format!(
                    "{:width$}  {}\n{:width$}  {}",
                    row.label,
                    row.headline(),
                    "",
                    row.path,
                    width = width
                )
            })
            .collect::<Vec<_>>();
        if let Some(failure) = &self.last_report_failure {
            lines.push(format!("Last report failed: {}", failure.message()));
        }
        if let Some(error) = &self.records_error {
            lines.push(format!("Hook records unreadable: {error}"));
        }
        lines.join("\n")
    }
}

const RUNTIME_VERSION_PROBE_TIMEOUT: Duration = Duration::from_millis(750);

/// [`Diagnosis::versions`]: each program's `--version`, asked once per version
/// of its file ([`program_version`]). One that is not found or answers no
/// version is left out.
fn script_agent_versions(search: &OsStr) -> BTreeMap<String, String> {
    hide_agent_adapter::ADAPTERS
        .iter()
        .filter(|row| matches!(row.hook, HookInstall::Plugin(_)))
        .filter_map(|row| {
            let program = row
                .executables
                .iter()
                .find_map(|name| Program::find(search, name))?;
            Some((row.id.to_owned(), program_version(&program)?))
        })
        .collect()
}

/// Whether the runtime found on `search` is new enough for the hook Hide
/// writes, read from its `--version` within a short bound.
///
/// `search` is the account's search (`hide_platform::programs`), the login
/// shell's folders first, because the program a pane runs is the one the
/// operator's shell finds: a stale copy in an install folder that a daemon's
/// own `PATH` reaches first must not stand in for it.
pub fn runtime_compatibility(runtime: AgentRuntime, search: &OsStr) -> MemoryCompatibility {
    match runtime_program(runtime, search) {
        Some(program) => program_compatibility(runtime, &program),
        None => MemoryCompatibility::UpdateRequired {
            installed_version: None,
            minimum_version: minimum_memory_version(runtime).to_owned(),
        },
    }
}

/// [`runtime_compatibility`] of a program already found.
fn program_compatibility(runtime: AgentRuntime, program: &Program) -> MemoryCompatibility {
    let minimum = minimum_memory_version(runtime);
    match program_version(program) {
        Some(version) if version_at_least(&version, minimum) => {
            MemoryCompatibility::Supported { version }
        }
        installed => MemoryCompatibility::UpdateRequired {
            installed_version: installed,
            minimum_version: minimum.to_owned(),
        },
    }
}

/// The oldest version the agent's declaration says Hide's hook was proven on
/// (`hide_agent_adapter::AgentAdapter::minimum`); each is read when this
/// crate is built, so a runtime whose agent declares none fails the build.
fn minimum_memory_version(runtime: AgentRuntime) -> &'static str {
    const fn declared(dialect: hide_agent_adapter::HookDialect) -> &'static str {
        match dialect.adapter().minimum {
            Some(minimum) => minimum.version,
            None => panic!("every hook runtime's agent declares its minimum version"),
        }
    }
    const CLAUDE_CODE: &str = declared(AgentRuntime::ClaudeCode.dialect());
    const CODEX: &str = declared(AgentRuntime::Codex.dialect());
    match runtime {
        AgentRuntime::ClaudeCode => CLAUDE_CODE,
        AgentRuntime::Codex => CODEX,
    }
}

/// The runtime's program on `search`.
pub fn runtime_program(runtime: AgentRuntime, search: &OsStr) -> Option<Program> {
    let name = match runtime {
        AgentRuntime::ClaudeCode => "claude",
        AgentRuntime::Codex => "codex",
    };
    Program::find(search, name)
}

/// How long a version that could not be read is not asked for again; one
/// that was read stays until the program's file changes.
const UNREAD_RETRY: Duration = Duration::from_secs(60);

/// How many programs' answers are remembered: one per agent is the working
/// set, and the rest is room for copies found on other searches; the oldest
/// goes first past it (resident process rule: cap what grows).
const REMEMBERED_VERSIONS: usize = 32;

/// A program's file as it is now, and the search it runs with, which finds
/// the interpreter a script names.
type VersionKey = (PathBuf, OsString, Option<SystemTime>, u64);

/// The `x.y.z` version `program --version` answers, run with the search it
/// was found on, asked at most once per version of its file: the kit is
/// re-read every few seconds while Settings is open, and a subprocess per
/// read would keep a slow or hanging CLI on the kit's worker for as long. A
/// program that answers nothing readable within [`RUNTIME_VERSION_PROBE_TIMEOUT`]
/// is `None` and is asked again after [`UNREAD_RETRY`].
pub fn program_version(program: &Program) -> Option<String> {
    static ANSWERS: Mutex<Vec<(VersionKey, Option<String>, Instant)>> = Mutex::new(Vec::new());
    let key = std::fs::metadata(program.path()).ok().map(|meta| {
        (
            program.path().to_owned(),
            program.search().to_owned(),
            meta.modified().ok(),
            meta.len(),
        )
    });
    if let Some(key) = &key {
        let answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, version, asked)) = answers.iter().find(|(known, ..)| known == key)
            && (version.is_some() || asked.elapsed() < UNREAD_RETRY)
        {
            return version.clone();
        }
    }
    let version = version_output(program, RUNTIME_VERSION_PROBE_TIMEOUT)
        .and_then(|output| parse_version(&output));
    if let Some(key) = key {
        let mut answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
        // A newer file at the same path and search replaces the older answer.
        answers.retain(|(known, ..)| (&known.0, &known.1) != (&key.0, &key.1));
        if answers.len() >= REMEMBERED_VERSIONS {
            answers.remove(0);
        }
        answers.push((key, version.clone(), Instant::now()));
    }
    version
}

fn version_output(program: &Program, timeout: Duration) -> Option<String> {
    let mut command = program.command();
    command.arg("--version");
    let finished = run_to_end(&mut command, timeout, &AtomicBool::new(false)).ok()?;
    let output = if finished.stdout.trim().is_empty() {
        finished.stderr
    } else {
        finished.stdout
    };
    finished
        .code
        .is_some_and(|code| code == 0)
        .then(|| output.trim().to_owned())
}

fn parse_version(output: &str) -> Option<String> {
    output.split_whitespace().find_map(|word| {
        let trimmed =
            word.trim_matches(|character: char| !character.is_ascii_digit() && character != '.');
        let mut parts = trimmed.split('.');
        (parts.clone().count() == 3
            && parts.all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())))
        .then(|| trimmed.to_owned())
    })
}

/// Whether `installed` is at least `minimum`, both `x.y.z`.
pub fn version_at_least(installed: &str, minimum: &str) -> bool {
    let tuple = |version: &str| {
        let parts = version
            .split('.')
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        (parts.len() == 3).then(|| (parts[0], parts[1], parts[2]))
    };
    matches!((tuple(installed), tuple(minimum)), (Some(found), Some(required)) if found >= required)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::InstallFailure;

    fn compatible(_runtime: AgentRuntime) -> MemoryCompatibility {
        MemoryCompatibility::Supported {
            version: "999.0.0".to_owned(),
        }
    }

    fn observation(token_version: Option<u32>) -> PaneObservation {
        PaneObservation {
            dialect: Some(hide_agent_adapter::HookDialect::ClaudeCode),
            token_version,
            working: Some(2),
            done: Some(3),
            blocked: None,
        }
    }

    #[test]
    fn the_first_matching_reason_wins_in_the_documented_order() {
        let failed = HookStatus::Failed {
            reason: InstallFailure::Unparsable {
                path: "/Users/example/.claude/settings.json".to_owned(),
                detail: "expected value".to_owned(),
            },
        };
        assert_eq!(
            instrumentation(observation(Some(HOOK_VERSION)), Some(&failed)).reason,
            Some(UninstrumentedReason::ConfigUnreadable)
        );
        assert_eq!(
            instrumentation(
                observation(Some(HOOK_VERSION)),
                Some(&HookStatus::NotInstalled)
            )
            .reason,
            Some(UninstrumentedReason::HooksNotInstalled)
        );
        assert_eq!(
            instrumentation(
                observation(None),
                Some(&HookStatus::Installed {
                    version: HOOK_VERSION
                })
            )
            .reason,
            Some(UninstrumentedReason::SessionPredatesInstall)
        );
        assert_eq!(
            instrumentation(
                observation(Some(HOOK_VERSION - 1)),
                Some(&HookStatus::Installed {
                    version: HOOK_VERSION
                })
            )
            .reason,
            Some(UninstrumentedReason::HookOutdated)
        );
    }

    #[test]
    fn outdated_runtime_uses_the_required_update_copy() {
        let row = RuntimeDiagnosis {
            runtime: AgentRuntime::Codex,
            label: "Codex".to_owned(),
            path: "/tmp/hooks.json".to_owned(),
            status: HookStatus::Outdated { version: 2 },
            current_version: HOOK_ENTRY_VERSION,
            memory_compatibility: compatible(AgentRuntime::Codex),
        };
        assert_eq!(row.headline(), "Update required (v2, current v13)");
        assert!(row.offers_install());
    }

    #[test]
    fn an_agent_with_no_adapter_says_so_rather_than_guessing() {
        let mut unknown = observation(Some(HOOK_VERSION));
        unknown.dialect = None;
        let result = instrumentation(unknown, None);
        assert_eq!(result.reason, Some(UninstrumentedReason::Unknown));
        assert!(result.working.is_none(), "an unknown count is never a zero");
    }

    #[test]
    fn an_instrumented_session_reports_its_counts_and_no_reason() {
        let result = instrumentation(
            observation(Some(HOOK_VERSION)),
            Some(&HookStatus::Installed {
                version: HOOK_VERSION,
            }),
        );
        assert!(result.instrumented);
        assert_eq!(result.reason, None);
        assert_eq!((result.working, result.done), (Some(2), Some(3)));
        assert_eq!(
            result.blocked, None,
            "no adapter observes a blocked subagent"
        );
    }

    #[test]
    fn updating_installed_commands_keeps_open_version_eight_panes_connected() {
        // Version 8 is the already-published pane protocol, independently of
        // the version of the command the next kit pass installs.
        assert_eq!(HOOK_VERSION, 8);
        assert_eq!(HOOK_ENTRY_VERSION, 13);
        for status in [
            HookStatus::Outdated { version: 8 },
            HookStatus::Installed { version: 9 },
        ] {
            let result = instrumentation(observation(Some(8)), Some(&status));
            assert!(result.instrumented, "{status:?}: {result:?}");
            assert_eq!(result.reason, None);
            assert_eq!((result.working, result.done), (Some(2), Some(3)));
        }
    }

    /// A letter held on a possible draft is read for only on a version Hide
    /// knows, so an agent that is rung with no version here keeps such a
    /// letter until its next prompt. Grok and agy do, whose pickers were not
    /// measured against that read; the next agent joins the diagnosis or this
    /// list, with its reason.
    #[test]
    fn every_agent_a_bell_rings_for_has_its_version_read_but_the_two_not_measured() {
        let unread: Vec<_> = hide_agent_adapter::ADAPTERS
            .iter()
            .filter(|row| row.bell.is_some())
            .filter(|row| {
                !matches!(row.hook, HookInstall::Plugin(_))
                    && !AgentRuntime::ALL
                        .iter()
                        .any(|runtime| runtime.id() == row.id)
            })
            .map(|row| row.id)
            .collect();
        assert_eq!(unread, ["grok", "antigravity"]);
    }

    #[cfg(unix)]
    #[test]
    fn the_diagnosis_reads_the_version_pi_and_omp_answer() {
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::tempdir().unwrap();
        for (name, says) in [("pi", "1.9.1"), ("omp", "omp/19.4.11")] {
            let program = bin.path().join(name);
            std::fs::write(&program, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let read = script_agent_versions(bin.path().as_os_str());
        assert_eq!(read.get("omp").map(String::as_str), Some("19.4.11"));
        assert_eq!(read.get("pi").map(String::as_str), Some("1.9.1"));
        assert!(script_agent_versions(OsStr::new("")).is_empty());
    }

    #[test]
    fn an_agent_switched_off_is_uninstrumented_for_that_reason_and_offers_no_install() {
        let result = instrumentation(PaneObservation::default(), Some(&HookStatus::Off));
        assert_eq!(result.reason, Some(UninstrumentedReason::HooksSwitchedOff));
        assert_eq!(
            UninstrumentedReason::from_code("hooks_switched_off"),
            Some(UninstrumentedReason::HooksSwitchedOff)
        );
    }

    #[test]
    fn every_reason_carries_a_distinct_sentence() {
        let reasons = [
            UninstrumentedReason::ConfigUnreadable,
            UninstrumentedReason::HooksNotInstalled,
            UninstrumentedReason::HooksSwitchedOff,
            UninstrumentedReason::SessionPredatesInstall,
            UninstrumentedReason::HookOutdated,
            UninstrumentedReason::Unknown,
        ];
        let messages: std::collections::BTreeSet<_> =
            reasons.iter().map(|reason| reason.message()).collect();
        assert_eq!(messages.len(), reasons.len());
        assert!(reasons.iter().all(|reason| !reason.message().is_empty()));
    }

    #[test]
    fn the_diagnosis_names_each_runtime_its_file_and_what_it_offers() {
        let home = std::env::temp_dir().join(format!("hide-diagnosis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        let diagnosis =
            Diagnosis::read_toward(&home, compatible, Ok(crate::route::account_records(&home)));
        assert_eq!(diagnosis.runtimes.len(), 2);
        let claude = &diagnosis.runtimes[0];
        assert_eq!(claude.status, HookStatus::NotInstalled);
        assert!(claude.offers_install() && !claude.offers_removal());
        let codex = &diagnosis.runtimes[1];
        assert_eq!(codex.status, HookStatus::RuntimeAbsent);
        assert!(!codex.offers_install() && !codex.offers_removal());
        let settings = Path::new(".claude").join("settings.json");
        assert!(diagnosis.render().contains(&settings.display().to_string()));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A records folder that does not resolve is not read as "nothing
    /// failed": the reason is kept as its own field, drawn in `doctor`'s
    /// text, and carried on the answer the core stores and logs as
    /// `records.unreadable` (engineering rules 4 and 10). A folder that
    /// resolves but refuses the read is that same answer, not a clean bill
    /// for every step after the folder (the finding this covers).
    #[test]
    fn a_records_folder_that_does_not_read_is_its_own_answer() {
        let home =
            std::env::temp_dir().join(format!("hide-diagnosis-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let cause = std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "the hooks' state folder /nowhere does not exist",
        );
        let diagnosis = Diagnosis::read_toward(&home, compatible, Err(cause));
        assert_eq!(diagnosis.last_report_failure, None);
        let error = diagnosis
            .records_error
            .as_deref()
            .expect("the failed read is kept as its own answer");
        assert!(error.contains("/nowhere"), "{error}");
        assert!(
            diagnosis.render().contains("Hook records unreadable:"),
            "{}",
            diagnosis.render()
        );

        // A folder that reads keeps no such answer, so the field means what
        // it says.
        let readable =
            Diagnosis::read_toward(&home, compatible, Ok(crate::route::account_records(&home)));
        assert_eq!(readable.records_error, None);
        assert!(!readable.render().contains("Hook records unreadable:"));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A failure record whose own read is refused is the reader's error, not
    /// "nothing failed": the folder resolved and the file beside it does not
    /// read, which is exactly the case a mode-denied state folder produced
    /// while `last_failure_at` answered `None` for every error (engineering
    /// rules 4 and 10). A record that exists and reads is still read, and a
    /// missing file is still absence.
    #[cfg(unix)]
    #[test]
    fn a_failure_record_that_does_not_read_is_the_readers_error_not_an_absence() {
        use std::os::unix::fs::PermissionsExt;

        let home =
            std::env::temp_dir().join(format!("hide-diagnosis-denied-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let records = crate::route::account_records(&home);
        std::fs::create_dir_all(&records).unwrap();
        // No record yet: absence, and no error.
        let empty = Diagnosis::read_toward(&home, compatible, Ok(records.clone()));
        assert_eq!(empty.records_error, None);
        assert_eq!(empty.last_report_failure, None);

        // A record this process may not read: the folder resolved, the read
        // did not, and the diagnosis says so instead of answering nothing.
        let path = records.join("last-report-failure.json");
        std::fs::write(
            &path,
            serde_json::json!({
                "pane_id": "w1:p1", "agent": "claude", "event": "Stop",
                "error": "unavailable", "at_unix_ms": 1, "kind": "report",
            })
            .to_string(),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let denied = Diagnosis::read_toward(&home, compatible, Ok(records.clone()));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let error = denied
            .records_error
            .as_deref()
            .expect("a refused record read is kept as an answer");
        assert!(
            error.contains("last-report-failure.json"),
            "the sentence names the file: {error}"
        );
        assert!(
            error.contains("Permission denied"),
            "and the kernel's own cause: {error}"
        );
        assert!(
            denied.render().contains("Hook records unreadable:"),
            "{}",
            denied.render()
        );

        // Readable again: the record is the answer.
        let readable = Diagnosis::read_toward(&home, compatible, Ok(records));
        assert_eq!(readable.records_error, None);
        assert_eq!(
            readable
                .last_report_failure
                .as_ref()
                .map(|failure| failure.pane_id.as_str()),
            Some("w1:p1")
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn runtime_versions_gate_only_the_runtime_with_an_unsupported_hook_schema() {
        assert_eq!(
            parse_version("codex-cli 0.155.1"),
            Some("0.155.1".to_owned())
        );
        assert_eq!(
            parse_version("2.1.278 (Claude Code)"),
            Some("2.1.278".to_owned())
        );
        assert!(version_at_least("0.155.2", "0.155.1"));
        assert!(!version_at_least("0.154.9", "0.155.1"));

        let supported = RuntimeDiagnosis {
            runtime: AgentRuntime::Codex,
            label: "Codex".to_owned(),
            path: "/tmp/hooks.json".to_owned(),
            status: HookStatus::Installed {
                version: HOOK_ENTRY_VERSION,
            },
            current_version: HOOK_ENTRY_VERSION,
            memory_compatibility: MemoryCompatibility::Supported {
                version: "0.155.1".to_owned(),
            },
        };
        let unsupported = RuntimeDiagnosis {
            runtime: AgentRuntime::ClaudeCode,
            label: "Claude Code".to_owned(),
            path: "/tmp/settings.json".to_owned(),
            status: HookStatus::Installed {
                version: HOOK_ENTRY_VERSION,
            },
            current_version: HOOK_ENTRY_VERSION,
            memory_compatibility: MemoryCompatibility::UpdateRequired {
                installed_version: Some("2.1.277".to_owned()),
                minimum_version: "2.1.278".to_owned(),
            },
        };
        assert_eq!(supported.headline(), "Installed (v13)");
        assert_eq!(unsupported.headline(), "Update required");
        assert!(!unsupported.offers_install());
    }
}
