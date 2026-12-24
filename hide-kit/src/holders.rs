//! Pane holder version folders (PRD engine-bundle-2-pane-holder D-16).
//!
//! A holder outlives the node that started it and the app it came from, so it
//! never runs from the app: each build's holder (and on Windows the pinned
//! ConPTY runtime beside it, `conpty/`) is copied once into its own folder
//! under `~/.hide/holders`, named for its protocol version and a hash of its
//! content, so two builds never share one and a folder's name says what is
//! in it. New panes start from the newest folder; a pane started from an
//! older one keeps running from it.
//!
//! Three things happen to a folder and never at the same time, by one lock
//! file in the root: [`prepare`] makes or finds a folder and holds the lock
//! shared ([`Reservation`]) until the caller's holder runs from it, so a
//! folder that is about to be used counts as used; [`prune`] holds it
//! exclusively while it removes folders. A folder is removed only once it is
//! claimed by a rename and then found unused: on Windows no file in it may
//! be held by a process (a holder, an OpenConsole the ConPTY runtime started,
//! or a holder too old for this build to speak to), and on macOS and Linux
//! no process may run its holder. A claimed folder found in use is given its
//! name back.
//!
//! The runtime copies (`crate::runtime`) live under `~/.hide/runtime`, a
//! different root with its own lock, so neither cleanup touches the other's.
//!
//! A source that names an app ([`Source::identity`], macOS, the core a login
//! item started) gets a folder of its own, with the app's identity file
//! beside the holder when the system says the holder is the app's
//! (`hide_platform::privacy::give`). Its name takes the identity into the
//! hash, so the folder a core the app started copies is the one it always
//! was, byte for byte.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use hide_platform::fs::identity::{self, FileId};
use hide_platform::fs::lock::{Lock, Mode, Waited, lock_file};
use hide_platform::privacy::{self, Given, Identity};
use sha2::{Digest, Sha256};

use crate::layout;

/// The file a finished folder holds, naming the folder. A folder without it
/// was interrupted while it was made, and is never run.
pub const MARKER: &str = ".hide-holder";

/// The holder program's name in a folder.
pub fn program_name() -> String {
    format!("hide-holder{}", std::env::consts::EXE_SUFFIX)
}

/// The ConPTY runtime's folder beside the holder in a version folder
/// (Windows), where the holder loads it from.
pub const CONPTY: &str = "conpty";

/// The folder beside a node's own program that holds the holder's pinned
/// ConPTY runtime (Windows): where the app package puts it and where
/// `scripts/fetch-conpty.py --out` is pointed for a lane's binaries. It is
/// not named [`CONPTY`] because the app once shipped the bundled Herdr's own
/// `conpty` folder beside `herdr.exe`, whose file list differs, and a
/// runtime folder holds exactly its own files. A version folder names its
/// copy [`CONPTY`].
pub const CONPTY_SOURCE: &str = "holder-conpty";

/// The lock file in the root.
const LOCK: &str = ".lock";

/// Serializes cold version-folder creation (binary copy + macOS signing
/// identity check) without blocking already-prepared starts or conflicting
/// with [`LOCK`]'s shared/exclusive `prepare`/`prune` contract. Always
/// acquired only while holding [`LOCK`] shared; [`prune`] never takes it.
const MAKE_LOCK: &str = ".make.lock";

/// How long a prepare waits for a prune, and a prune for the prepares.
const LOCK_WAIT: Duration = Duration::from_secs(30);

/// How many hex digits of the content hash name a folder.
const HASH_PREFIX: usize = 16;

/// How many folders may remain after a prune before it is reported.
pub const FOLDERS_CAP: usize = 8;

/// What a version folder is made from: the holder program and, on Windows,
/// the pinned ConPTY runtime folder that goes beside it.
#[derive(Clone, Debug)]
pub struct Source {
    pub program: PathBuf,
    pub conpty: Option<PathBuf>,
    /// The app the holders of this folder answer macOS's consent as, named
    /// only by a core no app is above (the one a login item started): its
    /// panes would otherwise be asked about under the path of each build.
    /// `None` everywhere else, and the folder is then what it always was.
    pub identity: Option<Identity<'static>>,
}

/// The files a folder holds, each by the name it has in the folder and where
/// it comes from, in name order.
fn files(source: &Source) -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = vec![(program_name(), source.program.clone())];
    if let Some(conpty) = &source.conpty {
        let mut found = Vec::new();
        collect(conpty, CONPTY, &mut found)?;
        files.extend(found);
    }
    files.sort();
    Ok(files)
}

fn collect(dir: &Path, name: &str, found: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let child = format!("{name}/{}", entry.file_name().to_string_lossy());
        if kind.is_dir() {
            collect(&entry.path(), &child, found)?;
        } else if kind.is_file() {
            found.push((child, entry.path()));
        } else {
            return Err(io::Error::other(format!(
                "{} is not a file or a folder",
                entry.path().display()
            )));
        }
    }
    Ok(())
}

