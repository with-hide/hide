//! The `hide` command on Windows: `hide.exe` in the command folder, a hard
//! link to the installation's own `hide.exe`, with `hide.shim` beside it
//! naming that program in Scoop's shim form (`path = "<program>"`), after a
//! line that marks it Hide's, which another program's shim lacks. Started
//! from the command folder, the program reads the shim file before anything
//! else and hands every call to the program it names, its arguments and exit
//! code unchanged (`hided`'s `command_shim`), so it decides nothing itself:
//! the build, the daemon and the package a call reaches are the named
//! program's.
//!
//! The command is a program, not a batch file: `cmd.exe`, which runs a
//! `.cmd`, ends an argument at its first line break and expands `%NAME%`
//! before the batch file sees it (with-hide/hide#4149). It is a hard link,
//! which is the same file under a second name and costs no space, as
//! rustup's proxies are; never a symbolic link or a junction: Windows gives a
//! standard account no symlink, and Windows' OpenSSH turns the redirection
//! guard on for `sshd.exe`, under which every process of an ssh session
//! refuses a junction no administrator made (with-hide/hide-private#501,
//! #596). Windows refuses a hard link to another volume or on a file system
//! without them, and only there the command is a copy. A command a call
//! still runs is renamed aside for the new one (`replace_program`) and goes
//! on a later pass.
//!
//! An earlier build's form goes with the next pass of the installation that
//! made it: the `hide.cmd` shim, which named its `hide.exe` relative to its
//! own folder, and the `.hide-kit` junction an earlier desktop app made
//! beside that shim.

use std::io;
use std::path::{Component, Path, PathBuf};

use hide_platform::fs::{Access, atomic, link};

use super::{held_by_another, hides_own, link_path, other_install, wanted};
use crate::{KitTarget, Observed, RemoveOutcome};

/// The file beside the command naming the program it runs.
const SHIM: &str = "hide.shim";

/// How the shim file names the program, before and after its path: a line
/// marking it Hide's, so another program's shim file in Scoop's form, and
/// the `hide.exe` beside it, are never taken for Hide's.
const SHIM_START: &str = "# Hide kit command. Managed by Hide.\r\npath = \"";
const SHIM_END: &str = "\"\r\n";

/// The batch file an earlier build wrote: exactly these bytes before and
/// after the folder it named, relative to its own.
const EARLIER_SHIM: &str = "hide.cmd";
const EARLIER_START: &[u8] =
    b"@echo off\r\nrem Hide kit command. Managed by Hide.\r\nsetlocal DisableDelayedExpansion\r\n\"%~dp0";
const EARLIER_END: &[u8] = b"\\hide.exe\" %*\r\nexit /b %errorlevel%\r\n";

/// The junction an earlier desktop app made beside its batch file, and the
/// folder that batch file named.
const JUNCTION: &str = ".hide-kit";

/// The start of the name the command is made under before it takes its own.
const STAGED: &str = ".hide.exe.staged-";

fn shim_path(target: &KitTarget) -> PathBuf {
    target.cli_dir.join(SHIM)
}

fn earlier_shim(target: &KitTarget) -> PathBuf {
    target.cli_dir.join(EARLIER_SHIM)
}

fn junction(target: &KitTarget) -> PathBuf {
    target.cli_dir.join(JUNCTION)
}

/// The shim file naming `program`, spelled with Windows' separators; `None`
/// when its path is not Unicode, which the file cannot carry.
fn shim(program: &Path) -> Option<String> {
    let program: PathBuf = program.components().collect();
    let program = program.to_str()?;
    Some(format!("{SHIM_START}{program}{SHIM_END}"))
}

/// The program a shim file names; `None` for any other text.
fn shim_program(text: &str) -> Option<PathBuf> {
    let program = text.strip_prefix(SHIM_START)?.strip_suffix(SHIM_END)?;
    let program = Path::new(program);
    (program.is_absolute() && !program.as_os_str().to_string_lossy().contains('"'))
        .then(|| program.to_path_buf())
}

/// [`super::stands_in_for`] on Windows: the program the shim file beside
/// `own` names.
pub(super) fn stands_in_for(own: &Path) -> Option<io::Result<PathBuf>> {
    let shim = own.with_extension("shim");
    let bytes = match std::fs::read(&shim) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => return Some(Err(error)),
    };
    Some(
        std::str::from_utf8(&bytes)
            .ok()
            .and_then(shim_program)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} names no program in Hide's form", shim.display()),
                )
            }),
    )
}

