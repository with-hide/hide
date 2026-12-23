//! The device's install kit, run by the helper for the core (PRD
//! device-parity D-09, D-10, D-16).
//!
//! The core uploads every part of a build into `<root>/<version>/`, the
//! folder this helper runs from. Before it installs, the helper points
//! `<root>/current` at that folder, so the hooks, the `hide` link and the
//! plugin name a path that outlives the build (B16), and removes the builds
//! the link no longer leads to and no helper runs from. The root is always the one the running helper
//! was installed under; no request can name another folder. A helper under
//! the default root also retires the old layout's root and bridge folder
//! once nothing names them (`hide_kit::legacy::device`), whose paths are
//! constants of the helper, never a request's.
//!
//! A core or a node that runs a build Hide placed in one of the account's
//! install roots (a login item's core runs one, on a machine that may have
//! no app) keeps its kit from that root too, under the installation name
//! the panes it starts carry, but leaves the builds where the move and the
//! core update put them (`KitPlace::Build`).
//!
//! When the link closes, the serving loop raises its [`Env`]'s stop flag,
//! which ends a child the kit is waiting on, so the helper does not outlive
//! its connection by more than one bounded step (engineering rule 14).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::Value;

use crate::error::{ErrorCode, HostError, HostResult};
use crate::protocol::{AppBeside, KitAction, KitRemoved};
use crate::serve::{Env, KitPlace};

pub use hide_kit::is_build_name;

/// Answers one `kit` request for the node `env` describes: the helper root
/// the running helper was installed under, the build a core or node runs
/// from, or the desktop package it runs from.
pub fn handle(
    action: KitAction,
    cli_dir: &str,
    retirement_projects: &[String],
    env: &Env,
) -> HostResult<Value> {
    let (root, version) = match &env.install.kit {
        KitPlace::Installed { root, version } => (root.clone(), version.clone()),
        KitPlace::Build { root, version } => {
            let home = env.home.clone().ok_or_else(|| {
                HostError::new(
                    ErrorCode::Unsupported,
                    "HOME is not set, so Hide cannot tell where to install",
                )
            })?;
            let answer = run_build(
                &Placement {
                    root: root.clone(),
                    version: version.clone(),
                    home,
                },
                action,
                cli_dir,
                retirement_projects,
                Arc::clone(&env.stop),
                crate::profiles::source(env),
            );
            return settled(env, answer);
        }
        KitPlace::Guest { root, version } => {
            let home = env.home.clone().ok_or_else(|| {
                HostError::new(
                    ErrorCode::Unsupported,
                    "HOME is not set, so Hide cannot tell where to install",
                )
            })?;
            return settled(
                env,
                run_guest(root, version, &home, action, Arc::clone(&env.stop)),
            );
        }
        KitPlace::Bundled(kit_dir) => {
            return settled(
                env,
                bundled(kit_dir, env, action, cli_dir, retirement_projects),
            );
        }
        KitPlace::KeptByAccount => {
            let home = env.home.clone().ok_or_else(|| {
                HostError::new(
                    ErrorCode::Unsupported,
                    "HOME is not set, so Hide cannot tell what this account keeps",
                )
            })?;
            return settled(env, run_kept_by_account(&home, action, env));
        }
        KitPlace::Standalone => {
            return Err(HostError::new(
                ErrorCode::Unsupported,
                hide_kit::STANDALONE_REASON,
            ));
        }
    };
    let home = env.home.clone().ok_or_else(|| {
        HostError::new(
            ErrorCode::Unsupported,
            "The home folder is unknown, so the helper cannot tell where to install",
        )
    })?;
    let answer = run_for_projects(
        &Placement {
            root,
            version,
            home,
        },
        action,
        cli_dir,
        retirement_projects,
        Arc::clone(&env.stop),
        crate::profiles::source(env),
    );
    settled(env, answer)
}

/// A kit answer, after the profiles being removed whose accounts the pass
/// found free of Hide's pieces have left the profile file.
fn settled(env: &Env, answer: HostResult<Value>) -> HostResult<Value> {
    if let Ok(answer) = &answer
        && let Some(profiles) = answer.get("profiles")
        && let Ok(reports) =
            serde_json::from_value::<Vec<hide_kit::ProfileReport>>(profiles.clone())
    {
        crate::profiles::settle_after_kit(env, &reports);
    }
    answer
}

/// The kit target of this node's own installation, for a pass over the
/// profile accounts alone (`hide_kit::apply_profiles`), which names no
/// command folder and changes no build.
pub(crate) fn profile_target(env: &Env) -> HostResult<hide_kit::KitTarget> {
    let home = env.home.clone().ok_or_else(|| {
        HostError::new(
            ErrorCode::Unsupported,
            "HOME is not set, so Hide cannot tell where to install",
        )
    })?;
    kit_target(&env.install.kit, &home, Arc::clone(&env.stop))
}

/// The kit target a node whose kit is `place` installs into for the account
/// at `home`: the installation whose hook entries it writes and judges is its
/// `install`.
pub fn kit_target(
    place: &KitPlace,
    home: &Path,
    stop: Arc<AtomicBool>,
) -> HostResult<hide_kit::KitTarget> {
    let cli_dir = home.join(".local").join("bin");
    match place {
        KitPlace::Installed { root, .. } | KitPlace::Build { root, .. } => {
            Ok(hide_kit::device_target(root, home, &cli_dir, stop))
        }
        KitPlace::Guest { root, .. } => Ok(hide_kit::guest_target(root, home, stop)),
        KitPlace::Bundled(kit_dir) => Ok(hide_kit::local_target(kit_dir, home, stop)),
        KitPlace::KeptByAccount => Ok(hide_kit::kept_elsewhere_target(home, stop)),
        KitPlace::Standalone => Err(HostError::new(
            ErrorCode::Unsupported,
            hide_kit::STANDALONE_REASON,
        )),
    }
}

/// The kit of the machine whose desktop package holds the parts: they stay
/// where the package put them, so nothing is pointed or pruned, and the
/// machine itself is never removed from Hide.
fn bundled(
    kit_dir: &Path,
    env: &Env,
    action: KitAction,
    cli_dir: &str,
    retirement_projects: &[String],
) -> HostResult<Value> {
    let home = env.home.clone().ok_or_else(|| {
        HostError::new(
            ErrorCode::Unsupported,
            "HOME is not set, so Hide cannot tell where to install",
        )
    })?;
    let inputs = Inputs::read(&home, cli_dir, retirement_projects)?;
    let mut target = hide_kit::local_target(kit_dir, &home, Arc::clone(&env.stop));
    target.cli_dir = inputs.cli_dir;
    target.retirement_projects = inputs.projects;
    target.profiles = crate::profiles::source(env);
    let mut report = match action {
        KitAction::Apply | KitAction::Reinstall { .. } => {
            hide_kit::apply(&target, &scope_of(action))
        }
        KitAction::Store { changes } => return to_value(hide_kit::apply_store(&target, changes)),
        KitAction::FollowStore => return to_value(hide_kit::follow_store(&target)),
        KitAction::StoreExport => return to_value(hide_kit::export_store(&target)),
        KitAction::Status => hide_kit::status(&target),
        KitAction::App { .. } => return to_value(AppBeside::Own),
        KitAction::Remove => return Err(not_removed()),
    };
    if let Some(refusal) = report.refused.as_mut() {
        refusal.name_stop(kit_dir, &hide_kit::layout::state_dir_from_process(&home));
    }
    to_value(report)
}