/// The folder name for `source` at protocol `version`: `v<version>-<hash>`,
/// the hash taken over every file's name and bytes.
pub fn version_name(version: u16, source: &Source) -> io::Result<String> {
    name_of(version, &files(source)?, source.identity.as_ref())
}

fn name_of(
    version: u16,
    files: &[(String, PathBuf)],
    identity: Option<&Identity<'_>>,
) -> io::Result<String> {
    let mut digest = Sha256::new();
    let part = |digest: &mut Sha256, bytes: &[u8]| {
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
    };
    for (name, path) in files {
        part(&mut digest, name.as_bytes());
        part(&mut digest, &fs::read(path)?);
    }
    // After every file, so a source that names no app hashes as it always
    // did. The name `privacy::IDENTITY_FILE` cannot be a holder file's.
    if let Some(identity) = identity {
        part(&mut digest, privacy::IDENTITY_FILE.as_bytes());
        part(&mut digest, identity.identifier.as_bytes());
        part(&mut digest, identity.name.as_bytes());
        part(&mut digest, identity.requirement.as_bytes());
        for (key, sentence) in identity.usage {
            part(&mut digest, key.as_bytes());
            part(&mut digest, sentence.as_bytes());
        }
    }
    let hash: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(format!("v{version}-{}", &hash[..HASH_PREFIX]))
}

/// What one of a source's files was when its name was taken: its name in
/// the folder, where it comes from, its identity, its length and when it
/// was last written. A file replaced (a new identity) or written again (a
/// new length or time) differs in one of them.
type Stamp = (String, PathBuf, FileId, u64, Option<SystemTime>);

fn stamps(files: &[(String, PathBuf)]) -> io::Result<Vec<Stamp>> {
    files
        .iter()
        .map(|(name, path)| {
            let metadata = fs::metadata(path)?;
            Ok((
                name.clone(),
                path.clone(),
                identity::file_id(path)?,
                metadata.len(),
                metadata.modified().ok(),
            ))
        })
        .collect()
}

/// [`version_name`] as one process asks it again and again: the name last
/// taken, kept with what its files were then, is answered while none of
/// them changed, and taken again from the bytes once one did. Each start of
/// a pane names its folder, and reading and hashing the holder (4 MB, and
/// on Windows the ConPTY runtime beside it) there put that read in front of
/// every new pane. What a folder's name promises is unchanged: a folder is
/// made only under the name its files' bytes give, and a source replaced
/// on disk (an update) is hashed again before its next start.
#[derive(Default)]
pub struct VersionNames {
    last: Mutex<Option<Named>>,
}

/// The name last taken and what it was taken from.
struct Named {
    version: u16,
    stamps: Vec<Stamp>,
    identity: Option<Identity<'static>>,
    name: String,
}

impl VersionNames {
    pub fn name(&self, version: u16, source: &Source) -> io::Result<String> {
        let files = files(source)?;
        let before = stamps(&files)?;
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(named) = last.as_ref()
            && named.version == version
            && named.stamps == before
            && named.identity == source.identity
        {
            return Ok(named.name.clone());
        }
        let name = name_of(version, &files, source.identity.as_ref())?;
        // A file written while it was read gives a name for no one state of
        // it: answered, since a start asked, but not kept.
        if stamps(&files)? == before {
            *last = Some(Named {
                version,
                stamps: before,
                identity: source.identity,
                name: name.clone(),
            });
        }
        Ok(name)
    }
}

/// A folder made or found by [`prepare`], held as used until dropped: drop
/// it once the holder started from it runs.
#[derive(Debug)]
pub struct Reservation {
    pub dir: PathBuf,
    pub program: PathBuf,
    /// Whether the folder's holder has the name of the app its source
    /// named: only such a holder is told to answer for itself.
    pub as_app: bool,
    /// What the system said of the holder when this call made the folder
    /// for a source that names an app; `None` for a folder found.
    pub made: Option<Given>,
    _lock: Lock,
}

