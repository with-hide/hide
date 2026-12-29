//! A `Codex` rollout is one session with two forms on disk. `Codex` rewrites a
//! rollout it has not written for a week as `<name>.jsonl.zst` (one zstd frame
//! that states its decoded size, the modification time kept) and removes the
//! plain file, and writes the plain file back before it appends again
//! (openai/codex, `codex-rs/rollout/src/compression.rs`). While both are
//! there the plain one is the session.
//!
//! Everywhere above this layer the session is its plain `.jsonl` path: the
//! compressed name appears only where a file is listed, looked at or opened.
//! Its size is the decoded size and its time the one `Codex` kept, so nothing
//! that compares a session's size, time or identity sees it move when its form
//! does. Only a file named as `Codex` names a rollout has a second form.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

/// The most one compressed rollout may decode to. A larger one is refused
/// where its records are read; its size and first records still answer.
pub(crate) const DECODED_LIMIT_BYTES: u64 = 512 * 1024 * 1024;
/// The decoded rollouts kept for the next read, oldest out, by count and by
/// their decoded bytes. The newest stays whatever its size, up to
/// [`DECODED_LIMIT_BYTES`]: a reader that takes a session in steps opens it
/// again for each, and would decode all of it every time.
const KEPT_FILES: usize = 8;
const KEPT_BYTES: u64 = 256 * 1024 * 1024;
/// A zstd frame header is at most this long.
const FRAME_HEADER_BYTES: usize = 18;

/// Whether `path` is named as `Codex` names a session's rollout.
pub(crate) fn is_rollout(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("jsonl"))
        && path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("rollout-"))
}

/// The compressed form's path of the rollout at `path`.
fn compressed(path: &Path) -> Option<PathBuf> {
    is_rollout(path).then(|| {
        let mut name = path.as_os_str().to_owned();
        name.push(".zst");
        PathBuf::from(name)
    })
}

/// The session a file stands for: a compressed rollout's plain path, any
/// other path as it is.
pub(crate) fn session_path(path: PathBuf) -> PathBuf {
    if path.extension() == Some(OsStr::new("zst")) && is_rollout(&path.with_extension("")) {
        path.with_extension("")
    } else {
        path
    }
}

fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

/// The path of the file that holds the session at `path` now: the plain one,
/// or the compressed rollout when only that is there.
pub(crate) fn held(path: &Path) -> Cow<'_, Path> {
    match compressed(path) {
        Some(compressed) if absent(path) && !absent(&compressed) => Cow::Owned(compressed),
        _ => Cow::Borrowed(path),
    }
}

/// The session a directory entry stands for, for a walk of a `Codex` store:
/// each session once, under its plain path.
pub(crate) fn listed(path: PathBuf) -> Option<PathBuf> {
    if path.extension() == Some(OsStr::new("jsonl")) {
        return Some(path);
    }
    let session = session_path(path.clone());
    (session != path && absent(&session)).then_some(session)
}

/// What a session file is, by its path: the decoded size of a compressed
/// rollout, and the time its file carries.
#[derive(Debug)]
pub(crate) struct Metadata {
    len: u64,
    modified: Option<SystemTime>,
    is_file: bool,
}

impl Metadata {
    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    pub(crate) fn modified(&self) -> io::Result<SystemTime> {
        self.modified
            .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))
    }

    pub(crate) fn is_file(&self) -> bool {
        self.is_file
    }

    pub(super) fn decoded(len: u64, compressed: &fs::Metadata) -> Self {
        Self {
            len,
            ..Self::of_plain(compressed)
        }
    }

    pub(crate) fn of_plain(metadata: &fs::Metadata) -> Self {
        Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            is_file: metadata.is_file(),
        }
    }
}

/// [`fs::metadata`] of the session at `path`, in whichever form it is.
pub(crate) fn metadata(path: &Path) -> io::Result<Metadata> {
    let missing = match fs::metadata(path) {
        Ok(metadata) => return Ok(Metadata::of_plain(&metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound && is_rollout(path) => error,
        Err(error) => return Err(error),
    };
    match super::file::open(path) {
        Ok(file) => file.metadata(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(missing),
        Err(error) => Err(error),
    }
}

/// Which compressed file was decoded, so a rewritten one is decoded again.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    file: hide_platform::fs::identity::FileId,
    bytes: u64,
    modified: Option<SystemTime>,
}

struct Kept {
    key: Key,
    len: u64,
    decoded: Arc<File>,
}

/// The one used last is at the back.
static KEPT: Mutex<VecDeque<Kept>> = Mutex::new(VecDeque::new());

/// Reads a file from its start through a position of its own.
pub(super) struct From0<'a> {
    pub(super) file: &'a File,
    pub(super) at: u64,
}

impl Read for From0<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = hide_platform::fs::read_at(self.file, buffer, self.at)?;
        self.at += read as u64;
        Ok(read)
    }
}