/// A machine that runs Hide itself, as the core or as a node that dials
/// it, keeps its kit when its row goes: it registers again on its next
/// link.
fn not_removed() -> HostError {
    HostError::new(
        ErrorCode::Unsupported,
        "A machine that runs Hide itself is not removed from Hide",
    )
}

/// The kit of a core or node that runs a build Hide placed: it installs
/// from the root's `current`, which it points at this build first so the
/// hooks and the `hide` link name the build that runs, and it removes no
/// build, since the move and the core update own them (`adopt_build`). Public for the core's tests, which place a build
/// folder without a device.
pub fn run_build(
    placement: &Placement,
    action: KitAction,
    cli_dir: &str,
    retirement_projects: &[String],
    stop: Arc<AtomicBool>,
    profiles: Option<hide_kit::ProfileSource>,
) -> HostResult<Value> {
    let home = &placement.home;
    let Inputs { projects, cli_dir } = Inputs::read(home, cli_dir, retirement_projects)?;
    let mut target = hide_kit::device_target(&placement.root, home, &cli_dir, stop);
    target.retirement_projects = projects;
    target.profiles = profiles;
    match action {
        KitAction::Apply | KitAction::Reinstall { .. } => {
            if let Err(refusal) = hide_kit::retirement_preflight(&target) {
                return to_value(hide_kit::KitReport::refused(refusal));
            }
            point_current(&placement.root, &placement.version)?;
            to_value(hide_kit::apply(&target, &scope_of(action)))
        }
        KitAction::Store { changes } => to_value(hide_kit::apply_store(&target, changes)),
        KitAction::FollowStore => to_value(hide_kit::follow_store(&target)),
        KitAction::StoreExport => to_value(hide_kit::export_store(&target)),
        KitAction::Status => to_value(hide_kit::status(&target)),
        KitAction::App { remove } => app_beside(&target, remove),
        KitAction::Remove => Err(not_removed()),
    }
}

/// A kit request to a guest's node, which runs from the build `version`
/// under that guest's install root `root`: the same pass a placed build
/// runs, over the target that keeps to the installation's hook entries
/// and agent pieces (`hide_kit::guest_target`). Its entries name
/// `<root>/current`, pointed at this build first.
pub fn run_guest(
    root: &Path,
    version: &str,
    home: &Path,
    action: KitAction,
    stop: Arc<AtomicBool>,
) -> HostResult<Value> {
    let target = hide_kit::guest_target(root, home, stop);
    match action {
        KitAction::Apply | KitAction::Reinstall { .. } => {
            point_current(root, version)?;
            to_value(hide_kit::apply(&target, &scope_of(action)))
        }
        // The store is the account's, kept by its own Hide; a guest's
        // installation keeps only its hook entries here.
        KitAction::Store { .. } | KitAction::FollowStore | KitAction::StoreExport => {
            Err(HostError::new(
                ErrorCode::Unsupported,
                "A guest's installation does not keep the account's store",
            ))
        }
        KitAction::Status => to_value(hide_kit::status(&target)),
        KitAction::App { .. } => to_value(AppBeside::Own),
        KitAction::Remove => Err(not_removed()),
    }
}

/// Answers one `kit` request of a node that keeps nothing
/// ([`KitPlace::KeptByAccount`]): a pass reads what the account's own Hide
/// keeps and writes nothing (`hide_kit::Keeps::Nothing`).
fn run_kept_by_account(home: &Path, action: KitAction, env: &Env) -> HostResult<Value> {
    let mut target = hide_kit::kept_elsewhere_target(home, Arc::clone(&env.stop));
    // The profiles' accounts read as that Hide's too, and a profile being
    // removed leaves the file: this installation put nothing in its account.
    target.profiles = crate::profiles::source(env);
    match action {
        KitAction::Apply | KitAction::Reinstall { .. } => {
            to_value(hide_kit::apply(&target, &scope_of(action)))
        }
        KitAction::Store { .. } | KitAction::FollowStore | KitAction::StoreExport => {
            Err(HostError::new(
                ErrorCode::Unsupported,
                "The account's own Hide keeps the account's store",
            ))
        }
        KitAction::Status => to_value(hide_kit::status(&target)),
        KitAction::App { .. } => to_value(AppBeside::Own),
        KitAction::Remove => Err(not_removed()),
    }
}

/// Where the running helper was installed.
#[derive(Debug)]
pub struct Placement {
    pub root: PathBuf,
    pub version: String,
    pub home: PathBuf,
}

/// The programs a build Hide places holds beside its `hided`, which the kit
/// links and names in the hooks it writes.
const BUILD_PROGRAMS: [&str; 2] = ["hide", "hide-agent-hooks"];

/// The root and build of a program Hide placed for the account at `home`:
/// in one of that account's own install roots
/// ([`hide_kit::layout::placed_roots`]: `~/.hide/host-helper`,
/// `~/.hide/core`), in a build folder holding the kit's other programs
/// beside it. A copy anywhere else,
/// or a lone `hided` there, is no build Hide placed, so it installs nothing
/// into the account: a development build copied into a folder of that
/// name, or a fixture's build while HOME is the operator's.
pub(crate) fn placed_build(executable: &Path, home: &Path) -> Option<(PathBuf, String)> {
    let (root, version) = build_layout(executable)?;
    let canonical = hide_platform::fs::identity::canonical;
    let in_own_root = hide_kit::layout::placed_roots(home).iter().any(|own| {
        root == *own
            || matches!((canonical(&root), canonical(own)), (Ok(root), Ok(own)) if root == own)
    });
    let whole = BUILD_PROGRAMS.iter().all(|program| {
        root.join(&version)
            .join(format!("{program}{}", std::env::consts::EXE_SUFFIX))
            .is_file()
    });
    (in_own_root && whole && executable.is_file()).then_some((root, version))
}

/// The root and build of a program at `<root>/<16 hex>/<program>`, the
/// folder every install of a build into a helper root makes.
/// The Hide installation a pane holder's pane belongs to, as the pane names
/// it ([`hide_agent_hooks::route::INSTALL_VARIABLE`] and
/// [`hide_agent_hooks::route::CLI_VARIABLE`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneInstall {
    /// The installation's name, the one its hook entries carry.
    pub id: String,
    /// Its own `hide` command, at a path that outlives one build.
    pub cli: PathBuf,
    /// The folder a pane's `PATH` starts with, which holds this
    /// installation's `hide` and nothing else (`hide_kit::current::path_folder`),
    /// so the pane's `hide` is its own whoever holds the account's command
    /// folder; `None` where the pane's `hide` hands itself over instead.
    pub path_first: Option<PathBuf>,
}