/// Makes or finds the version folder of `source` under `home` and reserves
/// it, its name taken through `names`. A folder is made in a staging folder
/// of its own and moved to its name whole, so a folder by that name is
/// complete or absent.
pub fn prepare(
    home: &Path,
    version: u16,
    source: &Source,
    names: &VersionNames,
) -> Result<Reservation, String> {
    let root = layout::holders_root(home);
    hide_platform::fs::private::create_dir_all(&root)
        .map_err(|error| format!("{} could not be made: {error}", root.display()))?;
    let lock = lock(&root, Mode::Shared)?.ok_or_else(|| {
        format!(
            "a cleanup of {} held it for {} s",
            root.display(),
            LOCK_WAIT.as_secs()
        )
    })?;
    let name = names
        .name(version, source)
        .map_err(|error| format!("the holder's files could not be read: {error}"))?;
    let dir = layout::holder_dir(home, &name);
    let made = if is_finished(&dir, &name) {
        None
    } else {
        let _making = lock_at(&root, MAKE_LOCK, Mode::Exclusive)?.ok_or_else(|| {
            format!(
                "another start held {}'s build lock for {} s",
                root.display(),
                LOCK_WAIT.as_secs()
            )
        })?;
        if is_finished(&dir, &name) {
            None
        } else {
            make(&root, &dir, &name, source)?
        }
    };
    let program = dir.join(program_name());
    Ok(Reservation {
        // The folder's name takes the identity, so a file here is its.
        as_app: source.identity.is_some() && privacy::has_identity_file(&program),
        program,
        dir,
        made,
        _lock: lock,
    })
}

/// Whether `dir` is a finished folder named `name`: its marker names it and
/// its program is there.
pub fn is_finished(dir: &Path, name: &str) -> bool {
    fs::read_to_string(dir.join(MARKER)).is_ok_and(|named| named == name)
        && dir.join(program_name()).is_file()
}

/// Makes the folder; answers what the system said of its holder when the
/// source names an app.
fn make(root: &Path, dir: &Path, name: &str, source: &Source) -> Result<Option<Given>, String> {
    #[cfg(test)]
    tests::note_make(root);
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let staging = root.join(format!(
        ".staging-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let made = copy(source, &staging, name).and_then(|given| {
        hide_platform::fs::atomic::rename_no_replace_path(&staging, dir)
            .or_else(|error| {
                // Another prepare made it first: theirs is the same content.
                if error.kind() == io::ErrorKind::AlreadyExists && is_finished(dir, name) {
                    Ok(())
                } else {
                    Err(error)
                }
            })
            .map(|()| given)
    });
    let _ = fs::remove_dir_all(&staging);
    made.map_err(|error| format!("{} could not be made: {error}", dir.display()))
}

fn copy(source: &Source, staging: &Path, name: &str) -> io::Result<Option<Given>> {
    hide_platform::fs::private::create_dir(staging)?;
    for (relative, from) in files(source)? {
        let to = staging.join(&relative);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&from, &to)?;
        // A read-only file could never be asked whether a process holds it,
        // nor removed with its folder (Windows).
        let mut permissions = fs::metadata(&to)?.permissions();
        if permissions.readonly() {
            #[allow(clippy::permissions_set_readonly_false)] // Windows' read-only attribute only
            permissions.set_readonly(false);
            fs::set_permissions(&to, permissions)?;
        }
    }
    // Here and only here: the folder appears under its name with the file
    // in it, before any holder runs from it, and the system is asked once
    // for a build, not once for a pane.
    let given = source
        .identity
        .as_ref()
        .map(|identity| privacy::give(&staging.join(program_name()), identity));
    fs::write(staging.join(MARKER), name)?;
    Ok(given)
}

/// Locks the root's lock file in `mode`, waiting up to [`LOCK_WAIT`];
/// `None` when the other side held it all that time.
fn lock(root: &Path, mode: Mode) -> Result<Option<Lock>, String> {
    lock_at(root, LOCK, mode)
}

fn lock_at(root: &Path, name: &str, mode: Mode) -> Result<Option<Lock>, String> {
    let path = root.join(name);
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|error| format!("{} could not be opened: {error}", path.display()))?;
    match lock_file(file, mode, LOCK_WAIT, &|| false) {
        Ok(Waited::Locked(lock)) => Ok(Some(lock)),
        Ok(_) => Ok(None),
        Err(error) => Err(format!("{} could not be locked: {error}", path.display())),
    }
}

/// What a prune did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pruned {
    /// Folders nothing used, now gone.
    pub removed: Vec<String>,
    /// Folders a process still uses, kept.
    pub in_use: Vec<String>,
    /// Folders that could not be judged or removed, with the reason; each is
    /// kept, or left under its claimed name for the next prune.
    pub failed: Vec<(String, String)>,
    /// How many folders remain when that is more than [`FOLDERS_CAP`].
    pub over_cap: Option<usize>,
    /// Starts held the lock for the whole wait, so nothing was looked at.
    pub busy: bool,
}