/// The folder an earlier build's batch file named; `None` for any other file.
fn earlier_folder(bytes: &[u8]) -> Option<String> {
    let folder = bytes
        .strip_prefix(EARLIER_START)?
        .strip_suffix(EARLIER_END)?;
    let folder = std::str::from_utf8(folder).ok()?;
    (!folder.is_empty()).then(|| folder.to_owned())
}

/// `path` with every `..` taken back out of the folder before it.
fn lexical(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            other => plain.push(other),
        }
    }
    plain
}

/// What the plain file at `path` holds: `None` when nothing is there, and
/// why not for any other entry.
fn plain_file(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            std::fs::read(path)
                .map(Some)
                .map_err(|error| format!("{} could not be read: {error}", path.display()))
        }
        Ok(_) => Err(format!(
            "{} is another program's entry; Hide left it",
            path.display()
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "{} could not be inspected: {error}",
            path.display()
        )),
    }
}

/// The `hide.exe` the command folder's `hide` reaches now: the one its shim
/// file names, or, for an earlier build's form, the one its batch file
/// names, through the junction for an earlier desktop app's.
fn reached(target: &KitTarget) -> Option<PathBuf> {
    // A shim file alone, left by a pass that ended before its command, leads
    // nowhere and holds the name for nobody.
    if let Some(program) = std::fs::read_to_string(shim_path(target))
        .ok()
        .and_then(|text| shim_program(&text))
        .filter(|_| link_path(target).is_file())
    {
        return Some(program);
    }
    let named = std::fs::read(earlier_shim(target))
        .ok()
        .and_then(|bytes| earlier_folder(&bytes));
    match named {
        Some(folder) if folder != JUNCTION => {
            Some(lexical(&target.cli_dir.join(folder)).join("hide.exe"))
        }
        _ => Some(std::fs::read_link(junction(target)).ok()?.join("hide.exe")),
    }
}

/// The command another live installation on this account reaches, which
/// that installation's own pass keeps. This installation's own command is
/// known by the file it is, not by how the way to it is spelled: an
/// installation is named by its root's spelling (`install_of_root`), which a
/// path read back from a shim or a junction need not repeat.
fn another_installs(target: &KitTarget) -> Option<PathBuf> {
    reached(target).filter(|destination| {
        !same_file(destination, &wanted(target)) && held_by_another(target, destination)
    })
}

/// Whether the junction beside the command is this installation's own: one
/// an earlier build of it made, leading to its command by the file, by the
/// installation its folder names, or by the command this installation's own
/// record last installed, whose folder may be gone (a runtime copy the app
/// pruned after an update). Another installation's junction, such as one the
/// desktop app's pass left before it wrote its batch file, is not.
fn own_junction(target: &KitTarget) -> bool {
    std::fs::read_link(junction(target)).is_ok_and(|destination| {
        let destination = destination.join("hide.exe");
        same_file(&destination, &wanted(target))
            || super::install_at(&destination).as_deref() == Some(target.install.as_str())
            || crate::record::load(&target.home, &target.install)
                .is_ok_and(|record| record.owns_cli(&destination))
    })
}

/// Whether two paths lead to one file.
fn same_file(left: &Path, right: &Path) -> bool {
    use hide_platform::fs::identity::file_id;
    matches!((file_id(left), file_id(right)), (Ok(left), Ok(right)) if left == right)
}

/// How close a copy's time of last change is to its program's: a copy keeps
/// the time, and FAT keeps it only to two seconds.
const COPY_TIME_GRAIN: std::time::Duration = std::time::Duration::from_secs(2);

/// Whether `command` is `program` as this kit places it: the same file, or,
/// wherever Windows made no hard link, a copy of it, with the same size and
/// its time of last change within [`COPY_TIME_GRAIN`]. Two builds' programs
/// are never alike in both.
fn places(command: &Path, program: &Path) -> bool {
    if same_file(command, program) {
        return true;
    }
    let (Ok(command), Ok(program)) = (std::fs::metadata(command), std::fs::metadata(program))
    else {
        return false;
    };
    let (Ok(copied), Ok(built)) = (command.modified(), program.modified()) else {
        return false;
    };
    let apart = copied
        .duration_since(built)
        .unwrap_or_else(|earlier| earlier.duration());
    command.len() == program.len() && apart <= COPY_TIME_GRAIN
}