impl PaneInstall {
    /// The variables that name this installation in a pane.
    pub fn variables(&self) -> [(std::ffi::OsString, std::ffi::OsString); 2] {
        [
            (
                hide_agent_hooks::route::INSTALL_VARIABLE.into(),
                self.id.clone().into(),
            ),
            (
                hide_agent_hooks::route::CLI_VARIABLE.into(),
                self.cli.clone().into_os_string(),
            ),
        ]
    }
}

/// The installation the program at `executable` belongs to: the desktop
/// package it runs from, or the helper root its build sits in (a device
/// helper's, or a build Hide placed there), whose `current` leads to the
/// build that runs now. A Cargo build or any other copy belongs to none.
fn pane_install(executable: &Path) -> Option<PaneInstall> {
    let cli = if cfg!(windows) { "hide.exe" } else { "hide" };
    if let Some(kit_dir) = hide_kit::bundled_kit_dir(executable) {
        return Some(PaneInstall {
            id: hide_agent_hooks::route::APP_INSTALL.to_owned(),
            cli: kit_dir.join(cli),
            path_first: None,
        });
    }
    let (root, _) = build_layout(executable)?;
    Some(of_root(&root))
}

/// The installation of the install root `root`: its name, the `hide` its
/// `current` leads to, and the folder a pane's `PATH` starts with.
fn of_root(root: &Path) -> PaneInstall {
    PaneInstall {
        id: hide_kit::layout::install_of_root(root),
        cli: hide_kit::layout::cli_of_root(root),
        path_first: hide_kit::current::path_folder(root),
    }
}

/// The Hide installation a process is (docs/agent-hooks.md, More than one
/// Hide on an account), decided once by its role at its start and handed by
/// value to what starts its panes, writes and judges its hooks, and answers
/// a pane's `hide`: the name its panes carry is the name its kit's hook
/// entries carry, so the hook a start is judged on is the one that acts in
/// the panes it starts. No process-wide cell holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    /// Where its kit takes its parts from, which names the hook entries it
    /// writes and judges.
    pub kit: KitPlace,
    /// The installation its panes name: the one whose hook entries `kit`
    /// writes, or, on a folder a split left ([`Installation::left_by_split`]),
    /// the one the panes there already name; none for a process that
    /// installs nothing, whose panes the account's other installations' hooks
    /// act in.
    pub panes: Option<PaneInstall>,
    /// The other names whose panes it answers, each answer naming the pane's
    /// own: the panes an earlier start named under another name, which
    /// outlive a start. Such a pane reaches it by a reference it holds;
    /// bridge discovery declares and finds [`Installation::id`] alone.
    pub also: Vec<String>,
}

/// A process that installs nothing and whose panes name no installation,
/// until its role says what it is.
impl Default for Installation {
    fn default() -> Self {
        Self {
            kit: KitPlace::Standalone,
            panes: None,
            also: Vec::new(),
        }
    }
}

impl Installation {
    /// The installation of a process whose kit is `kit`, running `program`:
    /// a desktop package names the app; a build in an install root, a
    /// guest's build and a device's helper name their root's installation; a
    /// process that installs nothing names none, as a development build
    /// does. It also answers `also`, and the name its program carries by
    /// its folder when that is another, which panes an earlier start of the
    /// same program named before its kit was decided (before 1.2.13) still
    /// carry.
    pub fn of(kit: KitPlace, program: &Path, also: &[String]) -> Self {
        let panes = match &kit {
            KitPlace::Bundled(kit_dir) => Some(PaneInstall {
                id: hide_agent_hooks::route::APP_INSTALL.to_owned(),
                cli: kit_dir.join(if cfg!(windows) { "hide.exe" } else { "hide" }),
                path_first: None,
            }),
            KitPlace::Installed { root, .. }
            | KitPlace::Build { root, .. }
            | KitPlace::Guest { root, .. } => Some(of_root(root)),
            KitPlace::KeptByAccount | KitPlace::Standalone => None,
        };
        let mut also = also.to_vec();
        if let Some(own) = pane_install(program)
            && panes.as_ref().map(|named| &named.id) != Some(&own.id)
            && !also.contains(&own.id)
        {
            also.push(own.id);
        }
        Self { kit, panes, also }
    }

    /// The installation of a guest's node on the folder a split left this
    /// account (PRD device-connect-iroh D-46): its panes, those the split
    /// left and those it starts, name the installation the split recorded,
    /// this machine's own Hide, whose hook entries act in them and which
    /// keeps and judges those entries itself. The node keeps nothing of its
    /// own ([`KitPlace::KeptByAccount`]): its kit reads every part as that
    /// Hide's, so no start there is judged on entries that act in no pane.
    pub fn left_by_split(panes: Option<PaneInstall>) -> Self {
        Self {
            kit: KitPlace::KeptByAccount,
            panes,
            also: Vec::new(),
        }
    }

    /// The name its panes carry.
    pub fn id(&self) -> Option<&str> {
        self.panes.as_ref().map(|install| install.id.as_str())
    }

    /// The name it answers a pane naming `asked` as: that name when it is one
    /// of [`Installation::also`], so the answer confirms the pane's own, and
    /// its own otherwise.
    pub fn answering_as<'a>(&'a self, asked: Option<&'a str>) -> Option<&'a str> {
        match asked {
            Some(asked) if self.also.iter().any(|name| name == asked) => Some(asked),
            _ => self.id(),
        }
    }
}

pub(crate) fn build_layout(executable: &Path) -> Option<(PathBuf, String)> {
    let version_dir = executable.parent()?;
    let version = version_dir
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_build_name(name))?;
    let root = version_dir.parent()?;
    Some((root.to_path_buf(), version.to_owned()))
}

/// Runs `action` for a helper placed at `placement`. Public for the core's
/// tests, which place a helper folder without a device.
pub fn run(
    placement: &Placement,
    action: KitAction,
    cli_dir: &str,
    stop: Arc<AtomicBool>,
) -> HostResult<Value> {
    run_for_projects(placement, action, cli_dir, &[], stop, None)
}

