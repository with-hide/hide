//! Opening a session file and naming the file that was opened.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use sha2::{Digest, Sha256};

/// Opens a session file for reading without waiting on it: a pipe or a
/// device named where a session file should be is refused at once instead of
/// blocking the reader, and so is a folder.
pub(crate) fn open(path: &Path) -> io::Result<File> {
    open_with_links(path, true)
}

/// [`open`] that also refuses a link at `path` itself, for a reader whose
/// path was proven inside a session folder and must open that very file.
pub(crate) fn open_nofollow(path: &Path) -> io::Result<File> {
    open_with_links(path, false)
}

fn open_with_links(path: &Path, follow: bool) -> io::Result<File> {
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

impl FileIdentity {
    pub(crate) fn of(file: &File) -> io::Result<Self> {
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
    pub(crate) fn of_session(agent: crate::Agent, file: &File) -> io::Result<Self> {
        let (identity, _) = Self::read_of(agent, file, HEADER_LIMIT_BYTES)?;
        identity.ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    /// [`FileIdentity::of_session`] in at most `budget` bytes, and the bytes
    /// it read for it; `None` when the header may go on past them.
    pub(crate) fn read_of(
        agent: crate::Agent,
        file: &File,
        budget: u64,
    ) -> io::Result<(Option<Self>, u64)> {
        if !crate::store::of(agent).replaces_file {
            return Ok((Some(Self::of(file)?), 0));
        }
        let limit = budget.min(HEADER_LIMIT_BYTES);
        let (header, read) = first_line(file, limit)?;
        let Some(header) = header else {
            let cut = read == limit && limit < HEADER_LIMIT_BYTES;
            return Ok(((!cut).then(|| Self::of(file)).transpose()?, read));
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

    /// The identity as `<volume>:<index>`, the one spelling every reader
    /// compares and keeps (ownership proofs, thread cursors, usage and
    /// Cursor checkpoints).
    pub(crate) fn incarnation(self) -> String {
        let index = (u128::from(self.high) << 64) | u128::from(self.second);
        format!("{}:{index}", self.first)
    }
}

/// [`FileIdentity::incarnation`] of an open file.
pub(crate) fn incarnation(file: &File) -> io::Result<String> {
    Ok(FileIdentity::of(file)?.incarnation())
}

/// [`FileIdentity::incarnation`] of `agent`'s open session file.
pub(crate) fn session_incarnation(agent: crate::Agent, file: &File) -> io::Result<String> {
    Ok(FileIdentity::of_session(agent, file)?.incarnation())
}

/// The whole first line of `file`, `None` when it has none within `limit`
/// bytes, and the bytes read for it. The descriptor stays
/// where it was, since a caller reads on from there.
fn first_line(file: &File, limit: u64) -> io::Result<(Option<Vec<u8>>, u64)> {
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
            File::open(&path).unwrap()
        };
        let first = place("{\"id\":\"a\"}\n");
        let grown = place("{\"id\":\"a\"}\n{\"more\":1}\n");
        let other = place("{\"id\":\"b\"}\n{\"more\":1}\n");
        let of = |agent, file| FileIdentity::of_session(agent, file).unwrap();
        assert_eq!(of(Agent::Gjc, &first), of(Agent::Gjc, &grown));
        assert_ne!(of(Agent::Gjc, &grown), of(Agent::Gjc, &other));
        assert_ne!(of(Agent::Omp, &first), of(Agent::Omp, &grown));
        // A caller goes on reading from where its descriptor stood.
        let mut read = String::new();
        (&grown).read_to_string(&mut read).unwrap();
        assert!(read.starts_with("{\"id\":\"a\"}"));
        // A header is read once, no further than its line's block, and one past
        // the limit is given up on there.
        let read = |agent, file| FileIdentity::read_of(agent, file, u64::MAX).unwrap();
        let spent = |file| read(Agent::Gjc, file).1;
        assert!(spent(&grown) <= HEADER_BLOCK_BYTES as u64);
        let long = place(&format!("{{\"pad\":\"{}\"}}\n", "x".repeat(200_000)));
        assert_eq!(spent(&long), HEADER_LIMIT_BYTES);
        assert_eq!(of(Agent::Gjc, &long), FileIdentity::of(&long).unwrap());
        assert_eq!(read(Agent::Omp, &long).1, 0);
        // One that may go on past a smaller allowance names nothing, and one
        // that ends there with the file is a header still being written.
        let within = |file, budget| FileIdentity::read_of(Agent::Gjc, file, budget).unwrap();
        assert_eq!(within(&long, 100), (None, 100));
        assert_eq!(within(&grown, 100).0, Some(of(Agent::Gjc, &grown)));
        // A header still being written names no session yet.
        let cut = place("{\"id\":");
        assert_eq!(of(Agent::Gjc, &cut), FileIdentity::of(&cut).unwrap());
    }
}
