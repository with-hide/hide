//! One build of Hide as another Hide's machine runs it (PRD
//! device-connect-iroh D-77 (1), (2)): the programs a guest's node, its
//! `hide`, its hooks and its pane holders are, read here by the rule every
//! device's kit follows (`kit::select`), and placed in a guest's install
//! root on the machine that hosts it.
//!
//! The same code runs on both machines. The guest reads its build for the
//! host's platform and names it ([`GuestBuild`]); the host places a build
//! of that name from its own programs when they are that build, or from
//! the bytes the guest sends ([`place`]). The guest names a build only when
//! it carries every file of its kit ([`carries`]), and a host takes one
//! only when it carries the programs a node runs with, `hide` among them
//! ([`runs_a_node`]). A build's folder counts only while every file its
//! marker lists is there ([`placed`]): one that lost a file after it was
//! placed is placed again.
//!
//! A build a host takes is up to [`build::MAX_BYTES`], and its link may be
//! slow: the host takes each file a piece at a time into a file beside its
//! name, so no file is held in memory and no file has a time it must arrive
//! in.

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
/// alone, as builds before this one wrote it, is read into this form the
/// first time the folder is looked at ([`adopt`]).
#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    id: String,
    files: Vec<BuildFile>,
}

/// Whether `files` are a whole build for a machine of `os`/`arch`: each
/// program and runtime file that platform's kit names
/// (`contracts/device-kits.json`), so the node, its panes' `hide`, its hooks
/// and its pane holder all come with it. The guest checks its own build by
/// it before it names the build to a host; a host holds a build to
/// [`runs_a_node`] instead, since its own release's kit may name a file an
/// older guest's build never had.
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