/// Whether `error`, from making a hard link, says Windows makes none there:
/// `ERROR_NOT_SAME_DEVICE` for another volume, and `ERROR_INVALID_FUNCTION`
/// or `ERROR_NOT_SUPPORTED` for a file system without hard links.
fn no_link_there(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(1 | 17 | 50))
}

/// Makes `staged` the program at `program`: a hard link through `link`, or a
/// copy where [`no_link_there`]. Any other refusal is the answer.
fn stage(
    program: &Path,
    staged: &Path,
    link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match link(program, staged) {
        Err(error) if no_link_there(&error) => std::fs::copy(program, staged).map(|_| ()),
        linked => linked,
    }
}

/// Every name is Hide's or absent. `hide.exe` is Hide's only beside a shim
/// file in Hide's form, and `hide.cmd` only in an earlier build's exact
/// form; another executable that would shadow the command, or a junction
/// that leads to no Hide, is another program's.
fn owned_or_missing(target: &KitTarget) -> Result<(), String> {
    for name in ["hide", "hide.com", "hide.bat", "hide.ps1"] {
        let path = target.cli_dir.join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(format!(
                    "{} is another command; Hide left it",
                    path.display()
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "{} could not be inspected: {error}",
                    path.display()
                ));
            }
        }
    }
    let shim = shim_path(target);
    let shim_is_hides = match plain_file(&shim)? {
        Some(bytes) => {
            if std::str::from_utf8(&bytes)
                .ok()
                .and_then(shim_program)
                .is_none()
            {
                return Err(format!(
                    "{} is another program's file; Hide left it",
                    shim.display()
                ));
            }
            true
        }
        None => false,
    };
    let command = link_path(target);
    if plain_file_there(&command)? && !shim_is_hides {
        return Err(format!(
            "{} is another command; Hide left it",
            command.display()
        ));
    }
    let earlier = earlier_shim(target);
    if let Some(bytes) = plain_file(&earlier)?
        && earlier_folder(&bytes).is_none()
    {
        return Err(format!(
            "{} is another program's file; Hide left it",
            earlier.display()
        ));
    }
    let pointer = junction(target);
    match std::fs::symlink_metadata(&pointer) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            let destination = std::fs::read_link(&pointer)
                .map_err(|error| format!("{} could not be read: {error}", pointer.display()))?
                .join("hide.exe");
            // A junction reads back in its verbatim `\\?\` spelling, which no
            // root's prefix matches; one that leads to this build's own
            // command is this installation's whatever its spelling.
            if !same_file(&destination, &wanted(target)) && !hides_own(target, &destination) {
                return Err(format!(
                    "{} is another program's link; Hide left it",
                    pointer.display()
                ));
            }
        }
        Ok(_) => {
            return Err(format!(
                "{} is another program's folder; Hide left it",
                pointer.display()
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "{} could not be inspected: {error}",
                pointer.display()
            ));
        }
    }
    Ok(())
}

/// Whether a plain file is at `path`, without reading it; why not for any
/// other entry.
fn plain_file_there(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(format!(
            "{} is another program's entry; Hide left it",
            path.display()
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!(
            "{} could not be inspected: {error}",
            path.display()
        )),
    }
}

/// The shim file this installation's command needs, or why it cannot have
/// one.
fn wanted_shim(target: &KitTarget) -> Result<String, crate::Reason> {
    shim(&wanted(target)).ok_or_else(|| {
        crate::Reason::with(
            crate::PartCause::Unsupported,
            wanted(target).display().to_string(),
            format!(
                "a command in {} cannot name {}: its path is not Unicode",
                target.cli_dir.display(),
                wanted(target).display()
            ),
        )
    })
}