fn run_for_projects(
    placement: &Placement,
    action: KitAction,
    cli_dir: &str,
    retirement_projects: &[String],
    stop: Arc<AtomicBool>,
    profiles: Option<hide_kit::ProfileSource>,
) -> HostResult<Value> {
    let home = &placement.home;
    let Inputs { projects, cli_dir } = Inputs::read(home, cli_dir, retirement_projects)?;
    let target = || {
        let mut target =
            hide_kit::device_target(&placement.root, home, &cli_dir, Arc::clone(&stop));
        target.retirement_projects = projects.clone();
        target.profiles = profiles.clone();
        target
    };
    match action {
        KitAction::Apply | KitAction::Reinstall { .. } => {
            if let Err(refusal) = hide_kit::retirement_preflight(&target()) {
                return to_value(hide_kit::KitReport::refused(refusal));
            }
            point_current(&placement.root, &placement.version)?;
            remove_other_builds(&placement.root, &placement.version);
            let report = hide_kit::apply(&target(), &scope_of(action));
            to_value(report)
        }
        KitAction::Store { changes } => to_value(hide_kit::apply_store(&target(), changes)),
        KitAction::FollowStore => to_value(hide_kit::follow_store(&target())),
        KitAction::StoreExport => to_value(hide_kit::export_store(&target())),
        KitAction::Status => to_value(hide_kit::status(&target())),
        KitAction::App { remove } => app_beside(&target(), remove),
        KitAction::Remove => {
            let kit = hide_kit::remove(&target());
            to_value(KitRemoved {
                kit,
                helper_root: remove_root(&placement.root),
            })
        }
    }
}

/// The paths a `kit` request names, expanded under the node's home.
struct Inputs {
    projects: Vec<PathBuf>,
    cli_dir: PathBuf,
}

impl Inputs {
    fn read(home: &Path, cli_dir: &str, retirement_projects: &[String]) -> HostResult<Self> {
        let projects = retirement_projects
            .iter()
            .map(|project| expand(project, home))
            .collect::<HostResult<Vec<_>>>()?;
        let cli_dir = expand(cli_dir, home)?;
        Ok(Self { projects, cli_dir })
    }
}

/// What an `apply` or `reinstall` asks the kit to do.
fn scope_of(action: KitAction) -> hide_kit::Scope {
    match action {
        KitAction::Reinstall {
            components,
            agents_on,
            agents_off,
            codex_daemon_off,
        } => {
            let scope = hide_kit::Scope::reinstall(components).merge(hide_kit::Scope::agents(
                agents_on.iter().map(String::as_str),
                agents_off.iter().map(String::as_str),
            ));
            if codex_daemon_off {
                scope.merge(hide_kit::Scope::codex_daemon_off())
            } else {
                scope
            }
        }
        _ => hide_kit::Scope::automatic(),
    }
}

fn to_value(value: impl serde::Serialize) -> HostResult<Value> {
    serde_json::to_value(value).map_err(|error| {
        HostError::new(
            ErrorCode::Io,
            format!("The kit answer could not be encoded: {error}"),
        )
    })
}

/// `~/rest` under `home`, or an absolute path as it is.
fn expand(path: &str, home: &Path) -> HostResult<PathBuf> {
    let expanded = match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        // The core's own node on Windows names its own folders natively.
        None if path.starts_with('/') || Path::new(path).is_absolute() => PathBuf::from(path),
        None => {
            return Err(HostError::new(
                ErrorCode::InvalidPath,
                format!("{path:?} must be absolute or start with ~/"),
            ));
        }
    };
    if expanded
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(HostError::new(
            ErrorCode::InvalidPath,
            format!("{path:?} is not a plain path"),
        ));
    }
    Ok(expanded)
}

/// Points `<root>/current` at `version` (`hide_kit::current::point`).
fn point_current(root: &Path, version: &str) -> HostResult<()> {
    hide_kit::current::point(root, version).map_err(|error| {
        HostError::new(
            ErrorCode::Io,
            format!(
                "{} could not be pointed at {version}: {error}",
                root.join(hide_kit::CURRENT).display()
            ),
        )
    })
}

/// The build folders under `root` other than `keep`: only names the core's
/// install creates.
fn builds(root: &Path, keep: Option<&str>) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| is_build_name(name) && Some(name) != keep)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
        })
        .map(|entry| entry.path())
        .collect()
}

/// Removes the builds `current` no longer leads to that no process runs
/// ([`remove_builds`]). Two Hide builds that reach one device account take
/// turns at `current`; a build whose helper still serves another
/// connection is that connection's, so it stays until a pass after the
/// helper ends.
fn remove_other_builds(root: &Path, keep: &str) {
    remove_builds(root, &[keep]);
}

/// What [`remove_builds`] did under an install root.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    /// The builds removed, by name, in order.
    pub removed: Vec<String>,
    /// The build `current` was pointed at because the build it led to was
    /// no longer there, or why it could not be; `None` when it was left.
    pub current: Option<Result<String, String>>,
}

/// Removes every build under the install root `root` but those named in
/// `keep` and those a process on this machine runs, the one pass every
/// removal of builds that may still run goes through. Two installations
/// can share one root, and each knows only its own builds: a core moved
/// before 1.2.0 runs from the device helper's root, which a guest's node
/// takes over as its install root (`hide_kit::layout::GuestPlace`), and
/// room made there for that guest's next build took the build the core ran
/// from, so every agent start after it failed with the holder's files gone
/// (with-hide/hide#4015). When `current` then leads to a build that is not
/// there, it is pointed at the newest build that runs: the hook entries
/// and the `hide` command of the installation still running there name
/// `<root>/current`, and removing a guest that shared the root left them
/// naming nothing until that installation's next kit pass. With no build
/// running, `current` is left, since nothing runs from the root.
pub fn remove_builds(root: &Path, keep: &[&str]) -> Removed {
    let named = |build: &PathBuf| {
        build
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
    };
    let mut removed: Vec<String> = builds(root, None)
        .into_iter()
        .filter(|build| named(build).is_none_or(|name| !keep.contains(&name.as_str())))
        .filter(|build| remove_build(build))
        .filter_map(|build| named(&build))
        .collect();
    removed.sort();
    let current = hide_kit::current::build(root)
        .filter(|led| !root.join(led).is_dir())
        .and_then(|_| newest_running(root))
        .map(|running| {
            point_current(root, &running)
                .map(|()| running)
                .map_err(|error| error.message)
        });
    Removed { removed, current }
}

/// Removes the build folder `build` unless a process on this machine runs
/// its `hided`, and answers whether it went. A build whose `hided` cannot
/// be looked up counts as running, since keeping it costs only the space
/// until the next pass.
fn remove_build(build: &Path) -> bool {
    !runs(build) && std::fs::remove_dir_all(build).is_ok()
}

/// The newest build under `root` that a process on this machine runs, by
/// when its folder last changed.
fn newest_running(root: &Path) -> Option<String> {
    builds(root, None)
        .into_iter()
        .filter(|build| runs(build))
        .max_by_key(|build| {
            std::fs::metadata(build)
                .and_then(|found| found.modified())
                .ok()
        })
        .and_then(|build| build.file_name()?.to_str().map(str::to_owned))
}