/// Whether `files` carry what a host runs a guest's node with on a machine
/// of `os`: every one of [`build::NODE_PROGRAMS`], spelled as that machine
/// names programs. A host holds every build it places or runs to this, and
/// never to its own release's kit ([`carries`]).
fn runs_a_node(files: &[BuildFile], os: &str) -> Result<(), String> {
    let lacking = build::NODE_PROGRAMS
        .iter()
        .map(|name| device_program(name, os))
        .find(|program| !files.iter().any(|file| &file.path == program));
    match lacking {
        Some(lacking) => Err(format!(
            "the build has no {lacking}, which a host runs every guest's node with"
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
/// the list carries what a node runs with ([`runs_a_node`]), and every one
/// of them is there at the size the list names, a program one this machine
/// runs ([`Marker`], [`as_listed`]), whatever the files come to together:
/// [`build::MAX_BYTES`] bounds what a host takes ([`place`]), not a folder
/// it holds ([`build::check_list`]). Reads each file's size and mode, never
/// its bytes, so a node's start costs no read of its build; the one
/// exception is a marker of the earlier form, read once into this one
/// ([`adopt`]).
pub fn placed(root: &Path, id: &str, os: &str) -> Option<PathBuf> {
    let folder = root.join(id);
    let written = std::fs::read(folder.join(MARKER)).ok()?;
    let marker: Marker = match serde_json::from_slice(&written) {
        Ok(marker) => marker,
        Err(_) if build::is_id(id) && written == id.as_bytes() => adopt(&folder, id, os)?,
        Err(_) => return None,
    };
    let whole = marker.id == id
        && build::check_list(id, &marker.files).is_ok()
        && runs_a_node(&marker.files, os).is_ok()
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

/// The marker a build before 2026-11-29 wrote, the build's name alone, read
/// into this form: every file in `folder` is listed with its size, its
/// digest and whether it is a program, and the list is written as the
/// marker when it is the build `id` and carries what a node runs with.
/// `None` otherwise, and the folder is then placed again on the next ask.
/// A transition path: a host updated from such a build runs its guests'
/// nodes from the folders it placed, a guest's panes while it is away
/// among them (B16), with no build sent again; it goes once no supported
/// release writes the name alone. Reads every byte of the build, at most
/// [`build::MAX_BYTES`], once.
fn adopt(folder: &Path, id: &str, os: &str) -> Option<Marker> {
    let mut files = Vec::new();
    for found in found_in(folder)? {
        let digest = std::fs::File::open(&found.at)
            .and_then(|mut opened| digest_of(&mut opened))
            .ok()?;
        files.push(BuildFile {
            executable: written_as_program(&found.metadata, &found.path, os),
            size: found.metadata.len(),
            path: found.path,
            sha256: digest,
        });
    }
    build::check(id, &files).ok()?;
    runs_a_node(&files, os).ok()?;
    mark(folder, id, &files).ok()?;
    Some(Marker {
        id: id.to_owned(),
        files,
    })
}

/// A file found in a build's folder ([`found_in`]).
struct Found {
    /// Its path in the build, `/` between names.
    path: String,
    /// Where it is.
    at: PathBuf,
    metadata: std::fs::Metadata,
}

/// Every file under `folder` but the marker and a part an unfinished write
/// left. `None` at anything that is neither a file nor a folder, or past
/// the files and bytes a build may have.
fn found_in(folder: &Path) -> Option<Vec<Found>> {
    let mut found = Vec::new();
    let mut bytes = 0u64;
    let mut folders = vec![(String::new(), folder.to_path_buf())];
    while let Some((prefix, at)) = folders.pop() {
        for entry in std::fs::read_dir(&at).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let path = format!("{prefix}{name}");
            let metadata = std::fs::symlink_metadata(entry.path()).ok()?;
            if metadata.is_dir() {
                folders.push((format!("{path}/"), entry.path()));
            } else if !metadata.is_file() {
                return None;
            } else if path != MARKER && !name.ends_with(".part") {
                bytes = bytes.saturating_add(metadata.len());
                found.push(Found {
                    path,
                    at: entry.path(),
                    metadata,
                });
                if found.len() > build::MAX_FILES || bytes > build::MAX_BYTES {
                    return None;
                }
            }
        }
    }
    Some(found)
}

/// Whether a build lists the file `found`, at `path` in it, as a program:
/// on Unix its mode says, as [`place`] wrote it; Windows runs a file by its
/// name, and this machine's kit says which of its files are programs.
#[cfg(unix)]
fn written_as_program(found: &std::fs::Metadata, _path: &str, _os: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    found.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn written_as_program(_found: &std::fs::Metadata, path: &str, os: &str) -> bool {
    admit(os, std::env::consts::ARCH, platform_label(os))
        .is_ok_and(|kit| kit.files(&CONTRACT.programs).get(path) == Some(&true))
}

/// The SHA-256 of what is left to read of `file`, lowercase hex, read a
/// piece at a time.
fn digest_of(file: &mut std::fs::File) -> io::Result<String> {
    let mut hasher = Sha256::new();
    io::copy(file, &mut hasher)?;
    Ok(hex(hasher.finalize()))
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
/// with the root. A build that lacks a program a node runs with is refused
/// before anything is written ([`runs_a_node`]). Answers where the build's
/// node program is.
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
    runs_a_node(files, std::env::consts::OS)?;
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
/// `files` in it: the last step of [`place`], once every file matched, and
/// of [`adopt`]. A marker alone makes no build: [`placed`] counts the folder
/// only while the list carries what a node runs with and every file it
/// lists is there.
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
    digest_of(&mut found).is_ok_and(|digest| digest == file.sha256)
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
/// host passes the build it is placing and those the guest may still run
/// or is sending (`launch::BUILDS_KEPT`), and those a process on this
/// machine runs (`hide_host::kit::remove_build`): the root may be the
/// device helper's, from which a core moved before 1.2.0 runs. Nothing but
/// a build's folder is touched: the guest build keeps its own files beside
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
        if hide_host::kit::remove_build(&entry.path()) {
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

    /// A folder an earlier host build placed, its marker the build's name
    /// alone, is that build once its files are: the first look reads them
    /// and writes the marker that lists them, so a host updated from that
    /// build runs its guests' nodes from it, a guest's that is away among
    /// them, with nothing sent again. One that lost its `hide` is no build,
    /// and its marker is left as it was.
    #[test]
    fn a_build_an_earlier_host_placed_counts_as_it_is() {
        let root = tempfile::tempdir().unwrap();
        let (files, bytes) = whole(b"node");
        let id = build::id_of(&files);
        let folder = root.path().join(&id);
        let placed_at = place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap();
        let earlier = || std::fs::write(folder.join(MARKER), id.as_bytes()).unwrap();
        let listed = || -> Option<Marker> {
            serde_json::from_slice(&std::fs::read(folder.join(MARKER)).unwrap()).ok()
        };

        earlier();
        assert_eq!(
            placed(root.path(), &id, std::env::consts::OS),
            Some(placed_at.clone())
        );
        let marker = listed().expect("the marker lists the build's files now");
        assert_eq!(marker.id, id);
        assert_eq!(build::id_of(&marker.files), id);

        earlier();
        std::fs::remove_file(cli(&folder)).unwrap();
        assert_eq!(placed(root.path(), &id, std::env::consts::OS), None);
        assert!(
            listed().is_none(),
            "a folder that is not the build keeps its marker"
        );
        place(root.path(), &id, &files, &mut bytes.as_slice()).unwrap();
        assert_eq!(
            placed(root.path(), &id, std::env::consts::OS),
            Some(placed_at)
        );
    }

    /// Every device kit carries the programs a host runs a guest's node
    /// with, so the guest's own check of its build ([`carries`]) never
    /// passes a build a host refuses ([`runs_a_node`]).
    #[test]
    fn every_kit_carries_what_a_host_runs_a_node_with() {
        for program in build::NODE_PROGRAMS {
            assert!(
                CONTRACT.programs.iter().any(|named| named == program),
                "{program}"
            );
        }
    }

    /// A build that does not carry a program a host runs a node with is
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

    /// The cap on a build ([`build::MAX_BYTES`]) is on what a host takes:
    /// one past it is refused before a byte is read, while a build already
    /// in its folder counts as placed whatever its size, as a development
    /// build a journey places for its host does (with-hide/hide#3417).
    #[test]
    fn a_build_past_the_cap_is_never_taken_but_counts_once_placed() {
        let root = tempfile::tempdir().unwrap();
        let program = device_program(HELPER_NAME, std::env::consts::OS);
        let (mut files, _) = whole(b"node");
        let node = files.iter_mut().find(|file| file.path == program).unwrap();
        node.size = build::MAX_BYTES + 1;
        let id = build::id_of(&files);
        let folder = root.path().join(&id);

        let refused = place(root.path(), &id, &files, &mut io::empty()).unwrap_err();
        assert_eq!(refused, "the build is larger than a build may be");
        assert!(!folder.exists(), "nothing of it is written");

        // Placed by a hand: each file at its listed length, which sets the
        // length and writes none of its bytes, then the marker.
        for file in &files {
            let path = path_in(&folder, file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::File::create(&path)
                .unwrap()
                .set_len(file.size)
                .unwrap();
            #[cfg(unix)]
            if file.executable {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            }
        }
        mark(&folder, &id, &files).unwrap();
        assert_eq!(
            placed(root.path(), &id, std::env::consts::OS),
            Some(folder.join(&program))
        );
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