/// Removes what a pass that ended before its rename left.
fn remove_staged(target: &KitTarget) {
    let Ok(entries) = std::fs::read_dir(&target.cli_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(STAGED) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn observe(target: &KitTarget) -> Observed {
    if !wanted(target).is_file() {
        return Observed::Blocked(crate::Reason::with(
            crate::PartCause::NoHelper,
            wanted(target).display().to_string(),
            format!(
                "this build has no hide command at {}",
                wanted(target).display()
            ),
        ));
    }
    if let Some(destination) = another_installs(target) {
        return Observed::Absent(other_install(&destination));
    }
    if let Err(reason) = owned_or_missing(target) {
        return Observed::Blocked(crate::Reason::new(crate::PartCause::OtherProgram, reason));
    }
    let shim = match wanted_shim(target) {
        Ok(shim) => shim,
        Err(reason) => return Observed::Blocked(reason),
    };
    let command = link_path(target);
    let earlier = earlier_shim(target);
    if !command.is_file() && !earlier.is_file() {
        return Observed::Missing;
    }
    let current = std::fs::read(shim_path(target)).is_ok_and(|bytes| bytes == shim.as_bytes())
        && places(&command, &wanted(target))
        && !earlier.is_file()
        && !own_junction(target);
    if current {
        Observed::Current
    } else {
        Observed::Stale(crate::Reason::new(
            crate::PartCause::OtherBuild,
            "Hide's command runs an older package, or is in the form an older build wrote",
        ))
    }
}

pub(crate) fn install(target: &KitTarget) -> Result<(), String> {
    if let Some(destination) = another_installs(target) {
        return Err(format!(
            "another Hide on this account holds the hide command, {}",
            destination.display()
        ));
    }
    owned_or_missing(target)?;
    let shim = wanted_shim(target).map_err(|reason| reason.text)?;
    std::fs::create_dir_all(&target.cli_dir)
        .map_err(|error| format!("{} could not be created: {error}", target.cli_dir.display()))?;
    // The shim file goes first: a command found without it would run as an
    // installation of its own, from the command folder.
    atomic::write_file(&shim_path(target), shim.as_bytes(), Access::Private)
        .map_err(|error| format!("Hide's command shim could not be written: {error}"))?;
    let command = link_path(target);
    remove_staged(target);
    if !places(&command, &wanted(target)) {
        let staged = target
            .cli_dir
            .join(format!("{STAGED}{}", std::process::id()));
        stage(&wanted(target), &staged, |program, staged| {
            std::fs::hard_link(program, staged)
        })
        .and_then(|()| atomic::replace_program(&staged, &command))
        .map_err(|error| {
            let _ = std::fs::remove_file(&staged);
            format!(
                "Hide's command could not be put at {}: {error}",
                command.display()
            )
        })?;
    }
    // A command a call still ran when an earlier pass replaced it.
    let _ = atomic::remove_set_aside(&command);
    // An earlier build's form: its batch file, which would otherwise stand
    // beside the command, and the junction it reached through.
    match std::fs::remove_file(earlier_shim(target)) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "the command an earlier build left, {}, could not be removed: {error}",
                earlier_shim(target).display()
            ));
        }
    }
    if own_junction(target) {
        link::remove_link(&junction(target)).map_err(|error| {
            format!(
                "the junction an earlier build left, {}, could not be removed: {error}",
                junction(target).display()
            )
        })?;
    }
    Ok(())
}