/// The decoded size the frame header of `compressed` states.
pub(super) fn stated_len(compressed: &File) -> io::Result<Option<u64>> {
    let mut header = [0; FRAME_HEADER_BYTES];
    let mut read = 0;
    let mut file = From0 {
        file: compressed,
        at: 0,
    };
    while read < header.len() {
        match file.read(&mut header[read..])? {
            0 => break,
            count => read += count,
        }
    }
    zstd::zstd_safe::get_frame_content_size(&header[..read])
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Not a zstd frame."))
}

/// The decoded bytes of `compressed` from its first frame.
pub(super) fn decoder(compressed: &File) -> io::Result<impl Read + '_> {
    zstd::stream::read::Decoder::new(From0 {
        file: compressed,
        at: 0,
    })
}

/// How many of the kept rollouts, sized `lens` from the oldest, go so that the
/// rest fit the caps.
fn past_the_caps(lens: impl DoubleEndedIterator<Item = u64> + ExactSizeIterator) -> usize {
    let count = lens.len();
    let mut bytes = 0;
    let fit = lens
        .rev()
        .take(KEPT_FILES)
        .take_while(|len| {
            bytes += len;
            bytes <= KEPT_BYTES
        })
        .count();
    count - fit.max(1).min(count)
}

fn too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::FileTooLarge,
        "Compressed session decodes past its cap.",
    )
}

/// `compressed` decoded into an unnamed file, and its size. Kept for the next
/// read; the returned file is shared, so it is read by position
/// ([`hide_platform::fs::read_at`]) alone. `stated` is its frame header's
/// size, which the decoded bytes must match.
pub(super) fn decoded(compressed: &File, stated: Option<u64>) -> io::Result<(Arc<File>, u64)> {
    let metadata = compressed.metadata()?;
    let key = Key {
        file: hide_platform::fs::identity::file_id_of(compressed)?,
        bytes: metadata.len(),
        modified: metadata.modified().ok(),
    };
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    {
        let mut kept = kept();
        if let Some(at) = kept.iter().position(|entry| entry.key == key)
            && let Some(entry) = kept.remove(at)
        {
            let found = (Arc::clone(&entry.decoded), entry.len);
            kept.push_back(entry);
            return Ok(found);
        }
    }
    if stated.is_some_and(|len| len > DECODED_LIMIT_BYTES) {
        return Err(too_large());
    }
    // Decoded outside the lock: two first reads of one file both decode it.
    let mut file = tempfile::tempfile()?;
    let len = io::copy(
        &mut decoder(compressed)?.take(DECODED_LIMIT_BYTES + 1),
        &mut file,
    )?;
    file.flush()?;
    if len > DECODED_LIMIT_BYTES {
        return Err(too_large());
    }
    // `Codex` writes one frame that states its size; anything else is not a
    // rollout whose size a listing could have told.
    if stated.is_some_and(|stated| stated != len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Compressed session does not decode to its stated size.",
        ));
    }
    let decoded = Arc::new(file);
    let mut kept = kept();
    kept.retain(|entry| entry.key != key);
    kept.push_back(Kept {
        key,
        len,
        decoded: Arc::clone(&decoded),
    });
    let out = past_the_caps(kept.iter().map(|entry| entry.len));
    kept.drain(..out);
    Ok((decoded, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_decoded_rollout_is_kept_whatever_its_size_and_the_rest_within_the_caps() {
        let out = |lens: &[u64]| past_the_caps(lens.iter().copied());
        assert_eq!(out(&[DECODED_LIMIT_BYTES]), 0);
        assert_eq!(out(&[1, 1, DECODED_LIMIT_BYTES]), 2);
        assert_eq!(out(&[KEPT_BYTES / 2, KEPT_BYTES / 2]), 0);
        assert_eq!(out(&[1, KEPT_BYTES / 2, KEPT_BYTES / 2]), 1);
        assert_eq!(out(&[1; KEPT_FILES]), 0);
        assert_eq!(out(&[1; KEPT_FILES + 2]), 2);
    }

    #[test]
    fn only_a_rollout_has_a_second_form() {
        let dir = tempfile::tempdir().unwrap();
        let rollout = dir.path().join("rollout-2026-01-01T00-00-00-a.jsonl");
        let other = dir.path().join("session.jsonl");
        for plain in [&rollout, &other] {
            let mut name = plain.as_os_str().to_owned();
            name.push(".zst");
            fs::write(name, zstd::encode_all(&b"{}\n"[..], 3).unwrap()).unwrap();
        }
        assert_eq!(metadata(&rollout).unwrap().len(), 3);
        assert_eq!(
            metadata(&other).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        let compressed = |plain: &Path| PathBuf::from(format!("{}.zst", plain.display()));
        assert_eq!(listed(compressed(&rollout)), Some(rollout.clone()));
        assert_eq!(listed(compressed(&other)), None);
        // Once the plain file is back, it alone is the session.
        fs::write(&rollout, "{}\n{}\n").unwrap();
        assert_eq!(listed(compressed(&rollout)), None);
        assert_eq!(metadata(&rollout).unwrap().len(), 6);
    }
}
