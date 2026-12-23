//! A device's kit target, as `hided node serve` builds it on the device.
//!
//! The core uploads each build's parts into `<root>/<version>/` beside the
//! helper, and the helper points `<root>/current` at its own version before
//! it applies the kit (`crate::current`), so the hooks and the `hide`
//! command name a path that survives the next build (B16).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::{CURRENT, KitTarget};

/// The kit target for a device whose helper root is `root`. `cli_dir`
/// comes from the device's consent.
pub fn device_target(root: &Path, home: &Path, cli_dir: &Path, stop: Arc<AtomicBool>) -> KitTarget {
    let login_shell = crate::agents::login_shell();
    let relocated = std::env::var_os("HCOORD_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    KitTarget {
        home: home.to_path_buf(),
        install: crate::layout::install_of_root(root),
        kit_dir: root.join(CURRENT),
        cli_dir: cli_dir.to_path_buf(),
        // The account's other install roots and the old layout's root too, so
        // a `hide` link one of them left is re-pointed rather than left as the
        // operator's (D-13).
        owned_roots: owned_roots(root, home),
        codex: crate::agents::find(home, login_shell.as_deref(), &stop, "codex"),
        login_shell,
        legacy_coordination_home: relocated,
        user_agents: crate::login_agents(home),
        retirement_projects: Vec::new(),
        legacy: crate::legacy::device(home, root),
        stop,
        profiles: None,
        keeps: crate::Keeps::All,
    }
}

/// The roots a `hide` link into which is Hide's for the kit of the install
/// root `root`: that root, the account's install roots
/// ([`crate::layout::placed_roots`]) and the old layout's helper root.
fn owned_roots(root: &Path, home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    for own in crate::layout::placed_roots(home) {
        if !roots.contains(&own) {
            roots.push(own);
        }
    }
    roots.push(crate::layout::legacy_helper_root(home));
    roots
}

/// The kit target of another machine's work on this account, whose builds
/// sit under the install root `root` (a guest's, PRD device-connect-iroh
/// D-77 (2), (4)): its hook entries and the agents' pieces under the
/// installation name of that root, and nothing else of the account
/// ([`KitTarget::hooks_only`]). The guest's own node applies it, and the
/// host's Hide takes it out by the same name when the guest goes.
pub fn guest_target(root: &Path, home: &Path, stop: Arc<AtomicBool>) -> KitTarget {
    let login_shell = crate::agents::login_shell();
    KitTarget {
        home: home.to_path_buf(),
        install: crate::layout::install_of_root(root),
        kit_dir: root.join(CURRENT),
        // Named for the part's row alone: nothing is written there.
        cli_dir: home.join(".local").join("bin"),
        owned_roots: vec![root.to_path_buf()],
        codex: crate::agents::find(home, login_shell.as_deref(), &stop, "codex"),
        login_shell,
        legacy_coordination_home: None,
        user_agents: crate::login_agents(home),
        retirement_projects: Vec::new(),
        legacy: Vec::new(),
        stop,
        profiles: None,
        keeps: crate::Keeps::Hooks,
    }
}

/// The kit target of a node whose panes name the account's own Hide, which
/// keeps the hook entries that act in them: the folder a split left (PRD
/// device-connect-iroh D-46). It keeps nothing ([`crate::Keeps::Nothing`]):
/// its report reads every part as that Hide's and no pass of it writes.
pub fn kept_elsewhere_target(home: &Path, stop: Arc<AtomicBool>) -> KitTarget {
    let login_shell = crate::agents::login_shell();
    KitTarget {
        home: home.to_path_buf(),
        // It names no installation of its own: it writes nothing.
        install: String::new(),
        kit_dir: PathBuf::new(),
        cli_dir: home.join(".local").join("bin"),
        owned_roots: Vec::new(),
        codex: crate::agents::find(home, login_shell.as_deref(), &stop, "codex"),
        login_shell,
        legacy_coordination_home: None,
        user_agents: crate::login_agents(home),
        retirement_projects: Vec::new(),
        legacy: Vec::new(),
        stop,
        profiles: None,
        keeps: crate::Keeps::Nothing,
    }
}

/// Takes off this account what the installation under the guest install
/// root `root` wrote into it ([`guest_target`], [`crate::remove`]): for the
/// host's Hide, when nothing of that guest runs here. A removal reads no
/// agent's program and asks no login shell.
pub fn remove_guest(root: &Path, home: &Path) -> crate::RemoveReport {
    crate::remove(&KitTarget {
        home: home.to_path_buf(),
        install: crate::layout::install_of_root(root),
        kit_dir: root.join(CURRENT),
        cli_dir: home.join(".local").join("bin"),
        owned_roots: vec![root.to_path_buf()],
        codex: None,
        login_shell: None,
        legacy_coordination_home: None,
        user_agents: crate::login_agents(home),
        retirement_projects: Vec::new(),
        legacy: Vec::new(),
        stop: Arc::default(),
        profiles: None,
        keeps: crate::Keeps::Hooks,
    })
}