/// Takes the hook entries of the installation under the install root
/// `root` off the account at `home` (`hide_kit::remove_guest`), unless a
/// process on this machine runs a build under that root ([`runs`]): that
/// installation is then still in use, and its entries stay. The device
/// helper's root a guest took over is also the root a core moved there
/// before 1.2.0 runs from, under the same installation name, so taking a
/// leaving guest's entries took that core's too (with-hide/hide#4015).
/// `None` says nothing was taken.
pub fn remove_installation_hooks(root: &Path, home: &Path) -> Option<hide_kit::RemoveReport> {
    if builds(root, None).iter().any(|build| runs(build)) {
        return None;
    }
    Some(hide_kit::remove_guest(root, home))
}

/// The desktop app beside the installation of `target`: what it left on the
/// account, or, with `remove`, what taking it off did. While the app's Hide
/// still runs on this machine ([`runs`]) nothing is taken: its panes' agents
/// report through those entries.
fn app_beside(target: &hide_kit::KitTarget, remove: bool) -> HostResult<Value> {
    let folders = hide_kit::app_folders(&target.home);
    let running = folders.iter().any(|folder| runs(folder));
    let hided = format!("hided{}", std::env::consts::EXE_SUFFIX);
    to_value(if remove && !running {
        AppBeside::Removed(hide_kit::remove_app(target))
    } else {
        AppBeside::Left {
            running,
            present: folders.iter().any(|folder| folder.join(&hided).is_file()),
            pieces: hide_kit::app_pieces(target),
        }
    })
}