/// Removes every folder under `home`'s holder root that is not named in
/// `keep` and that nothing uses. Waits for starts that hold folders reserved
/// and holds new ones off while it runs.
pub fn prune(home: &Path, keep: &[&str]) -> Pruned {
    let root = layout::holders_root(home);
    let mut pruned = Pruned::default();
    if !root.is_dir() {
        return pruned;
    }
    let _lock = match lock(&root, Mode::Exclusive) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            pruned.busy = true;
            return pruned;
        }
        Err(error) => {
            pruned.failed.push((LOCK.to_owned(), error));
            return pruned;
        }
    };
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) => {
            pruned
                .failed
                .push((root.display().to_string(), error.to_string()));
            return pruned;
        }
    };
    let mut remaining = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == LOCK || name == MAKE_LOCK || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        if keep.contains(&name.as_str()) {
            remaining += 1;
            continue;
        }
        // A staging folder left by a prepare that died: no prepare runs
        // while this lock is held, and nothing runs from a staging folder.
        if name.starts_with(".staging-") {
            if let Err(error) = fs::remove_dir_all(entry.path()) {
                pruned.failed.push((name, error.to_string()));
            }
            continue;
        }
        // A folder an earlier prune claimed and could not finish is already
        // claimed; its original name is what follows the prefix.
        let (claimed, original) = if let Some(rest) = name.strip_prefix(".removing-") {
            (
                entry.path(),
                rest.rsplit_once('-')
                    .map_or(rest, |(name, _)| name)
                    .to_owned(),
            )
        } else {
            let claimed = root.join(format!(".removing-{name}-{}", std::process::id()));
            if let Err(error) = fs::rename(entry.path(), &claimed) {
                // Windows refuses to rename a folder a running program was
                // started from.
                match used(&entry.path()) {
                    Ok(true) => pruned.in_use.push(name),
                    _ => pruned
                        .failed
                        .push((name, format!("could not be claimed: {error}"))),
                }
                remaining += 1;
                continue;
            }
            (claimed, name.clone())
        };
        match used(&claimed) {
            Ok(false) => match fs::remove_dir_all(&claimed) {
                Ok(()) => pruned.removed.push(original),
                Err(error) => {
                    pruned.failed.push((original, error.to_string()));
                    remaining += 1;
                }
            },
            used => {
                // In use, or not known not to be: it keeps its name.
                let back = root.join(&original);
                let restored = fs::rename(&claimed, &back);
                match (used, restored) {
                    (Ok(true), Ok(())) => pruned.in_use.push(original),
                    (Ok(true), Err(error)) => pruned.failed.push((
                        original,
                        format!("in use, and its name could not be given back: {error}"),
                    )),
                    (Err(error), _) => pruned.failed.push((
                        original,
                        format!("whether it is used could not be told: {error}"),
                    )),
                    (Ok(false), _) => unreachable!("an unused folder is removed above"),
                }
                remaining += 1;
            }
        }
    }
    if remaining > FOLDERS_CAP {
        pruned.over_cap = Some(remaining);
    }
    pruned
}

/// Whether a process uses the folder `dir`.
fn used(dir: &Path) -> io::Result<bool> {
    #[cfg(windows)]
    {
        // Every program and library started from it, the holder, an
        // OpenConsole and an older holder alike, holds its file.
        hide_platform::fs::in_use::first_in_use(dir).map(|found| found.is_some())
    }
    #[cfg(not(windows))]
    {
        // Only the holder runs from a folder on macOS and Linux; a process
        // runs the file whatever its path is now.
        let program = dir.join(program_name());
        let file = match hide_platform::fs::identity::file_id(&program) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        };
        hide_platform::process::running(&file).map(|running| !running.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Barrier, OnceLock};

    fn makes() -> &'static Mutex<HashMap<PathBuf, usize>> {
        static MAKES: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();
        MAKES.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub(super) fn note_make(root: &Path) {
        *makes()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(root.to_path_buf())
            .or_default() += 1;
    }

    /// with-hide/hide#4197: 8 concurrent cold `holders::prepare` calls for the
    /// same build must serialize folder creation so `make()` runs once instead
    /// of 8 concurrent copies and signing checks.
    #[test]
    fn concurrent_cold_prepares_run_make_once_and_leave_no_staging() {
        let home = tempfile::tempdir().unwrap();
        let program = home.path().join("source-holder");
        fs::write(&program, b"fake-holder-binary").unwrap();
        let source = Source {
            program,
            conpty: None,
            identity: None,
        };
        let names = VersionNames::default();
        let barrier = Barrier::new(8);
        let root = layout::holders_root(home.path());

        let dirs: Vec<PathBuf> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        let reservation = prepare(home.path(), 1, &source, &names).unwrap();
                        assert!(reservation.program.is_file());
                        reservation.dir.clone()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let made_count = makes()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&root)
            .unwrap_or(0);
        assert_eq!(made_count, 1, "expected exactly one cold make()");
        assert!(dirs.iter().all(|dir| dir == &dirs[0]));
        let staging: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(".staging-"))
            .collect();
        assert!(staging.is_empty(), "leftover staging folders: {staging:?}");
    }
}
