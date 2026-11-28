//! One build of Hide as another Hide's machine runs it (PRD
//! device-connect-iroh D-77 (1), (2)): the programs a guest's node, its
//! `hide`, its hooks and its pane holders are, read here by the rule every
//! device's kit follows (`kit::select`), and placed in a guest's install
//! root on the machine that hosts it.
//!
//! The same code runs on both machines. The guest reads its build for the
//! host's platform and names it ([`GuestBuild`]); the host places a build
//! of that name from its own programs when they are that build, or from
//! the bytes the guest sends ([`place`]). Either way a build carries every
//! file its platform's kit names, `hide` among them ([`carries`]). A
//! build's folder counts only while every file its marker lists is there
//! ([`placed`]): one that lost a file after it was placed is placed again.
//!
//! A build is up to [`build::MAX_BYTES`], and its link may be slow: the
//! host takes each file a piece at a time into a file beside its name, so
//! no file is held in memory and no file has a time it must arrive in.

use std::io;
use std::path::{Path, PathBuf};

use hide_peer_protocol::build::{self, BuildFile};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use hide_node_link::device::UnsupportedCause;

use super::kit::contract::{CONTRACT, admit};
use super::{EstablishError, HELPER_NAME, HelperPackages, Payload, device_program, platform_label};

/// The most bytes of a file asked of its source, and held, at once.
const PIECE: usize = 64 * 1024;

fn hex(digest: impl AsRef<[u8]>) -> String {
    digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The file in a build's folder that names the build and lists its files,
/// written once every one of them matched ([`Marker`]).
pub const MARKER: &str = ".build";

/// What [`MARKER`] holds: the build's name and every file of it. A folder
/// counts as the build only while each file the list names is there at its
/// size, so a file that went after the marker was written (removed by a
/// hand, a disk, or a Hide that pruned the folder while it was being
/// filled) is placed again on the next ask. A marker that holds the name
/// alone, as builds before this one wrote it, lists nothing and counts as
/// no build: the next placement checks every file and writes this form.
#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    id: String,
    files: Vec<BuildFile>,
}

/// Whether `files` are a whole build for a machine of `os`/`arch`: each
/// program and runtime file that platform's kit names
/// (`contracts/device-kits.json`), so the node, its panes' `hide`, its hooks
/// and its pane holder all come with it. The guest checks its own build by
/// it and the host every build it places, so neither ever counts a build
/// that would start a node whose panes have no `hide`.
pub fn carries(files: &[BuildFile], os: &str, arch: &str) -> Result<(), String> {
    let kit = admit(os, arch, platform_label(os))?;
    let named: std::collections::BTreeSet<&str> =
        files.iter().map(|file| file.path.as_str()).collect();
    match kit
        .files(&CONTRACT.programs)
        .into_keys()
        .find(|path| !named.contains(path.as_str()))
    {
        Some(lacking) => Err(format!(
            "the build has no {lacking}, which every build for {} {arch} carries",
            platform_label(os)
        )),
        None => Ok(()),
    }
}

/// A build read whole for one platform.
pub struct GuestBuild {
    payload: Payload,
    files: Vec<BuildFile>,
    id: String,
}

impl HelperPackages {
    /// This build for a machine of `os`/`arch`: the node, the kit's parts,
    /// the pane holder and its runtime, all of them or a refusal that names
    /// what this build lacks for that platform.
    pub fn guest_build(&self, os: &str, arch: &str) -> Result<GuestBuild, EstablishError> {
        let payload = self.payload_for(os, arch)?;
        if !payload.missing.is_empty() {
            return Err(EstablishError::unsupported(
                UnsupportedCause::Build,
                payload.missing.join("; "),
            ));
        }
        let files: Vec<BuildFile> = payload
            .files
            .iter()
            .map(|file| BuildFile {
                path: file.relative.clone(),
                size: file.bytes.len() as u64,
                sha256: file.digest.clone(),
                executable: file.executable,
            })
            .collect();
        carries(&files, os, arch)
            .map_err(|reason| EstablishError::unsupported(UnsupportedCause::Build, reason))?;
        let id = build::id_of(&files);
        Ok(GuestBuild { payload, files, id })
    }
}