/// The folders this account's hook files and its kit record say the desktop
/// app's programs run from: the package's own, or on Windows its runtime
/// copy. Empty when the app put nothing on the account.
pub fn app_folders(home: &Path) -> Vec<PathBuf> {
    use hide_agent_hooks::{AgentRuntime, install::installed_helper_path, route::APP_INSTALL};
    let mut programs: Vec<PathBuf> = [AgentRuntime::ClaudeCode, AgentRuntime::Codex]
        .into_iter()
        .filter_map(|runtime| installed_helper_path(runtime, home, Some(APP_INSTALL)))
        .map(PathBuf::from)
        .collect();
    if let Ok(record) = crate::record::load(home, APP_INSTALL) {
        programs.extend(record.cli_destination().map(Path::to_path_buf));
    }
    let mut folders: Vec<PathBuf> = programs
        .iter()
        .filter_map(|program| program.parent().map(Path::to_path_buf))
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

/// The desktop app's installation on the account of `target`, another
/// installation there, as a pass that only takes it off sees it: its hook
/// entries and agent pieces, never the account's skills, store or trust.
fn app_beside(target: &KitTarget) -> KitTarget {
    KitTarget {
        install: hide_agent_hooks::route::APP_INSTALL.to_owned(),
        kit_dir: app_folders(&target.home).pop().unwrap_or_default(),
        profiles: None,
        keeps: crate::Keeps::Hooks,
        ..target.clone()
    }
}

/// One thing the desktop app's installation left on an account.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AppPiece {
    /// The kit's name for it, as a removal's report names it.
    pub piece: String,
    /// The file or folder it is in; the recorded account for a profile's.
    pub location: Option<String>,
}

/// What [`remove_app`] would take off this account, read without changing
/// anything.
pub fn app_pieces(target: &KitTarget) -> Vec<AppPiece> {
    use crate::ComponentState::{Installed, Outdated};
    use hide_agent_hooks::{AgentRuntime, install::installed_helper_path};
    let app = app_beside(target);
    let mut pieces = Vec::new();
    if crate::cli::held_by(&app) {
        pieces.push(AppPiece {
            piece: crate::ComponentId::Cli.code().to_owned(),
            location: Some(crate::cli::link_path(&app).display().to_string()),
        });
    }
    for (part, runtime) in [
        (crate::ComponentId::ClaudeCodeHook, AgentRuntime::ClaudeCode),
        (crate::ComponentId::CodexHook, AgentRuntime::Codex),
    ] {
        if installed_helper_path(runtime, &app.home, Some(&app.install)).is_some() {
            pieces.push(AppPiece {
                piece: part.code().to_owned(),
                location: Some(runtime.config_path(&app.home).display().to_string()),
            });
        }
    }
    for agent in crate::status(&app).agents {
        let Some(adapter) = crate::agents::adapter(&agent.id)
            .filter(|adapter| !matches!(adapter.hook, crate::agents::HookSupport::Part(_)))
        else {
            continue;
        };
        if let Some(hook) = agent
            .hook
            .filter(|hook| matches!(hook.state, Installed | Outdated))
        {
            pieces.push(AppPiece {
                piece: crate::agent_kit::hook_code(adapter),
                location: hook.location,
            });
        }
    }
    if let Ok(record) = crate::record::load(&app.home, &app.install) {
        pieces.extend(record.targets().keys().map(|key| AppPiece {
            piece: format!("profile:{key}"),
            location: None,
        }));
    }
    pieces
}

/// Takes off this account what the desktop app's installation put there, for
/// the installation of `target` beside it (with-hide/hide#3848): its hook
/// entries and agent pieces, its `hide` command, whose name `target`'s own
/// takes, and its part of the record. A hook entry someone changed stays, as
/// do the app's files and the account's skills, store and folder trust. The
/// part it forgets is what tells the app's next pass that nothing was
/// removed by hand, so an app that is opened again puts its own back.
pub fn remove_app(target: &KitTarget) -> crate::RemoveReport {
    let app = app_beside(target);
    // The record says which command is the app's, so the command goes first.
    let command = match crate::lock_account(target) {
        Ok(_lock) if crate::cli::held_by(&app) => crate::cli::remove(&app),
        Ok(_lock) => crate::RemoveOutcome::Absent,
        Err(refusal) => crate::RemoveOutcome::Failed {
            reason: refusal.detail,
        },
    };
    let mut report = crate::remove(&app);
    for (id, outcome) in &mut report.components {
        if *id == crate::ComponentId::Cli && matches!(outcome, crate::RemoveOutcome::Kept { .. }) {
            *outcome = command.clone();
        }
    }
    let own = crate::apply(target, &crate::Scope::reinstall([crate::ComponentId::Cli]));
    // The account has no `hide` while this installation's could not take the
    // name the app's had, so the removal says it.
    if command == crate::RemoveOutcome::Removed
        && let Some(cli) = own.component(crate::ComponentId::Cli)
        && cli.state != crate::ComponentState::Installed
    {
        let why = cli.reason.as_deref().unwrap_or("no reason was given");
        for (id, outcome) in &mut report.components {
            if *id == crate::ComponentId::Cli {
                *outcome = crate::RemoveOutcome::Failed {
                    reason: format!(
                        "the app's hide command came off, but this installation's could not take its place: {why}"
                    ),
                };
            }
        }
    }
    report
}
