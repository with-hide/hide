//! Opening a session file and naming the file that was opened.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use sha2::{Digest, Sha256};

use super::rollout::{self, Metadata};

/// A session file opened for reading. A compressed `Codex` rollout
/// ([`rollout`]) reads as its decoded bytes, decoded on the first read of
/// them, so a caller that asks only what the file is pays for no decoding.
pub(crate) struct SessionFile {
    /// The file on disk, in the form it is in.
    disk: File,
    compressed: Option<Compressed>,
}

struct Compressed {
    stated: Option<u64>,
    decoded: OnceLock<(Arc<File>, u64)>,
    /// This handle's position in the decoded bytes.
    at: AtomicU64,
}

impl SessionFile {
    fn decoded(&self, compressed: &Compressed) -> io::Result<(Arc<File>, u64)> {
        if let Some(found) = compressed.decoded.get() {
            return Ok(found.clone());
        }
        let found = rollout::decoded(&self.disk, compressed.stated)?;
        Ok(compressed.decoded.get_or_init(|| found).clone())
    }

    /// The file on disk, for a question about that file itself (its links,
    /// whether it is the one a path names), never for its bytes.
    pub(crate) fn disk(&self) -> &File {
        &self.disk
    }

    /// The session's size, the decoded one of a compressed rollout, and the
    /// time its file carries.
    pub(crate) fn metadata(&self) -> io::Result<Metadata> {
        let disk = self.disk.metadata()?;
        let Some(compressed) = &self.compressed else {
            return Ok(Metadata::of_plain(&disk));
        };
        let len = match compressed.stated {
            Some(len) => len,
            None => self.decoded(compressed)?.1,
        };
        Ok(Metadata::decoded(len, &disk))
    }

    /// Another handle on the same file. A plain file's clone shares its
    /// position, as [`File::try_clone`] does; a compressed one's has its own.
    pub(crate) fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            disk: self.disk.try_clone()?,
            compressed: self.compressed.as_ref().map(|compressed| Compressed {
                stated: compressed.stated,
                decoded: compressed.decoded.clone(),
                at: AtomicU64::new(compressed.at.load(Ordering::Relaxed)),
            }),
        })
    }

    /// The first records, for a reader of a session's header alone: a
    /// compressed rollout is decoded only as far as the reader reads.
    pub(crate) fn head(&self) -> io::Result<Box<dyn Read + '_>> {
        match &self.compressed {
            None => {
                (&self.disk).seek(SeekFrom::Start(0))?;
                Ok(Box::new(&self.disk))
            }
            Some(compressed) => Ok(match compressed.decoded.get() {
                Some((decoded, _)) => Box::new(rollout::From0 {
                    file: decoded,
                    at: 0,
                }),
                None => Box::new(rollout::decoder(&self.disk)?),
            }),
        }
    }
}

impl Read for &SessionFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(compressed) = &self.compressed else {
            return (&self.disk).read(buffer);
        };
        let (decoded, _) = self.decoded(compressed)?;
        let at = compressed.at.load(Ordering::Relaxed);
        let read = hide_platform::fs::read_at(&decoded, buffer, at)?;
        compressed.at.store(at + read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

impl Seek for &SessionFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let Some(compressed) = &self.compressed else {
            return (&self.disk).seek(to);
        };
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => compressed.at.load(Ordering::Relaxed).checked_add_signed(by),
            SeekFrom::End(by) => self.metadata()?.len().checked_add_signed(by),
        }
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        compressed.at.store(at, Ordering::Relaxed);
        Ok(at)
    }
}

impl Read for SessionFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self).read(buffer)
    }
}

impl Seek for SessionFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        (&*self).seek(to)
    }
}

/// Opens a session file for reading without waiting on it: a pipe or a
/// device named where a session file should be is refused at once instead of
/// blocking the reader, and so is a folder. A rollout `Codex` compressed is
/// opened at its plain path.
pub(crate) fn open(path: &Path) -> io::Result<SessionFile> {
    open_with_links(path, true)
}

/// [`open`] that also refuses a link at `path` itself, for a reader whose
/// path was proven inside a session folder and must open that very file.
pub(crate) fn open_nofollow(path: &Path) -> io::Result<SessionFile> {
    open_with_links(path, false)
}