impl GuestBuild {
    /// The build's name: its folder in a guest's install root.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Every file of the build, in the order their bytes are sent.
    pub fn files(&self) -> &[BuildFile] {
        &self.files
    }

    /// The bytes of the file at `index` of [`GuestBuild::files`].
    pub fn bytes(&self, index: usize) -> Option<&[u8]> {
        self.payload
            .files
            .get(index)
            .map(|file| file.bytes.as_slice())
    }

    /// Places this build under `root`, for a host whose own programs are
    /// the build a guest named.
    pub fn place(&self, root: &Path) -> Result<PathBuf, String> {
        place(root, &self.id, &self.files, &mut self.source())
    }

    /// Every file's bytes one after the other, in the order of
    /// [`GuestBuild::files`]: what a guest sends and [`place`] takes.
    pub fn source(&self) -> impl io::Read + '_ {
        Source {
            files: self.payload.files.iter(),
            on: &[],
        }
    }
}

/// Where the node program of the build `id` is under `root`, when that
/// build is placed there whole: its marker names it and lists its files,
/// and every one of them is there at the size the list names, a program
/// one this machine runs ([`Marker`], [`as_listed`]). Reads each file's
/// size and mode, never its bytes, so a node's start costs no read of its
/// build.
pub fn placed(root: &Path, id: &str, os: &str) -> Option<PathBuf> {
    let folder = root.join(id);
    let marker: Marker = std::fs::read(folder.join(MARKER))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())?;
    let whole = marker.id == id
        && build::check(id, &marker.files).is_ok()
        && marker.files.iter().all(|file| {
            std::fs::metadata(path_in(&folder, file)).is_ok_and(|found| as_listed(&found, file))
        });
    whole.then(|| folder.join(device_program(HELPER_NAME, os)))
}

/// Whether `found` is `file` as its build lists it, short of its bytes: a
/// file of its size and, when the build names it a program, one the system
/// runs. A Unix mode is part of what was placed, and a program that lost
/// its execute bit cannot start; Windows runs a file by its name, which the
/// build fixes.
fn as_listed(found: &std::fs::Metadata, file: &BuildFile) -> bool {
    #[cfg(unix)]
    let runs = {
        use std::os::unix::fs::PermissionsExt;
        !file.executable || found.permissions().mode() & 0o100 != 0
    };
    #[cfg(not(unix))]
    let runs = true;
    found.is_file() && found.len() == file.size && runs
}

/// Where `file` of a build goes in the build's `folder`.
fn path_in(folder: &Path, file: &BuildFile) -> PathBuf {
    file.path
        .split('/')
        .fold(folder.to_path_buf(), |path, name| path.join(name))
}

/// [`GuestBuild::source`]: the build's files as one run of bytes.
struct Source<'a> {
    files: std::slice::Iter<'a, super::Package>,
    on: &'a [u8],
}

impl io::Read for Source<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.on.is_empty() {
            match self.files.next() {
                Some(file) => self.on = &file.bytes,
                None => return Ok(0),
            }
        }
        let taken = self.on.len().min(buffer.len());
        buffer[..taken].copy_from_slice(&self.on[..taken]);
        self.on = &self.on[taken..];
        Ok(taken)
    }
}

