//! Opening a session file and naming the file that was opened.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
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

    /// The identity of `agent`'s session `file`: the file's own, or, for an
    /// agent that puts a new file in the old one's place with every record
    /// (`Store::replaces_file`), one made of the session's header, the file's
    /// first line. Taken by the filesystem's name, each such append would read
    /// as another session, and every reader would start over.
    pub(crate) fn of_session(
        agent: crate::Agent,
        path: &Path,
        file: &SessionFile,
    ) -> io::Result<Self> {
        let (identity, _) = Self::read_of(agent, path, file, HEADER_LIMIT_BYTES)?;
        identity.ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    /// [`FileIdentity::of_session`] in at most `budget` bytes, and the bytes
    /// it read for it; `None` when the header may go on past them.
    pub(crate) fn read_of(
        agent: crate::Agent,
        path: &Path,
        file: &SessionFile,
        budget: u64,
    ) -> io::Result<(Option<Self>, u64)> {
        if !crate::store::of(agent).replaces_file {
            return Ok((Some(Self::of(path, file)?), 0));
        }
        let limit = budget.min(HEADER_LIMIT_BYTES);
        let (header, read) = first_line(file, limit)?;
        let Some(header) = header else {
            let cut = read == limit && limit < HEADER_LIMIT_BYTES;
            return Ok(((!cut).then(|| Self::of(path, file)).transpose()?, read));
        };
        let digest = Sha256::digest(&header);
        let part = |at: usize| {
            u64::from_be_bytes(
                digest[at..at + 8]
                    .try_into()
                    .expect("eight bytes of the digest"),
            )
        };
        let identity = Self {
            first: part(0),
            second: part(8),
            high: part(16),
        };
        Ok((Some(identity), read))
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

/// [`FileIdentity::incarnation`] of a file on disk that is no session's
/// records, such as a database.
pub(crate) fn disk_incarnation(file: &File) -> io::Result<String> {
    Ok(FileIdentity::of_disk(file)?.incarnation())
}

/// [`FileIdentity::incarnation`] of `agent`'s open session file.
pub(crate) fn session_incarnation(
    agent: crate::Agent,
    path: &Path,
    file: &SessionFile,
) -> io::Result<String> {
    Ok(FileIdentity::of_session(agent, path, file)?.incarnation())
}

/// The whole first line of `file`, `None` when it has none within `limit`
/// bytes, and the bytes read for it. The descriptor stays
/// where it was, since a caller reads on from there.
fn first_line(file: &SessionFile, limit: u64) -> io::Result<(Option<Vec<u8>>, u64)> {
    let mut file = file;
    let at = file.stream_position()?;
    file.seek(SeekFrom::Start(0))?;
    let mut line = Vec::new();
    let mut reader = BufReader::with_capacity(HEADER_BLOCK_BYTES, file.take(limit));
    let read = reader.read_until(b'\n', &mut line);
    let spent = limit - reader.into_inner().limit();
    #[cfg(test)]
    super::window::counted::add(spent);
    file.seek(SeekFrom::Start(at))?;
    read?;
    Ok((line.ends_with(b"\n").then_some(line), spent))
}

/// The first read of a header, a few hundred bytes long.
const HEADER_BLOCK_BYTES: usize = 1024;

/// The longest header a file is known by: gjc's holds an id, a folder and a
/// title. One past it is known by the filesystem's name for it, and so read
/// anew at each record.
const HEADER_LIMIT_BYTES: u64 = 64 * 1024;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Agent;

    /// gjc 0.24.1 replaces its session file with every record, and rewrites
    /// the header only when it writes the whole file anew.
    #[test]
    fn a_session_whose_file_is_replaced_is_known_by_its_header() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let place = |text: &str| {
            let next = root.path().join("next");
            std::fs::write(&next, text).unwrap();
            std::fs::rename(&next, &path).unwrap();
            open(&path).unwrap()
        };
        let first = place("{\"id\":\"a\"}\n");
        let grown = place("{\"id\":\"a\"}\n{\"more\":1}\n");
        let other = place("{\"id\":\"b\"}\n{\"more\":1}\n");
        let of = |agent, file| FileIdentity::of_session(agent, &path, file).unwrap();
        assert_eq!(of(Agent::Gjc, &first), of(Agent::Gjc, &grown));
        assert_ne!(of(Agent::Gjc, &grown), of(Agent::Gjc, &other));
        assert_ne!(of(Agent::Omp, &first), of(Agent::Omp, &grown));
        // A caller goes on reading from where its descriptor stood.
        let mut read = String::new();
        (&grown).read_to_string(&mut read).unwrap();
        assert!(read.starts_with("{\"id\":\"a\"}"));
        // A header is read once, no further than its line's block, and one past
        // the limit is given up on there.
        let read = |agent, file| FileIdentity::read_of(agent, &path, file, u64::MAX).unwrap();
        let spent = |file| read(Agent::Gjc, file).1;
        assert!(spent(&grown) <= HEADER_BLOCK_BYTES as u64);
        let long = place(&format!("{{\"pad\":\"{}\"}}\n", "x".repeat(200_000)));
        assert_eq!(spent(&long), HEADER_LIMIT_BYTES);
        assert_eq!(
            of(Agent::Gjc, &long),
            FileIdentity::of(&path, &long).unwrap()
        );
        assert_eq!(read(Agent::Omp, &long).1, 0);
        // One that may go on past a smaller allowance names nothing, and one
        // that ends there with the file is a header still being written.
        let within = |file, budget| FileIdentity::read_of(Agent::Gjc, &path, file, budget).unwrap();
        assert_eq!(within(&long, 100), (None, 100));
        assert_eq!(within(&grown, 100).0, Some(of(Agent::Gjc, &grown)));
        // A header still being written names no session yet.
        let cut = place("{\"id\":");
        assert_eq!(of(Agent::Gjc, &cut), FileIdentity::of(&path, &cut).unwrap());
    }
}