/// Whether a process on this machine runs the `hided` of `build`.
fn runs(build: &Path) -> bool {
    let program = build.join(format!("hided{}", std::env::consts::EXE_SUFFIX));
    match hide_platform::fs::identity::file_id(&program) {
        Ok(file) => hide_platform::process::running(&file).map_or(true, |found| !found.is_empty()),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// A core update's end on the machine running the core (PRD
/// core-host-node-move B10): `<root>/current` leads to `version`, the build
/// the core now runs, and every build but it and `kept` that no process
/// runs is removed ([`remove_builds`]), so the other build of the update
/// stays for the next connection and no more than two of the core's own
/// are kept. A build another process still runs, such as a guest node's in
/// the helper root a guest took over, stays.
pub fn adopt_build(root: &Path, version: &str, kept: &str) -> HostResult<()> {
    point_current(root, version)?;
    remove_builds(root, &[version, kept]);
    Ok(())
}

/// Removes every build, `current` and then the root itself, which
/// is removed only when nothing else is left in it: the root is the folder
/// the operator allowed Hide to own, but a file someone else put there is not
/// Hide's to delete.
fn remove_root(root: &Path) -> hide_kit::RemoveOutcome {
    let mut failures = Vec::new();
    for build in builds(root, None) {
        if let Err(error) = std::fs::remove_dir_all(&build) {
            failures.push(format!("{} stayed: {error}", build.display()));
        }
    }
    if let Err(error) = hide_kit::current::remove(root) {
        failures.push(format!(
            "{} stayed: {error}",
            root.join(hide_kit::CURRENT).display()
        ));
    }
    if !failures.is_empty() {
        return hide_kit::RemoveOutcome::Failed {
            reason: failures.join("; "),
        };
    }
    match std::fs::remove_dir(root) {
        Ok(()) => hide_kit::RemoveOutcome::Removed,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            hide_kit::RemoveOutcome::Absent
        }
        Err(_) => hide_kit::RemoveOutcome::Kept {
            reason: format!(
                "{} holds files Hide did not put there, so it stays",
                root.display()
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The node on a folder a split left keeps nothing
    /// ([`KitPlace::KeptByAccount`]): the account's store and taking the
    /// machine off Hide are its own Hide's, so both are refused and nothing
    /// lands in the home.
    #[test]
    fn a_node_that_keeps_nothing_refuses_the_store_and_a_removal() {
        let home = tempfile::tempdir().unwrap();
        let mut env = Env::standalone(Some(home.path().to_path_buf()));
        env.install.kit = KitPlace::KeptByAccount;
        // Raised, so the kit asks no login shell for its search.
        env.stop = Arc::new(AtomicBool::new(true));
        for action in [
            KitAction::Store {
                changes: Vec::new(),
            },
            KitAction::FollowStore,
            KitAction::StoreExport,
            KitAction::Remove,
        ] {
            let refused = handle(action.clone(), "", &[], &env).unwrap_err();
            assert_eq!(refused.code, ErrorCode::Unsupported, "{action:?}");
        }
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    /// A device helper started with a home of its own
    /// (`HIDE_DEV_DEVICE_HOME`) keeps every place its kit and state write
    /// under that home, whatever the account's environment still says: the
    /// start step replaces the platform's home variable, clears
    /// [`HOME_FOLDER_VARIABLES`] and sets each agent's home variable inside
    /// it, and every other variable here names a
    /// folder of the account's (Windows OpenSSH sets `HOME` beside the
    /// `USERPROFILE` the start step replaces, and a kit that read `HOME`
    /// there wrote the account's own hook files).
    #[test]
    fn every_kit_location_follows_the_home_the_platform_names() {
        use crate::serve::{HOME_FOLDER_VARIABLES, agent_home_variables};
        use hide_agent_adapter::{ADAPTERS, AccountPath, NodeEnv, Profile};
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("own");
        let account = dir.path().join("account");
        let inherited = |name: &str| {
            if name == hide_platform::host::HOME_VARIABLE {
                Some(own.clone().into_os_string())
            } else {
                Some(account.join(name).into_os_string())
            }
        };
        // Left as the account has them, the state folder is theirs.
        let env = Env::of_variables(&inherited);
        assert!(!env.state.unwrap().starts_with(&own));

        let agents = agent_home_variables();
        let started = |name: &str| {
            if HOME_FOLDER_VARIABLES.contains(&name) {
                None
            } else if let Some((_, folder)) = agents.iter().find(|(variable, _)| *variable == name)
            {
                Some(own.join(folder).into_os_string())
            } else {
                inherited(name)
            }
        };
        let env = Env::of_variables(&started);
        assert_eq!(env.home.as_deref(), Some(own.as_path()));
        assert_eq!(
            env.state.as_deref(),
            Some(own.join(".hide").join("state").as_path())
        );
        let home = env.home.unwrap();
        let inputs = Inputs::read(&home, "~/.local/bin", &["~/work".to_owned()]).unwrap();
        let mut locations = vec![hide_kit::kit_state_dir(&home), inputs.cli_dir];
        locations.extend(inputs.projects);
        locations.extend(
            hide_agent_hooks::runtime::AgentRuntime::ALL.map(|runtime| runtime.config_path(&home)),
        );
        // Each agent's places as Hide reads them for a pane there: its
        // default account, following the variables the start step sets.
        for agent in ADAPTERS {
            let mut node = NodeEnv::new(Some(home.clone()));
            for (variable, _) in agents.iter() {
                node = node.with_variable(variable, started(variable));
            }
            let account = agent
                .resolve(&Profile::builtin_default(agent.id), &node)
                .unwrap();
            locations.extend(
                AccountPath::ALL
                    .into_iter()
                    .filter_map(|path| account.path(path).map(Path::to_path_buf)),
            );
        }
        for location in locations {
            assert!(
                location.starts_with(&own),
                "{} is outside the helper's home",
                location.display()
            );
        }
    }

    fn placed(dir: &Path, version: &str) -> Placement {
        let root = dir.join("host-helper");
        std::fs::create_dir_all(root.join(version)).unwrap();
        std::fs::write(root.join(version).join("hided"), b"helper").unwrap();
        // What `current` leads to.
        programs(&root.join(version), &["hide", "hide-agent-hooks"]);
        Placement {
            root,
            version: version.to_owned(),
            home: dir.join("home"),
        }
    }

    #[test]
    fn only_a_helper_in_a_build_folder_runs_the_kit() {
        assert_eq!(
            KitPlace::installed(Path::new(
                "/home/me/.local/share/hide/host-helper/0123456789abcdef/hided",
            )),
            KitPlace::Installed {
                root: PathBuf::from("/home/me/.local/share/hide/host-helper"),
                version: "0123456789abcdef".to_owned(),
            }
        );
        for elsewhere in [
            "/work/hide/target/debug/hided",
            "/home/me/.local/share/hide/host-helper/current/hided",
            "/Applications/hide.app/Contents/Resources/hided",
        ] {
            assert_eq!(
                KitPlace::installed(Path::new(elsewhere)),
                KitPlace::Standalone,
                "{elsewhere}"
            );
        }
    }

    /// Writes each of `programs` into `folder` as this system names a
    /// program, and answers the path of the first.
    /// Whether the `hide` that `<root>/current` leads to is build
    /// `version`'s, as a pane or a hook running it finds.
    fn current_runs(root: &Path, version: &str) -> bool {
        let hide = format!("hide{}", std::env::consts::EXE_SUFFIX);
        std::fs::read(root.join(hide_kit::CURRENT).join(&hide)).ok()
            == Some(std::fs::read(root.join(version).join(&hide)).unwrap())
    }

    fn programs(folder: &Path, programs: &[&str]) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        for program in programs {
            let file = folder.join(format!("{program}{}", std::env::consts::EXE_SUFFIX));
            // Each folder's copy is its own, so a test can tell which
            // build `current` leads to by what its programs hold.
            std::fs::write(file, folder.file_name().unwrap().as_encoded_bytes()).unwrap();
        }
        folder.join(format!("{}{}", programs[0], std::env::consts::EXE_SUFFIX))
    }

    /// A core or a node installs the kit only from a program Hide put on
    /// the machine: the app's package on each system (a macOS bundle, a
    /// Linux or Windows package's resources, a Windows build's runtime
    /// copy), or a whole build in one of the account's own install roots
    /// (`a_process_s_panes_name_the_installation_its_kit_writes_the_hooks_of`).
    /// A copy of a build anywhere else, a
    /// lone `hided` in a build folder, a development build, or a node with
    /// no home installs nothing into the account.
    #[test]
    fn a_core_installs_from_its_package_or_a_placed_build_and_never_from_another_copy() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let place = |executable: &Path| KitPlace::of_program(executable, Some(&home));

        assert_eq!(
            place(Path::new("/Applications/hide.app/Contents/Resources/hided")),
            KitPlace::Bundled(PathBuf::from("/Applications/hide.app/Contents/Resources"))
        );
        let package = dir.path().join("hide-package");
        programs(&package, &["hide"]);
        let resources = package.join("resources");
        let unpacked = programs(&resources, &["hided"]);
        std::fs::write(resources.join("app.asar"), b"shell").unwrap();
        assert_eq!(place(&unpacked), KitPlace::Bundled(resources));
        let copy = home.join(".hide/runtime/0.4.0-0123456789ab");
        let runtime = programs(&copy, &["hided", "hide", "hide-agent-hooks", "hide-holder"]);
        std::fs::write(copy.join(hide_kit::runtime::MARKER), "0.4.0-0123456789ab").unwrap();
        assert_eq!(place(&runtime), KitPlace::Bundled(copy));

        let helper_root = hide_kit::layout::helper_root(&home);
        let whole = ["hided", "hide", "hide-agent-hooks"];
        let placed = programs(&helper_root.join("0123456789abcdef"), &whole);
        assert_eq!(
            place(&placed),
            KitPlace::Build {
                root: helper_root.clone(),
                version: "0123456789abcdef".to_owned(),
            }
        );
        assert_eq!(KitPlace::of_program(&placed, None), KitPlace::Standalone);

        let stray = programs(&dir.path().join("Downloads/0123456789abcdef"), &whole);
        let lone = programs(&helper_root.join("fedcba9876543210"), &["hided"]);
        let current = helper_root.join("current/hided");
        let debug = programs(&dir.path().join("hide/target/debug"), &whole);
        for elsewhere in [stray, lone, current, debug] {
            assert_eq!(
                place(&elsewhere),
                KitPlace::Standalone,
                "{}",
                elsewhere.display()
            );
        }
    }

    /// A process's panes name the installation whose hook entries its kit
    /// writes and judges (`Installation::of`, against the kit's own target,
    /// `kit_target`), so their hooks act
    /// in them: the app's package names the app, a whole build in either
    /// install root Hide places builds in for the account names that root,
    /// and a program that installs nothing names none while it still
    /// answers the panes an earlier start named by its folder, which
    /// outlive a start. On 2026-11-26 a Mac connected as a server ran its
    /// core from `~/.hide/core`, its panes named that root, its kit
    /// installed nothing, and no agent it started ever reported its session.
    #[test]
    fn a_process_s_panes_name_the_installation_its_kit_writes_the_hooks_of() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let whole = ["hided", "hide", "hide-agent-hooks"];
        let helper_root = hide_kit::layout::helper_root(&home);
        let core_root = hide_kit::layout::core_root(&home);
        let downloads = dir.path().join("Downloads");
        let in_helper_root = programs(&helper_root.join("0123456789abcdef"), &whole);
        let in_core_root = programs(&core_root.join("0123456789abcdef"), &whole);
        let lone_in_core_root = programs(&core_root.join("fedcba9876543210"), &["hided"]);
        let stray = programs(&downloads.join("0123456789abcdef"), &whole);
        let bundle = Path::new("/Applications/hide.app/Contents/Resources/hided");
        let named = |place: &KitPlace, program: &Path, also: &[String]| {
            let install = Installation::of(place.clone(), program, also);
            let written = kit_target(place, &home, Arc::default())
                .ok()
                .map(|target| target.install);
            assert_eq!(install.id().map(str::to_owned), written, "{place:?}");
            (install.id().map(str::to_owned), install.also)
        };
        let of_program = |program: &Path| KitPlace::of_program(program, Some(&home));
        let root = |root: &Path| format!("root:{}", root.display());
        let none: Vec<String> = Vec::new();

        assert_eq!(
            named(&of_program(bundle), bundle, &[]),
            (Some("app".to_owned()), none.clone())
        );
        assert_eq!(
            named(&of_program(&in_helper_root), &in_helper_root, &[]),
            (Some(root(&helper_root)), none.clone())
        );
        assert_eq!(
            named(&of_program(&in_core_root), &in_core_root, &[]),
            (Some(root(&core_root)), none.clone())
        );
        assert_eq!(
            named(&of_program(&lone_in_core_root), &lone_in_core_root, &[]),
            (None, vec![root(&core_root)])
        );
        assert_eq!(
            named(&of_program(&stray), &stray, &[]),
            (None, vec![root(&downloads)])
        );
        // A guest's node and a device's helper name their own root too.
        let guest_root = dir.path().join("state/g/0123456789abcdef/i");
        let in_guest_root = programs(&guest_root.join("0123456789abcdef"), &whole);
        let guest = KitPlace::Guest {
            root: guest_root.clone(),
            version: "0123456789abcdef".to_owned(),
        };
        assert_eq!(
            named(&guest, &in_guest_root, &[]),
            (
                Some(format!("guest-root:{}", guest_root.display())),
                none.clone()
            )
        );
        assert_eq!(
            named(&KitPlace::installed(&in_helper_root), &in_helper_root, &[]),
            (Some(root(&helper_root)), none.clone())
        );
        // A login item's copy of the app's build installs the app's kit and
        // answers as the app, and still for the panes of its own root.
        let package = PathBuf::from("/Applications/hide.app/Contents/Resources");
        assert_eq!(
            named(
                &KitPlace::Bundled(package),
                &in_core_root,
                &["app".to_owned()]
            ),
            (
                Some("app".to_owned()),
                vec!["app".to_owned(), root(&core_root)]
            )
        );
    }

    /// A moved core's pass installs from the build it runs and keeps the
    /// build a core update may go back to (`adopt_build`): `current` leads
    /// to the running build before anything is installed, and no other
    /// build is removed. Another kit holds the account and the core is
    /// quitting, so the pass ends there, before any part or child.
    #[test]
    fn a_core_s_kit_points_current_at_its_build_and_removes_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let previous = placed(dir.path(), "aaaaaaaaaaaaaaaa");
        let placement = placed(dir.path(), "bbbbbbbbbbbbbbbb");
        hide_platform::fs::link::create_link(
            Path::new(&previous.version),
            &placement.root.join("current"),
        )
        .unwrap();
        let kit_folder = placement.home.join(".hide/kit");
        hide_platform::fs::private::create_dir_all(&kit_folder).unwrap();
        let held = hide_platform::fs::lock::lock_file(
            hide_platform::fs::private::open_or_create_file(&kit_folder.join(".lock")).unwrap(),
            hide_platform::fs::lock::Mode::Exclusive,
            std::time::Duration::from_secs(5),
            &|| false,
        )
        .unwrap();

        let report = run_build(
            &placement,
            KitAction::Apply,
            "~/.local/bin",
            &[],
            Arc::new(AtomicBool::new(true)),
            None,
        )
        .unwrap();
        drop(held);
        let report: hide_kit::KitReport = serde_json::from_value(report).unwrap();
        assert!(
            report.components.iter().all(|part| {
                part.state == hide_kit::ComponentState::Failed
                    && part.reason.as_deref() == Some("Hide is quitting")
            }),
            "{report:?}"
        );
        assert!(current_runs(&placement.root, &placement.version));
        assert!(
            placement
                .root
                .join(&previous.version)
                .join("hided")
                .is_file()
        );
        assert!(!placement.home.join(".local/bin").exists());

        let refused = run_build(
            &placement,
            KitAction::Remove,
            "~/.local/bin",
            &[],
            Arc::default(),
            None,
        )
        .unwrap_err();
        assert_eq!(refused.code, ErrorCode::Unsupported);
        assert!(placement.root.join(&placement.version).is_dir());
    }

    #[test]
    fn an_install_points_current_at_the_running_build_and_drops_older_ones() {
        let dir = tempfile::tempdir().unwrap();
        let older = placed(dir.path(), "aaaaaaaaaaaaaaaa");
        let placement = placed(dir.path(), "bbbbbbbbbbbbbbbb");
        std::fs::write(placement.root.join("notes.txt"), b"mine").unwrap();
        hide_platform::fs::link::create_link(
            Path::new(&older.version),
            &placement.root.join("current"),
        )
        .unwrap();

        point_current(&placement.root, &placement.version).unwrap();
        remove_other_builds(&placement.root, &placement.version);

        assert!(current_runs(&placement.root, "bbbbbbbbbbbbbbbb"));
        assert!(!placement.root.join(&older.version).exists());
        assert!(
            placement
                .root
                .join(hide_kit::CURRENT)
                .join(format!("hide{}", std::env::consts::EXE_SUFFIX))
                .is_file()
        );
        // Only build folders are Hide's to remove.
        assert!(placement.root.join("notes.txt").is_file());
    }

    /// Two Hide builds that reach one device account take turns at
    /// `current`: the build whose helper still runs for the other
    /// connection stays whole, through a core update in the same root too,
    /// `current` follows it when the build it led to goes, and it goes on
    /// the first pass after its helper ends.
    #[test]
    fn a_build_whose_helper_still_runs_stays_through_an_install_and_a_core_update() {
        let dir = tempfile::tempdir().unwrap();
        let older = placed(dir.path(), "aaaaaaaaaaaaaaaa");
        let placement = placed(dir.path(), "bbbbbbbbbbbbbbbb");
        let build = older.root.join(&older.version);
        let helper = build.join(format!("hided{}", std::env::consts::EXE_SUFFIX));
        let mut running = run_stand_in(&helper);
        wait_for("the copied helper to run", || runs(&build));

        remove_other_builds(&placement.root, &placement.version);
        adopt_build(&placement.root, &placement.version, "cccccccccccccccc").unwrap();
        // Windows refuses to delete a running program and removes the rest
        // of its folder, so the programs beside it are what says it stayed.
        let whole = || {
            ["hided", "hide", "hide-agent-hooks"].iter().all(|program| {
                build
                    .join(format!("{program}{}", std::env::consts::EXE_SUFFIX))
                    .is_file()
            })
        };
        let kept = whole();
        // `current` leads to a build that goes: it follows the one that runs.
        point_current(&placement.root, &placement.version).unwrap();
        let led = placement.root.join(&placement.version);
        let pruned = remove_builds(&placement.root, &[]);
        let followed = hide_kit::current::build(&placement.root);
        let still_whole = whole();
        running.kill().unwrap();
        running.wait().unwrap();
        assert!(kept, "the build a helper runs from stays whole");
        assert_eq!(pruned.removed, [placement.version.as_str()]);
        assert!(!led.exists());
        assert_eq!(pruned.current, Some(Ok(older.version.clone())));
        assert_eq!(followed.as_deref(), Some(older.version.as_str()));
        assert!(still_whole);

        remove_other_builds(&placement.root, &older.version);
        assert!(build.is_dir(), "the build `current` leads to stays");
        remove_builds(&placement.root, &[]);
        assert!(!build.exists());
    }

    /// The desktop app beside this installation is taken off only once its
    /// Hide no longer runs on the machine: its panes' agents report through
    /// the entries that would go (with-hide/hide#3848).
    #[test]
    fn an_app_whose_hide_still_runs_is_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let placement = placed(dir.path(), "aaaaaaaaaaaaaaaa");
        let package = dir.path().join("Hide.app/Contents/Resources");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::create_dir_all(placement.home.join(".claude")).unwrap();
        let program = |name: &str| package.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(program("hide-agent-hooks"), "").unwrap();
        let state = placement.home.join(".hide/state");
        hide_agent_hooks::install::install(
            hide_agent_hooks::AgentRuntime::ClaudeCode,
            &placement.home,
            hide_agent_hooks::route::HookTarget::new(&program("hide-agent-hooks"), &state)
                .and_then(|target| target.of_install(hide_agent_hooks::route::APP_INSTALL))
                .unwrap(),
        )
        .unwrap();
        let ask = |remove| -> AppBeside {
            let answer = run_build(
                &placement,
                KitAction::App { remove },
                "~/.local/bin",
                &[],
                Arc::default(),
                None,
            )
            .unwrap();
            serde_json::from_value(answer).unwrap()
        };
        let hooked = || !hide_kit::app_folders(&placement.home).is_empty();

        let mut running = run_stand_in(&program("hided"));
        wait_for("the app's stand-in to run", || runs(&package));
        let refused = ask(true);
        let kept = hooked();
        running.kill().unwrap();
        running.wait().unwrap();
        let AppBeside::Left {
            running,
            present,
            pieces,
        } = refused
        else {
            panic!("nothing is taken while it runs: {refused:?}");
        };
        assert!(running && present && kept);
        assert_eq!(pieces.len(), 1, "{pieces:?}");
        std::fs::remove_file(program("hided")).unwrap();
        assert!(matches!(
            ask(false),
            AppBeside::Left {
                running: false,
                present: false,
                ..
            }
        ));
        assert!(hooked(), "reading takes nothing");

        assert!(matches!(ask(true), AppBeside::Removed(_)));
        assert!(!hooked());
    }

    /// A copy of this test program at `program`, running until it is killed:
    /// it stands in for a helper, since macOS ends a copy of its own system
    /// programs the moment it starts.
    fn run_stand_in(program: &Path) -> std::process::Child {
        std::fs::copy(std::env::current_exe().unwrap(), program).unwrap();
        std::process::Command::new(program)
            .args([
                "--exact",
                "kit::tests::a_helper_stand_in",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(STAND_IN, "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    /// Set on the copy of this program that stands in for a running helper.
    const STAND_IN: &str = "HIDE_HOST_KIT_HELPER_STAND_IN";

    /// The running program [`run_stand_in`]
    /// starts from a copy of this program: it runs until it is ended or the
    /// test's end of its input closes. Run without `STAND_IN`, it passes at
    /// once.
    #[test]
    fn a_helper_stand_in() {
        if std::env::var_os(STAND_IN).is_some() {
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut Vec::new());
        }
    }

    /// Waits until `done` holds, with a deadline that is only a hang guard.
    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !done() {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for {what}"
            );
            std::thread::yield_now();
        }
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "the fixture spells paths with the system's separator, and Hide takes and answers `/`"
    )]
    fn blocked_retirement_does_not_repoint_current_or_remove_a_build() {
        let directory = tempfile::tempdir().unwrap();
        let older = placed(directory.path(), "aaaaaaaaaaaaaaaa");
        let placement = placed(directory.path(), "bbbbbbbbbbbbbbbb");
        hide_platform::fs::link::create_link(
            Path::new(&older.version),
            &placement.root.join("current"),
        )
        .unwrap();
        let ledger = placement.home.join(".hide/hcoord/ledger.json");
        std::fs::create_dir_all(ledger.parent().unwrap()).unwrap();
        let bytes = serde_json::json!({"schema":"hcoord.ledger.v1","requests":{"open":{"status":"open"}},"watches":{}}).to_string();
        std::fs::write(&ledger, &bytes).unwrap();
        let report = run(&placement, KitAction::Apply, "~/.local/bin", Arc::default()).unwrap();
        let report: hide_kit::KitReport = serde_json::from_value(report).unwrap();
        let refusal = report.refused.expect("the pass stops before anything");
        assert_eq!(refusal.cause, hide_kit::RefusalCause::Record);
        assert_eq!(refusal.path.as_deref(), ledger.to_str());
        assert!(current_runs(&placement.root, &older.version));
        assert!(placement.root.join(&older.version).is_dir());
        assert_eq!(std::fs::read_to_string(ledger).unwrap(), bytes);
        assert!(!placement.home.join(".hide/kit").exists());
        assert!(!placement.home.join(".local/bin").exists());
    }

    #[test]
    fn a_core_update_keeps_the_build_it_runs_and_the_other_one_of_the_update() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for build in ["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb", "cccccccccccccccc"] {
            programs(&root.join(build), &["hide", "hide-agent-hooks"]);
        }
        adopt_build(root, "cccccccccccccccc", "bbbbbbbbbbbbbbbb").unwrap();
        assert!(current_runs(root, "cccccccccccccccc"));
        let mut left: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["bbbbbbbbbbbbbbbb", "cccccccccccccccc", "current"]);
    }

    #[test]
    fn removal_takes_the_root_only_when_nothing_else_is_in_it() {
        let dir = tempfile::tempdir().unwrap();
        let placement = placed(dir.path(), "bbbbbbbbbbbbbbbb");
        point_current(&placement.root, &placement.version).unwrap();
        std::fs::write(placement.root.join("notes.txt"), b"mine").unwrap();

        let kept = remove_root(&placement.root);
        assert!(
            matches!(kept, hide_kit::RemoveOutcome::Kept { .. }),
            "{kept:?}"
        );
        assert!(!placement.root.join("bbbbbbbbbbbbbbbb").exists());
        assert!(placement.root.join("notes.txt").is_file());

        std::fs::remove_file(placement.root.join("notes.txt")).unwrap();
        assert_eq!(
            remove_root(&placement.root),
            hide_kit::RemoveOutcome::Removed
        );
        assert!(!placement.root.exists());
    }

    #[test]
    fn a_request_path_outside_home_notation_is_refused() {
        let home = Path::new("/home/me");
        assert_eq!(
            expand("~/.local/bin", home).unwrap(),
            home.join(".local/bin")
        );
        assert_eq!(expand("/opt/bin", home).unwrap(), PathBuf::from("/opt/bin"));
        for refused in ["bin", "~/../other", "/opt/../etc"] {
            assert_eq!(
                expand(refused, home).unwrap_err().code,
                ErrorCode::InvalidPath,
                "{refused}"
            );
        }
    }
}