/// Places the build `id` under `root` from `source`: every file's bytes one
/// after the other, in the order of `files`. Each file is read a piece at a
/// time into `<name>.part` beside its name, digested as it goes, and takes
/// its name only when its size and digest are the ones the build names; a
/// file that fails leaves nothing behind. A file already there with the
/// build's bytes is kept, and its bytes in `source` are read past and
/// checked like any other's, so what follows stays in step. The marker,
/// which lists every file, is written last: a folder a failure left, or
/// one that lost a file since, is finished by the next call or removed
/// with the root. A build that lacks a file this machine's kit names is
/// refused before anything is written ([`carries`]). Answers where the
/// build's node program is.
///
/// `source` sets how long a piece may take; nothing here bounds a file.
pub fn place(
    root: &Path,
    id: &str,
    files: &[BuildFile],
    source: &mut dyn io::Read,
) -> Result<PathBuf, String> {
    use hide_platform::fs::atomic::{self, DurableAccess, DurableWriteError};
    use hide_platform::fs::private;
    build::check(id, files).map_err(str::to_owned)?;
    carries(files, std::env::consts::OS, std::env::consts::ARCH)?;
    let folder = root.join(id);
    private::create_dir_all(&folder).map_err(|error| {
        format!(
            "The build folder {} could not be made: {error}",
            folder.display()
        )
    })?;
    for file in files {
        let path = path_in(&folder, file);
        if there(&path, file) {
            take(source, file, &mut io::sink()).map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            private::create_dir_all(parent)
                .map_err(|error| format!("{} could not be made: {error}", parent.display()))?;
        }
        let access = if file.executable {
            DurableAccess::PrivateExecutable
        } else {
            DurableAccess::Private
        };
        atomic::write_file_durable_from(&path, access, |part| take(source, file, part)).map_err(
            |error| match error {
                // The file's own refusal, which names it.
                DurableWriteError::BeforeReplace { source, .. } => source.to_string(),
                error => format!("{} could not be written: {error}", path.display()),
            },
        )?;
    }
    mark(&folder, id, files)?;
    Ok(folder.join(device_program(HELPER_NAME, std::env::consts::OS)))
}

/// Writes the marker that says `folder` holds the build `id`, each of
/// `files` in it: the last step of [`place`], once every file matched.
pub fn mark(folder: &Path, id: &str, files: &[BuildFile]) -> Result<(), String> {
    use hide_platform::fs::{Access, atomic};
    let marker = folder.join(MARKER);
    let failed = |error: &dyn std::fmt::Display| {
        format!("{} could not be written: {error}", marker.display())
    };
    let listed = serde_json::to_vec(&Marker {
        id: id.to_owned(),
        files: files.to_vec(),
    })
    .map_err(|error| failed(&error))?;
    atomic::write_file(&marker, &listed, Access::Private)
        .map(drop)
        .map_err(|error| failed(&error))
}

/// Whether the file at `path` already is `file` as its build lists it
/// ([`as_listed`]) and holds the bytes the build names, read through a
/// piece at a time.
fn there(path: &Path, file: &BuildFile) -> bool {
    let Ok(mut found) = std::fs::File::open(path) else {
        return false;
    };
    if !found.metadata().is_ok_and(|found| as_listed(&found, file)) {
        return false;
    }
    let mut hasher = Sha256::new();
    io::copy(&mut found, &mut hasher).is_ok() && hex(hasher.finalize()) == file.sha256
}

/// Reads the bytes of `file` off `source` into `into`, a piece at a time,
/// and refuses them unless they are the ones the build names. The error
/// names the file and what failed.
fn take(source: &mut dyn io::Read, file: &BuildFile, into: &mut dyn io::Write) -> io::Result<()> {
    let failed = |what: &str, error: io::Error| {
        io::Error::new(
            error.kind(),
            format!("{} could not be {what}: {error}", file.path),
        )
    };
    let mut hasher = Sha256::new();
    let mut piece = vec![0u8; PIECE];
    let mut left = file.size;
    while left > 0 {
        let wanted = left.min(PIECE as u64) as usize;
        let read = match source.read(&mut piece[..wanted]) {
            Ok(0) => return Err(failed("read", io::ErrorKind::UnexpectedEof.into())),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(failed("read", error)),
        };
        hasher.update(&piece[..read]);
        into.write_all(&piece[..read])
            .map_err(|error| failed("written", error))?;
        left -= read as u64;
    }
    if hex(hasher.finalize()) != file.sha256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not the file the build names", file.path),
        ));
    }
    Ok(())
}