fn open_with_links(path: &Path, follow: bool) -> io::Result<SessionFile> {
    // `Codex` publishes one form before it removes the other, so a session
    // that changed form between the two looks is found by looking again.
    let mut result = open_disk(path, follow);
    if rollout::is_rollout(path) {
        for _ in 0..2 {
            match &result {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                _ => break,
            }
            let held = rollout::held(path);
            if held.as_ref() != path {
                match open_disk(&held, follow) {
                    Ok(disk) => {
                        let stated = rollout::stated_len(&disk)?;
                        return Ok(SessionFile {
                            disk,
                            compressed: Some(Compressed {
                                stated,
                                decoded: OnceLock::new(),
                                at: AtomicU64::new(0),
                            }),
                        });
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            result = open_disk(path, follow);
        }
    }
    result.map(|disk| SessionFile {
        disk,
        compressed: None,
    })
}

/// The file at `path` itself, for a reader of a file that has no second form
/// (a database and what lies beside it).
pub(crate) fn open_disk_nofollow(path: &Path) -> io::Result<File> {
    open_disk(path, false)
}

fn open_disk(path: &Path, follow: bool) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | if follow { 0 } else { libc::O_NOFOLLOW });
    }
    let file = options.open(path)?;
    if !follow
        && hide_platform::fs::identity::file_id_nofollow(path)?
            != hide_platform::fs::identity::file_id_of(&file)?
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Session source is linked.",
        ));
    }
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Session source is not a regular file.",
        ));
    }
    Ok(file)
}

/// Which file a descriptor reads, so a reader that resumes by offset can
/// tell an atomic replacement at the same path from an append.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) struct FileIdentity {
    pub(crate) first: u64,
    pub(crate) second: u64,
    /// Windows keeps a 128-bit file index. Old Unix checkpoints omit this.
    #[serde(default)]
    pub(crate) high: u64,
}

/// The first half of a rollout's identity, which no file system gives a file.
const ROLLOUT_VOLUME: u64 = u64::MAX;

impl FileIdentity {
    /// The identity of the session at `path`, read through `file`. A rollout
    /// keeps one for every form and copy of it: `Codex` removes the file it
    /// compresses and writes a new one to append again, and its name is the
    /// session's own. Every other session is its file on disk.
    pub(crate) fn of(path: &Path, file: &SessionFile) -> io::Result<Self> {
        match path.file_name() {
            Some(name) if rollout::is_rollout(path) => {
                let digest = Sha256::digest(name.to_string_lossy().as_bytes());
                let half = |from: usize| {
                    let mut bytes = [0; 8];
                    bytes.copy_from_slice(&digest[from..from + 8]);
                    u64::from_be_bytes(bytes)
                };
                Ok(Self {
                    first: ROLLOUT_VOLUME,
                    second: half(0),
                    high: half(8),
                })
            }
            _ => Self::of_disk(file.disk()),
        }
    }

    fn of_disk(file: &File) -> io::Result<Self> {
        let id = hide_platform::fs::identity::file_id_of(file)?;
        Ok(Self {
            first: id.volume(),
            second: id.index() as u64,
            high: (id.index() >> 64) as u64,
        })
    }

    /// Whether a position kept of the file `saved` still holds in this one:
    /// the same file, or a rollout whose position an earlier release kept
    /// under the identity of its file on disk.
    pub(crate) fn continues(self, saved: Self) -> bool {
        self == saved || (self.first == ROLLOUT_VOLUME && saved.first != ROLLOUT_VOLUME)
    }

    /// The identity as `<volume>:<index>`, the one spelling every reader
    /// compares and keeps (ownership proofs, thread cursors, usage and
    /// Cursor checkpoints).
    pub(crate) fn incarnation(self) -> String {
        let index = (u128::from(self.high) << 64) | u128::from(self.second);
        format!("{}:{index}", self.first)
    }
}

/// [`FileIdentity::continues`] of two [`FileIdentity::incarnation`]s, for a
/// reader that kept one.
pub fn incarnation_continues(saved: &str, current: &str) -> bool {
    let rollout = |incarnation: &str| {
        incarnation
            .split_once(':')
            .is_some_and(|(volume, _)| volume.parse() == Ok(ROLLOUT_VOLUME))
    };
    saved == current || (rollout(current) && !rollout(saved))
}

/// [`FileIdentity::incarnation`] of an open session file.
pub(crate) fn incarnation(path: &Path, file: &SessionFile) -> io::Result<String> {
    Ok(FileIdentity::of(path, file)?.incarnation())
}

/// [`FileIdentity::incarnation`] of a file on disk that is no session's
/// records, such as a database.
pub(crate) fn disk_incarnation(file: &File) -> io::Result<String> {
    Ok(FileIdentity::of_disk(file)?.incarnation())
}