pub(crate) fn remove(target: &KitTarget) -> RemoveOutcome {
    if another_installs(target).is_some() {
        return RemoveOutcome::Kept {
            reason: format!(
                "{} is another Hide's on this account",
                link_path(target).display()
            ),
        };
    }
    if let Err(reason) = owned_or_missing(target) {
        return RemoveOutcome::Kept { reason };
    }
    let mut removed = false;
    // The command first, so it is never left without its shim file; a
    // command a call still runs is set aside and goes on a later pass.
    let command = link_path(target);
    match atomic::remove_program(&command) {
        Ok(()) => removed = true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return RemoveOutcome::Failed {
                reason: format!("{} could not be removed: {error}", command.display()),
            };
        }
    }
    let _ = atomic::remove_set_aside(&command);
    remove_staged(target);
    for path in [shim_path(target), earlier_shim(target), junction(target)] {
        let result = if path == junction(target) {
            link::remove_link(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match result {
            Ok(()) => removed = true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return RemoveOutcome::Failed {
                    reason: format!("{} could not be removed: {error}", path.display()),
                };
            }
        }
    }
    if removed {
        RemoveOutcome::Removed
    } else {
        RemoveOutcome::Absent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn target(home: &Path, resources: &Path) -> KitTarget {
        std::fs::create_dir_all(resources).unwrap();
        std::fs::write(resources.join("app.asar"), "").unwrap();
        std::fs::write(resources.parent().unwrap().join("hide.exe"), "").unwrap();
        build_program(&resources.join("hide.exe"));
        crate::local_target(resources, home, Default::default())
    }

    /// A build's `hide.exe` at `path`: a copy of cmd.exe with a time of last
    /// change no other build here has, as two real builds' programs never
    /// share one.
    fn build_program(path: &Path) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static BUILDS: AtomicU64 = AtomicU64::new(0);
        std::fs::copy(
            PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe"),
            path,
        )
        .unwrap();
        let built = std::time::SystemTime::now()
            - std::time::Duration::from_secs(3600 + 60 * BUILDS.fetch_add(1, Ordering::Relaxed));
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(built)
            .unwrap();
    }

    /// The batch file an earlier build wrote, naming `folder`.
    fn earlier(folder: &str) -> Vec<u8> {
        [EARLIER_START, folder.as_bytes(), EARLIER_END].concat()
    }

    /// The program the installed command's shim file names.
    fn named(target: &KitTarget) -> PathBuf {
        stands_in_for(&link_path(target)).unwrap().unwrap()
    }

    /// The desktop app's command is a hard link to its runtime copy's
    /// `hide.exe` with a shim file naming that program, under a home whose
    /// name a code page cannot spell; it follows the next build's copy,
    /// replaces the batch file and the junction an earlier app left
    /// (with-hide/hide-private#596, with-hide/hide#4149), and goes with
    /// `remove`, which leaves the program it named.
    #[test]
    fn the_apps_command_installs_updates_and_removes_without_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("한글 홈");
        let runtime = home.join(".hide").join("runtime");
        let first = target(&home, &runtime.join("1.2.2"));
        assert!(matches!(observe(&first), Observed::Missing));
        install(&first).unwrap();
        assert!(same_file(&named(&first), &wanted(&first)));
        assert!(same_file(&link_path(&first), &wanted(&first)));
        assert!(!earlier_shim(&first).exists());
        assert!(std::fs::symlink_metadata(junction(&first)).is_err());
        assert_eq!(
            crate::apply(&first, &crate::Scope::automatic()).components[0].state,
            crate::ComponentState::Installed
        );

        let second = target(&home, &runtime.join("1.2.3"));
        std::fs::remove_dir_all(&first.kit_dir).unwrap();
        assert!(matches!(observe(&second), Observed::Stale(_)));
        install(&second).unwrap();
        install(&second).unwrap();
        assert!(matches!(observe(&second), Observed::Current));
        assert!(same_file(&named(&second), &wanted(&second)));
        assert!(same_file(&link_path(&second), &wanted(&second)));

        // What an earlier app left: its batch file and junction, into its copy.
        std::fs::remove_file(link_path(&second)).unwrap();
        std::fs::remove_file(shim_path(&second)).unwrap();
        std::fs::write(earlier_shim(&second), earlier(JUNCTION)).unwrap();
        link::create_link(&second.kit_dir, &junction(&second)).unwrap();
        assert!(matches!(observe(&second), Observed::Stale(_)));
        install(&second).unwrap();
        assert!(matches!(observe(&second), Observed::Current));
        assert!(!earlier_shim(&second).exists());
        assert!(std::fs::symlink_metadata(junction(&second)).is_err());

        assert!(matches!(remove(&second), RemoveOutcome::Removed));
        assert!(!link_path(&second).exists() && !shim_path(&second).exists());
        assert!(second.kit_dir.join("hide.exe").is_file());
        assert!(matches!(remove(&second), RemoveOutcome::Absent));
    }

    /// A call still running the command keeps running while the next
    /// build's program takes its name, and while `remove` frees the name.
    #[test]
    fn a_running_command_runs_on_while_it_is_replaced_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join(".hide").join("runtime");
        let first = target(dir.path(), &runtime.join("1.2.2"));
        install(&first).unwrap();
        // The command waits on a `ping` it started, so its image stays mapped.
        let mut running = hide_platform::process::OwnedChild::spawn(
            std::process::Command::new(link_path(&first))
                .args(["/d", "/c", "ping -n 120 127.0.0.1 >nul"])
                .stdin(std::process::Stdio::null()),
        )
        .unwrap();
        let second = target(dir.path(), &runtime.join("1.2.3"));
        assert!(matches!(observe(&second), Observed::Stale(_)));
        install(&second).unwrap();
        assert!(matches!(observe(&second), Observed::Current));
        assert!(matches!(remove(&second), RemoveOutcome::Removed));
        assert!(!link_path(&second).exists());
        assert!(running.try_wait().unwrap().is_none(), "the call runs on");
        running.kill_tree().unwrap();
    }

    /// Where Windows makes no hard link (another volume, a file system
    /// without them) the command is a copy; any other refusal is the pass's
    /// failure, with nothing put in place.
    #[test]
    fn the_command_is_a_copy_only_where_windows_makes_no_hard_link() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("hide.exe");
        std::fs::write(&program, b"the program").unwrap();
        for refusal in [1, 17, 50] {
            let staged = dir.path().join(format!("staged-{refusal}"));
            stage(&program, &staged, |_, _| {
                Err(io::Error::from_raw_os_error(refusal))
            })
            .unwrap();
            assert_eq!(std::fs::read(&staged).unwrap(), b"the program");
            assert!(!same_file(&staged, &program), "{refusal}");
        }
        let staged = dir.path().join("staged-linked");
        stage(&program, &staged, |from, to| std::fs::hard_link(from, to)).unwrap();
        assert!(same_file(&staged, &program));
        let refused = dir.path().join("staged-refused");
        let error = stage(&program, &refused, |_, _| {
            Err(io::Error::from_raw_os_error(5))
        })
        .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(5));
        assert!(!refused.exists());
    }

    /// A copy is the command as long as it keeps its program's size and its
    /// time of last change, which FAT keeps to two seconds, wherever it is;
    /// the next build's program, or a file that differs, is not.
    #[test]
    fn a_copy_is_the_command_while_it_keeps_its_programs_size_and_time() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("program.exe");
        build_program(&program);
        let command = dir.path().join("hide.exe");
        std::fs::copy(&program, &command).unwrap();
        assert!(places(&command, &program));
        let rounded = std::fs::metadata(&program).unwrap().modified().unwrap()
            + std::time::Duration::from_millis(1500);
        let set = |path: &Path, time| {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(time)
                .unwrap()
        };
        set(&command, rounded);
        assert!(places(&command, &program), "FAT's rounding");
        let next = dir.path().join("next.exe");
        build_program(&next);
        assert!(!places(&command, &next));
        std::fs::write(&command, b"other").unwrap();
        set(&command, rounded);
        assert!(!places(&command, &program));
    }

    /// The app's command where its runtime copy is on another volume than the
    /// command folder: a copy, read current by its size and time of last
    /// change, and not copied again by the next pass.
    #[test]
    #[ignore = "needs a second volume, named by HIDE_TEST_OTHER_VOLUME"]
    fn the_command_is_a_copy_kept_across_passes_on_another_volume() {
        let other = PathBuf::from(std::env::var_os("HIDE_TEST_OTHER_VOLUME").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let away = tempfile::tempdir_in(&other).unwrap();
        let target = target(dir.path(), &away.path().join("package").join("resources"));
        install(&target).unwrap();
        assert!(!same_file(&link_path(&target), &wanted(&target)));
        assert!(matches!(observe(&target), Observed::Current));
        let placed = hide_platform::fs::identity::file_id(&link_path(&target)).unwrap();
        install(&target).unwrap();
        assert_eq!(
            hide_platform::fs::identity::file_id(&link_path(&target)).unwrap(),
            placed
        );
        assert!(matches!(remove(&target), RemoveOutcome::Removed));
    }

    #[test]
    fn foreign_commands_and_junctions_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let target = target(dir.path(), &dir.path().join("package/resources"));
        std::fs::create_dir_all(&target.cli_dir).unwrap();
        // `hide.exe` alone is another program's, as is a shim file or a
        // batch file not in Hide's form.
        for name in ["hide.exe", "hide.shim", "hide.cmd", "hide.bat", "hide.ps1"] {
            let foreign = target.cli_dir.join(name);
            std::fs::write(&foreign, b"foreign").unwrap();
            assert!(matches!(observe(&target), Observed::Blocked(_)), "{name}");
            assert!(install(&target).is_err(), "{name}");
            assert!(
                matches!(remove(&target), RemoveOutcome::Kept { .. }),
                "{name}"
            );
            assert_eq!(std::fs::read(&foreign).unwrap(), b"foreign");
            std::fs::remove_file(foreign).unwrap();
        }
        // Another program's `hide.exe` with a shim file in Scoop's own form.
        std::fs::write(target.cli_dir.join("hide.exe"), b"foreign").unwrap();
        let scoop = format!("path = \"{}\"\r\n", dir.path().join("x.exe").display());
        std::fs::write(shim_path(&target), &scoop).unwrap();
        assert!(matches!(observe(&target), Observed::Blocked(_)));
        assert!(install(&target).is_err());
        assert!(matches!(remove(&target), RemoveOutcome::Kept { .. }));
        assert_eq!(std::fs::read_to_string(shim_path(&target)).unwrap(), scoop);
        std::fs::remove_file(target.cli_dir.join("hide.exe")).unwrap();
        std::fs::remove_file(shim_path(&target)).unwrap();

        std::fs::write(earlier_shim(&target), earlier(JUNCTION)).unwrap();
        link::create_link(dir.path(), &junction(&target)).unwrap();
        assert!(matches!(observe(&target), Observed::Blocked(_)));
        assert!(matches!(remove(&target), RemoveOutcome::Kept { .. }));
        assert!(link::is_link_to(&junction(&target), dir.path()));
    }

    /// with-hide/hide-private#596: an update pruned the runtime copy an
    /// earlier app's junction led to. The record of the command that app
    /// last installed still proves the junction its own, so the next pass
    /// removes it, and the pass after reads the command current.
    #[test]
    fn an_earlier_apps_junction_into_a_pruned_copy_goes_with_the_next_pass() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let runtime = home.join(".hide").join("runtime");
        let old = target(&home, &runtime.join("1.2.1"));
        // What 1.2.1 left: the junction form, and its record of the command.
        std::fs::create_dir_all(&old.cli_dir).unwrap();
        std::fs::write(earlier_shim(&old), earlier(JUNCTION)).unwrap();
        link::create_link(&old.kit_dir, &junction(&old)).unwrap();
        let mut record = crate::record::load(&home, &old.install).unwrap();
        assert!(record.remember_cli(wanted(&old)));
        crate::record::save(&home, &record).unwrap();
        let new = target(&home, &runtime.join("1.2.2"));
        std::fs::remove_dir_all(&old.kit_dir).unwrap();

        for _ in 0..2 {
            assert_eq!(
                crate::apply(&new, &crate::Scope::automatic()).components[0].state,
                crate::ComponentState::Installed
            );
            assert!(std::fs::symlink_metadata(junction(&new)).is_err());
            assert!(!earlier_shim(&new).exists());
            assert!(matches!(observe(&new), Observed::Current));
        }
        assert!(same_file(&named(&new), &wanted(&new)));
    }

    /// A device's helper root as `hided node serve` makes it under `home`:
    /// the build `version` holding a `hide.exe` that is a copy of cmd.exe,
    /// `current` pointed at it, and the device kit's target for it.
    fn device(home: &Path, version: &str) -> KitTarget {
        let root = crate::layout::helper_root(home);
        let build = root.join(version);
        std::fs::create_dir_all(&build).unwrap();
        build_program(&build.join("hide.exe"));
        std::fs::write(build.join("hide-agent-hooks.exe"), b"").unwrap();
        crate::current::point(&root, version).unwrap();
        crate::device_target(
            &root,
            home,
            &home.join(".local").join("bin"),
            Default::default(),
        )
    }

    /// A device's command names its `current` folder's `hide.exe` and makes
    /// no link, and the batch file and junction an earlier build of the
    /// device made go when it is installed.
    #[test]
    fn a_device_command_reaches_its_current_folder_without_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("한글 홈");
        let target = device(&home, "0123456789abcdef");
        assert!(matches!(observe(&target), Observed::Missing));
        install(&target).unwrap();
        assert!(matches!(observe(&target), Observed::Current));
        assert!(std::fs::symlink_metadata(junction(&target)).is_err());
        assert_eq!(
            named(&target),
            crate::layout::helper_root(&home)
                .join(crate::CURRENT)
                .join("hide.exe")
                .components()
                .collect::<PathBuf>()
        );

        // What an earlier build of the device left: the junction form.
        std::fs::remove_file(link_path(&target)).unwrap();
        std::fs::remove_file(shim_path(&target)).unwrap();
        std::fs::write(earlier_shim(&target), earlier(JUNCTION)).unwrap();
        link::create_link(&target.kit_dir, &junction(&target)).unwrap();
        assert!(matches!(observe(&target), Observed::Stale(_)));
        install(&target).unwrap();
        assert!(matches!(observe(&target), Observed::Current));
        assert!(std::fs::symlink_metadata(junction(&target)).is_err());
        assert!(matches!(remove(&target), RemoveOutcome::Removed));
        assert!(target.kit_dir.join("hide.exe").is_file());
    }

    /// The desktop app and a device helper on one account: whichever holds
    /// the command keeps it while its `hide.exe` is there, and the other
    /// leaves it alone, in either form.
    #[test]
    fn the_app_and_a_device_each_leave_the_command_the_other_holds() {
        let dir = tempfile::tempdir().unwrap();
        let app = target(dir.path(), &dir.path().join("package/resources"));
        let device = device(dir.path(), "0123456789abcdef");
        install(&app).unwrap();
        assert!(matches!(observe(&device), Observed::Absent(_)));
        assert!(install(&device).is_err());
        assert!(matches!(remove(&device), RemoveOutcome::Kept { .. }));
        assert!(same_file(&named(&app), &wanted(&app)));

        assert!(matches!(remove(&app), RemoveOutcome::Removed));
        install(&device).unwrap();
        assert!(matches!(observe(&app), Observed::Absent(_)));
        assert!(install(&app).is_err());
        assert!(std::fs::symlink_metadata(junction(&app)).is_err());

        // The batch file an earlier build of the device left holding the
        // name: the app leaves it too.
        assert!(matches!(remove(&device), RemoveOutcome::Removed));
        std::fs::write(
            earlier_shim(&device),
            earlier(r"..\..\.hide\host-helper\current"),
        )
        .unwrap();
        assert!(matches!(observe(&app), Observed::Absent(_)));

        // An earlier app's junction, left by a pass that ended before its
        // batch file, beside the device's command: the device's pass leaves it.
        std::fs::remove_file(earlier_shim(&device)).unwrap();
        install(&device).unwrap();
        link::create_link(&app.kit_dir, &junction(&app)).unwrap();
        assert!(matches!(observe(&device), Observed::Current));
        install(&device).unwrap();
        assert!(link::is_link_to(&junction(&app), &app.kit_dir));
    }

    /// A shim file a pass left without its command (it ended before its
    /// rename) holds the name for nobody: another installation's pass takes
    /// the command folder.
    #[test]
    fn a_shim_file_left_alone_holds_the_name_for_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let app = target(dir.path(), &dir.path().join("package/resources"));
        let device = device(dir.path(), "0123456789abcdef");
        std::fs::create_dir_all(&app.cli_dir).unwrap();
        std::fs::write(shim_path(&app), shim(&wanted(&app)).unwrap()).unwrap();
        assert!(matches!(observe(&device), Observed::Missing));
        install(&device).unwrap();
        assert!(same_file(&named(&device), &wanted(&device)));
    }

    /// The command stands in only for the program a shim file in Hide's form
    /// names: none without one, and an error for any other text.
    #[test]
    fn the_command_stands_in_for_the_program_its_shim_file_names() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("hide.exe");
        assert!(stands_in_for(&own).is_none());
        let program = dir.path().join("설치 100%").join("hide.exe");
        std::fs::write(dir.path().join(SHIM), shim(&program).unwrap()).unwrap();
        assert_eq!(stands_in_for(&own).unwrap().unwrap(), program);
        for text in [
            "path = \"hide.exe\"\r\n",
            "path = \"C:\\hide.exe\"\r\n",
            "C:\\hide.exe",
            "",
        ] {
            std::fs::write(dir.path().join(SHIM), text).unwrap();
            assert!(stands_in_for(&own).unwrap().is_err(), "{text:?}");
        }
    }
}