/// Removes every build under `root` but the ones named in `keep`, which a
/// host passes the build that runs and the one before it. Nothing but a
/// build's folder is touched: the guest build keeps its own files beside
/// them. Answers the builds removed.
pub fn prune(root: &Path, keep: &[&str]) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut removed = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !build::is_id(&name)
            || keep.contains(&name.as_str())
            || !entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            continue;
        }
        if std::fs::remove_dir_all(entry.path()).is_ok() {
            removed.push(name);
        }
    }
    removed.sort();
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, bytes: &[u8], executable: bool) -> BuildFile {
        BuildFile {
            path: path.to_owned(),
            size: bytes.len() as u64,
            sha256: hex(Sha256::digest(bytes)),
            executable,
        }
    }

    /// What is under a build's folder, by name.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// A source that counts what was asked of it and hands out at most
    /// `most` bytes at a time, as a slow link does.
    struct Trickle<'a> {
        bytes: &'a [u8],
        most: usize,
        asked: Vec<usize>,
    }

    impl io::Read for Trickle<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.asked.push(buffer.len());
            let taken = self.bytes.len().min(buffer.len()).min(self.most);
            buffer[..taken].copy_from_slice(&self.bytes[..taken]);
            self.bytes = &self.bytes[taken..];
            Ok(taken)
        }
    }

    /// This machine's kit as a build: every file the kit names, each one's
    /// bytes its own path but the node program's, which are `node`, and
    /// every file's bytes one after the other in the build's order, as a
    /// guest sends them.
    fn whole(node: &[u8]) -> (Vec<BuildFile>, Vec<u8>) {
        let kit = admit(std::env::consts::OS, std::env::consts::ARCH, "this machine").unwrap();
        let program = device_program(HELPER_NAME, std::env::consts::OS);
        let mut files = Vec::new();
        let mut bytes = Vec::new();
        for (path, executable) in kit.files(&CONTRACT.programs) {
            let content = if path == program {
                node
            } else {
                path.as_bytes()
            };
            files.push(file(&path, content, executable));
            bytes.extend_from_slice(content);
        }
        (files, bytes)
    }

    /// The file of a build's folder that is its panes' `hide`.
    fn cli(folder: &Path) -> PathBuf {
        folder.join(device_program(super::super::CLI_NAME, std::env::consts::OS))
    }

    #[test]
    fn a_build_counts_as_placed_only_while_every_file_it_lists_is_there() {
        let root = tempfile::tempdir().unwrap();
        let (files, bytes) = whole(b"node");
        let id = build::id_of(&files);
        let folder = root.path().join(&id);
        let on_this = |root: &Path| placed(root, &id, std::env::consts::OS);

        // A file that is not the one named stops the build before its
        // marker: nothing is placed, and nothing of the file is left.
        let mut wrong = bytes.clone();
        *wrong.last_mut().unwrap() ^= 1;
        let last = &files.last().unwrap().path;
        let refused = place(root.path(), &id, &files, &mut wrong.as_slice());
        assert_eq!(
            refused.unwrap_err(),
            format!("{last} is not the file the build names")
        );
        assert_eq!(on_this(root.path()), None);
        assert!(!path_in(&folder, files.last().unwrap()).exists());

        // Bytes that end early are no file either.
        let short = place(root.path(), &id, &files, &mut &bytes[..bytes.len() - 1]);
        assert!(
            short
                .unwrap_err()
                .starts_with(&format!("{last} could not be read")),
        );
        assert_eq!(on_this(root.path()), None);

        // The whole build again: the files already there are read past, so
        // the last one's bytes are the right ones.
        let placed_at = place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap();
        assert_eq!(std::fs::read(&placed_at).unwrap(), b"node");
        assert_eq!(on_this(root.path()), Some(placed_at.clone()));
        let hide = cli(&folder);
        let hide_bytes = std::fs::read(&hide).unwrap();

        // The build's `hide` goes after its marker was written, as on a
        // machine whose folder was pruned while it was being filled: the
        // folder is no build, and the next placement puts the file back.
        std::fs::remove_file(&hide).unwrap();
        assert_eq!(
            on_this(root.path()),
            None,
            "a folder without its hide is not placed"
        );
        assert_eq!(
            place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap(),
            placed_at
        );
        assert_eq!(std::fs::read(&hide).unwrap(), hide_bytes);
        assert_eq!(on_this(root.path()), Some(placed_at.clone()));

        // A file cut short is no file of the build either.
        std::fs::write(&hide, b"h").unwrap();
        assert_eq!(on_this(root.path()), None);
        place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap();
        assert_eq!(std::fs::read(&hide).unwrap(), hide_bytes);

        // Nor is a program that can no longer be run: the next placement
        // writes it again as one.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let not_runnable = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&placed_at, not_runnable).unwrap();
            assert_eq!(on_this(root.path()), None);
            place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap();
            let mode = std::fs::metadata(&placed_at).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
            assert_eq!(on_this(root.path()), Some(placed_at.clone()));
        }

        // The marker an earlier build wrote names the build and lists no
        // file: the folder is placed again, and its marker then lists them.
        std::fs::write(folder.join(MARKER), id.as_bytes()).unwrap();
        assert_eq!(on_this(root.path()), None);
        place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap();
        assert_eq!(on_this(root.path()), Some(placed_at.clone()));

        // Asked again, it is the same build in the same place, and bytes
        // that are not a kept file's are still refused.
        assert_eq!(
            place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap(),
            placed_at
        );
        let mut first_wrong = bytes.clone();
        first_wrong[0] ^= 1;
        assert!(place(root.path(), &id, &files, &mut first_wrong.as_slice()).is_err());
        assert_eq!(std::fs::read(&placed_at).unwrap(), b"node");
    }

    /// A build that does not carry a file its platform's kit names is
    /// refused whole, whatever the guest calls it: a node of it would run
    /// panes with no `hide`.
    #[test]
    fn a_build_without_its_hide_is_never_placed() {
        let root = tempfile::tempdir().unwrap();
        let (files, bytes) = whole(b"node");
        let hide = device_program(super::super::CLI_NAME, std::env::consts::OS);
        let at = files.iter().position(|file| file.path == hide).unwrap();
        let skipped: usize = files[..at].iter().map(|file| file.size as usize).sum();
        let mut lacking = files.clone();
        let gone = lacking.remove(at);
        let mut sent = bytes[..skipped].to_vec();
        sent.extend_from_slice(&bytes[skipped + gone.size as usize..]);
        let id = build::id_of(&lacking);

        let refused = place(root.path(), &id, &lacking, &mut sent.as_slice()).unwrap_err();
        assert!(
            refused.starts_with(&format!("the build has no {hide},")),
            "{refused}"
        );
        assert!(!root.path().join(&id).exists(), "nothing of it is written");
        assert_eq!(placed(root.path(), &id, std::env::consts::OS), None);
    }

    /// A file larger than a piece is taken a piece at a time, however few
    /// bytes each read brings: no read asks for more than a piece, and what
    /// a writer that was killed left beside the file's name is replaced.
    #[test]
    fn a_file_is_taken_a_piece_at_a_time_and_a_part_left_behind_is_replaced() {
        let root = tempfile::tempdir().unwrap();
        let program = device_program(HELPER_NAME, std::env::consts::OS);
        let node: Vec<u8> = (0..PIECE * 3 + 17).map(|at| (at % 251) as u8).collect();
        let (files, bytes) = whole(&node);
        let id = build::id_of(&files);
        let folder = root.path().join(&id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{program}.part")), b"half").unwrap();

        let mut source = Trickle {
            bytes: &bytes,
            most: 1000,
            asked: Vec::new(),
        };
        let placed_at = place(root.path(), &id, &files, &mut source).unwrap();

        assert_eq!(std::fs::read(&placed_at).unwrap(), node);
        assert!(source.asked.iter().all(|asked| *asked <= PIECE));
        assert!(source.asked.len() > node.len() / 1000);
        let left = names(&folder);
        assert!(left.iter().any(|name| name == MARKER), "{left:?}");
        assert!(left.iter().all(|name| !name.ends_with(".part")), "{left:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&placed_at).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }

    #[test]
    fn a_prune_keeps_the_named_builds_and_everything_that_is_not_a_build() {
        let root = tempfile::tempdir().unwrap();
        for name in [
            "0000000000000001",
            "0000000000000002",
            "0000000000000003",
            ".hide",
        ] {
            std::fs::create_dir_all(root.path().join(name).join("x")).unwrap();
        }
        std::fs::write(root.path().join("current"), b"").unwrap();
        assert_eq!(
            prune(root.path(), &["0000000000000003", "0000000000000002"]),
            ["0000000000000001"]
        );
        let mut left: Vec<String> = std::fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [".hide", "0000000000000002", "0000000000000003", "current"]
        );
    }
}
