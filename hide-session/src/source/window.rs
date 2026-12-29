//! Reading a bounded window of a session file: its tail, a page of whole
//! records before an offset, the whole file under a cap, and the bytes
//! appended since a reader's last position.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::file::{FileIdentity, SessionFile};
use crate::{RescanReason, Result, SessionError};

/// The whole records among a file's last `maximum_bytes`, in one read: the
/// record the window's start cuts and a last record without its newline yet
/// are left out. A record longer than the window leaves the tail empty.
pub fn read_tail(path: &Path, maximum_bytes: u64) -> Result<PageBefore> {
    let mut file =
        super::file::open(path).map_err(|error| SessionError::io("open", path, error))?;
    let length = file
        .metadata()
        .map_err(|error| SessionError::io("stat", path, error))?
        .len();
    let start = length.saturating_sub(maximum_bytes);
    file.seek(SeekFrom::Start(start))
        .map_err(|error| SessionError::io("seek", path, error))?;
    let mut bytes = Vec::new();
    (&mut file)
        .take(length - start)
        .read_to_end(&mut bytes)
        .map_err(|error| SessionError::io("read", path, error))?;
    let first = if start == 0 {
        0
    } else {
        bytes
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(bytes.len(), |newline| newline + 1)
    };
    let last = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(first, |newline| (newline + 1).max(first));
    Ok(PageBefore {
        contents: String::from_utf8_lossy(&bytes[first..last]).into_owned(),
        start_offset: start + first as u64,
        end_offset: start + last as u64,
    })
}

/// The file's first `count` records, each whole within the file's first
/// `maximum_bytes`, without their newlines; the list ends at the first record
/// that is not whole there.
pub fn read_first_records(path: &Path, maximum_bytes: u64, count: usize) -> Result<Vec<String>> {
    let file = super::file::open(path).map_err(|error| SessionError::io("open", path, error))?;
    let head = file
        .head()
        .map_err(|error| SessionError::io("open", path, error))?;
    let mut head = super::frame::Head::new(head.take(maximum_bytes), maximum_bytes as usize);
    let mut records = Vec::new();
    while records.len() < count {
        match head
            .next_record()
            .map_err(|error| SessionError::io("read", path, error))?
        {
            Some(super::frame::HeadRecord::Complete(record)) => {
                records.push(String::from_utf8_lossy(&record).into_owned());
            }
            _ => break,
        }
    }
    Ok(records)
}

/// One page of complete lines read backwards from a line boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageBefore {
    pub contents: String,
    /// Where `contents` begins, and where the next older page ends; 0 is the
    /// start of the file, with nothing older.
    pub start_offset: u64,
    /// Where `contents` ends: the `end` asked for, or after the file's last
    /// newline, so a line still being written is left to the cursor.
    pub end_offset: u64,
}

/// The block a backwards scan for a line start reads at a time.
const SCAN_BLOCK_BYTES: u64 = 64 * 1024;

/// Read the complete lines that end at or before `end`, at most
/// `maximum_bytes` of them, dropping the line the window cuts.
///
/// `end` must be a line boundary: 0, a previous page's `start_offset`, or
/// `None` for the file's last newline. A line longer than the window is
/// passed over by scanning back to its start, without keeping its bytes.
pub fn read_page_before(path: &Path, end: Option<u64>, maximum_bytes: u64) -> Result<PageBefore> {
    let file = super::file::open(path).map_err(|error| SessionError::io("open", path, error))?;
    page_before(&file, path, end, maximum_bytes)
}

/// [`read_page_before`] through a file the caller opened.
pub(crate) fn page_before(
    file: &SessionFile,
    path: &Path,
    end: Option<u64>,
    maximum_bytes: u64,
) -> Result<PageBefore> {
    let length = file
        .metadata()
        .map_err(|error| SessionError::io("stat", path, error))?
        .len();
    let end = match end {
        Some(end) => end.min(length),
        None => line_start_before(file, path, length)?,
    };
    let start = end.saturating_sub(maximum_bytes);
    // One byte before the window, so a line that starts exactly at `start` is
    // known to be whole.
    let read_start = start.saturating_sub(1);
    let bytes = read_at(file, read_start, (end - read_start) as usize)
        .map_err(|error| SessionError::io("read", path, error))?;
    let (start_offset, bytes) = if start == 0 {
        (0, bytes.as_slice())
    } else {
        // The window's last byte ends the newest line; a line starts after an
        // earlier newline or not at all.
        let body = &bytes[..bytes.len().saturating_sub(1)];
        match body.iter().position(|byte| *byte == b'\n') {
            Some(newline) => (read_start + newline as u64 + 1, &bytes[newline + 1..]),
            None => (line_start_before(file, path, start)?, &[][..]),
        }
    };
    Ok(PageBefore {
        contents: String::from_utf8_lossy(bytes).into_owned(),
        start_offset,
        end_offset: end,
    })
}

/// The offset just after the last newline before `end`, or 0.
fn line_start_before(file: &SessionFile, path: &Path, end: u64) -> Result<u64> {
    let mut block_end = end;
    while block_end > 0 {
        let block_start = block_end.saturating_sub(SCAN_BLOCK_BYTES);
        let block = read_at(file, block_start, (block_end - block_start) as usize)
            .map_err(|error| SessionError::io("read", path, error))?;
        if let Some(newline) = block.iter().rposition(|byte| *byte == b'\n') {
            return Ok(block_start + newline as u64 + 1);
        }
        block_end = block_start;
    }
    Ok(0)
}

/// `count` bytes of an open file from `offset`, for a caller that knows the
/// file holds them; a file shorter than that is an error. What a reader's
/// place rests on is read by [`resting_on`] instead.
pub(crate) fn read_at(
    mut file: impl Read + Seek,
    offset: u64,
    count: usize,
) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0; count];
    file.read_exact(&mut bytes)?;
    #[cfg(test)]
    counted::add(count as u64);
    Ok(bytes)
}

/// The `count` bytes of `file` from `from` that a reader's place rests on,
/// and how many were read for them: the one read behind "is this still the
/// file I read, up to my place?", whoever keeps the place (a [`Witness`],
/// usage's own, a turn's offset).
///
/// `None` when the file ends before them. A session's file only grows, so
/// that is another file in the old one's place, or the same one cut short,
/// and never a file that cannot be read: the bytes are read as far as they
/// go without asking the file's length first, so a file that changed after
/// its length was looked at answers the same. An error is the read's own.
pub(crate) fn resting_on(
    mut file: impl Read + Seek,
    from: u64,
    count: u64,
) -> std::io::Result<(Option<Vec<u8>>, u64)> {
    #[cfg(test)]
    meanwhile::run();
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::with_capacity(count as usize);
    let read = file.take(count).read_to_end(&mut bytes);
    let spent = bytes.len() as u64;
    #[cfg(test)]
    counted::add(spent);
    read?;
    Ok(((spent == count).then_some(bytes), spent))
}

/// What a test does to the file right before a place's bytes are read, after
/// whatever its reader looked at first (the file's length, its header).
#[cfg(test)]
pub(crate) mod meanwhile {
    type Change = Box<dyn FnOnce()>;
    thread_local!(static CHANGE: std::cell::RefCell<Option<Change>> = const { std::cell::RefCell::new(None) });

    /// `change` runs once, before this thread's next read of a place's bytes.
    pub(crate) fn before_the_next_read(change: impl FnOnce() + 'static) {
        CHANGE.with(|held| *held.borrow_mut() = Some(Box::new(change)));
    }

    pub(super) fn run() {
        if let Some(change) = CHANGE.with(|held| held.borrow_mut().take()) {
            change();
        }
    }
}

/// What the readers of this thread really read, for a test to hold a step's
/// account of it to.
#[cfg(test)]
pub(crate) mod counted {
    thread_local!(static READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });

    pub(crate) fn add(bytes: u64) {
        READ.with(|read| read.set(read.get() + bytes));
    }

    /// The bytes read since the last call.
    pub(crate) fn taken() -> u64 {
        READ.with(|read| read.replace(0))
    }
}

/// Whether a record starts at `offset`: the file's start, or just after a
/// newline.
pub(crate) fn record_starts_at(file: &SessionFile, offset: u64) -> std::io::Result<bool> {
    Ok(offset == 0 || resting_on(file, offset - 1, 1)?.0.as_deref() == Some(b"\n"))
}

/// What stood right before a reader's place, for an agent that puts a new
/// file in the old one's place with every record (`Store::replaces_file`).
/// Its file is known by its header alone, so the place is held to these bytes
/// too: a file written anew whole under the same header, or cut short, grown
/// again or not, does not have them there. A change of only older bytes is
/// not seen.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Witness {
    /// The place, a byte offset.
    offset: u64,
    /// How long the file was: a session's file only grows.
    length: u64,
    /// SHA-256 of the bytes before the place, in hex.
    digest: String,
}

/// The most bytes a [`Witness`] reads.
pub(crate) const WITNESS_BYTES: u64 = 4 * 1024;

/// What [`Witness::holds`] answers.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    /// The bytes right before the place, when the file is the same as far as
    /// the place: what the reader's next witness is made of. `None` when the
    /// file changed.
    pub(crate) same: Option<Vec<u8>>,
    /// The bytes read to tell, of the reader's allowance.
    pub(crate) read: u64,
}

impl Witness {
    /// The witness of `offset` in `file`, `None` when the file ends before
    /// `offset`: it is not the file the place was found in any more.
    pub(crate) fn at(file: &SessionFile, offset: u64) -> std::io::Result<Option<Self>> {
        let length = file.metadata()?.len();
        let (before, _) = bytes_before(file, offset)?;
        Ok(before.map(|before| Self {
            offset,
            length,
            digest: digest_of(&before),
        }))
    }

    /// Whether `file` is still the file this one saw, as far as `offset`.
    /// Every reader that kept a place in a file known by its header asks it
    /// here and nowhere else: a page of the thread in either direction, and a
    /// step of the conversation.
    ///
    /// A file shorter than the place, or than it was, has changed, whether it
    /// was found so or became so before the bytes were read; only a read that
    /// fails is an error.
    pub(crate) fn holds(&self, file: &SessionFile, offset: u64) -> std::io::Result<Held> {
        let length = file.metadata()?.len();
        if self.offset != offset || length < self.length.max(offset) {
            return Ok(Held::default());
        }
        let (before, read) = bytes_before(file, offset)?;
        Ok(Held {
            same: before.filter(|before| digest_of(before) == self.digest),
            read,
        })
    }

    /// The witness of `offset` that a reader still has from its last step,
    /// when it saw that place: the file is now `length` long.
    pub(crate) fn kept(held: [Option<&Self>; 2], offset: u64, length: u64) -> Option<Self> {
        let held = held
            .into_iter()
            .flatten()
            .find(|one| one.offset == offset)?;
        Some(Self {
            length,
            ..held.clone()
        })
    }

    /// Itself in one word, to go in a cursor another process hands back.
    pub(crate) fn word(&self) -> String {
        format!("{}:{}", self.length, self.digest)
    }

    pub(crate) fn of_word(offset: u64, word: &str) -> Option<Self> {
        let (length, digest) = word.split_once(':')?;
        Some(Self {
            offset,
            length: length.parse().ok()?,
            digest: digest.to_owned(),
        })
    }
}

/// What a [`Witness`] of `offset` sees, and the bytes read for it; `None`
/// when the file ends before `offset` ([`resting_on`]).
fn bytes_before(file: &SessionFile, offset: u64) -> std::io::Result<(Option<Vec<u8>>, u64)> {
    let count = offset.min(WITNESS_BYTES);
    resting_on(file, offset - count, count)
}

fn digest_of(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

/// Read a whole file while enforcing a hard byte cap before and during I/O.
pub fn read_bounded(path: &Path, maximum_bytes: u64) -> Result<String> {
    let file = super::file::open(path).map_err(|error| SessionError::io("open", path, error))?;
    let bytes = read_whole(&file, maximum_bytes)
        .map_err(|error| SessionError::io("read", path, error))?
        .ok_or(SessionError::Capacity {
            resource: "file_bytes",
            limit: maximum_bytes,
        })?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// All of an open file, `None` when it holds more than `maximum_bytes`:
/// its size is checked before reading and the read stops one byte past the
/// cap, so a file that grows meanwhile is refused too.
pub(crate) fn read_whole(
    file: &SessionFile,
    maximum_bytes: u64,
) -> std::io::Result<Option<Vec<u8>>> {
    if file.metadata()?.len() > maximum_bytes {
        return Ok(None);
    }
    let bytes = read_up_to(file, maximum_bytes)?;
    Ok((bytes.len() as u64 <= maximum_bytes).then_some(bytes))
}

/// An open file's bytes from where it stands, at most one past
/// `maximum_bytes`, so a caller tells a file over its cap from one at it
/// without reading more of it.
pub(crate) fn read_up_to(file: impl Read, maximum_bytes: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(maximum_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

impl PageBefore {
    /// The page's records newest first, each without its newline: a tail
    /// read for the latest record of a kind.
    pub fn records_newest_first(&self) -> impl Iterator<Item = &str> {
        self.contents
            .split_inclusive('\n')
            .rev()
            .map(|record| record.trim_end_matches(['\n', '\r']))
    }

    /// The page's records, each with the offset it starts at.
    pub fn records(&self) -> impl Iterator<Item = (u64, &str)> {
        let mut offset = self.start_offset;
        self.contents.split_inclusive('\n').map(move |record| {
            let at = offset;
            offset += record.len() as u64;
            (at, record)
        })
    }
}

/// The bytes appended to a session file since a reader's last position.
pub(crate) struct Appended {
    pub(crate) contents: Vec<u8>,
    /// Where `contents` begins: the reader's position, or 0 when the file is
    /// new to it, replaced or truncated.
    pub(crate) start_offset: u64,
    pub(crate) identity: FileIdentity,
    /// Why the reader starts over from the file's start, if it does.
    pub(crate) rescan_reason: Option<RescanReason>,
    /// Bytes remain past `contents`.
    pub(crate) has_more: bool,
    /// What stands right before `contents`, for a file known by its header
    /// alone: as much as a [`Witness`] sees.
    before: Vec<u8>,
    /// How long the file is.
    pub(crate) length: u64,
}

impl Appended {
    /// The witness of `offset`, a place in `contents`, made of what this read
    /// holds, so a step reads nothing more to leave one.
    pub(crate) fn witness(&self, offset: u64) -> Option<Witness> {
        let within = usize::try_from(offset.checked_sub(self.start_offset)?).ok()?;
        let read = self.contents.get(..within)?;
        let sees = offset.min(WITNESS_BYTES) as usize;
        let older = sees.saturating_sub(read.len());
        let mut bytes = self
            .before
            .get(self.before.len().checked_sub(older)?..)?
            .to_vec();
        bytes.extend_from_slice(&read[read.len() - (sees - older)..]);
        Some(Witness {
            offset,
            length: self.length,
            digest: digest_of(&bytes),
        })
    }
}

/// Where a reader of a session file stands.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    /// The file it reads, `None` before its first read.
    pub(crate) known: Option<FileIdentity>,
    /// The next byte to read.
    pub(crate) offset: u64,
    /// What stood before that byte, for a file known by its header alone;
    /// without one such a file is read anew.
    pub(crate) witness: Option<&'a Witness>,
}

/// Reads at most `budget` bytes of `agent`'s session `file`, what names the
/// file and holds the place included, from the place a
/// reader of it reached; an allowance too small for those two is refused
/// (`Capacity`) with the place left as it was; a file that is not the one it knows, or does not
/// hold what stood before the place (replaced, [`Witness::holds`]), or is
/// shorter than its offset (truncated) is read from its start and says
/// why. Reads through an already-open descriptor, so a path replaced
/// meanwhile cannot race the read.
pub(crate) fn read_appended(
    agent: crate::Agent,
    path: &Path,
    file: &SessionFile,
    place: Place<'_>,
    budget: u64,
    read_bytes: &mut u64,
) -> Result<Appended> {
    let Place {
        known,
        offset,
        witness,
    } = place;
    let mut file = file
        .try_clone()
        .map_err(|e| SessionError::io("clone", path, e))?;
    let length = file
        .metadata()
        .map_err(|e| SessionError::io("stat", path, e))?
        .len();
    let capacity = SessionError::Capacity {
        resource: "session_place_bytes",
        limit: budget,
    };
    let (identity, mut beside) = FileIdentity::read_of(agent, path, &file, budget)
        .map_err(|error| SessionError::io("identity", path, error))?;
    *read_bytes = beside;
    let Some(identity) = identity else {
        return Err(capacity);
    };
    let replaced = crate::store::of(agent).replaces_file;
    let mut before = Vec::new();
    let rescan_reason = match known {
        Some(old) if !identity.continues(old) => Some(RescanReason::Replaced),
        Some(_) if length < offset => Some(RescanReason::Truncated),
        Some(_) if replaced => {
            if beside + offset.min(WITNESS_BYTES) > budget {
                return Err(capacity);
            }
            // A place kept without a witness proves nothing of this file.
            let held = match witness {
                Some(witness) => witness
                    .holds(&file, offset)
                    .map_err(|error| SessionError::io("read", path, error))?,
                None => Held::default(),
            };
            beside += held.read;
            *read_bytes = beside;
            match held.same {
                Some(same) => {
                    before = same;
                    None
                }
                None => Some(RescanReason::Replaced),
            }
        }
        _ => None,
    };
    let start = if known.is_none() || rescan_reason.is_some() {
        0
    } else {
        offset
    };
    file.seek(SeekFrom::Start(start))
        .map_err(|e| SessionError::io("seek", path, e))?;
    let mut contents = Vec::new();
    // What names the file and holds the place is of the same budget.
    let read = file
        .take(budget.saturating_sub(beside))
        .read_to_end(&mut contents);
    // Failed parsing or a partial I/O failure still spent this read's bytes.
    *read_bytes = beside + contents.len() as u64;
    #[cfg(test)]
    counted::add(contents.len() as u64);
    let read = read.map_err(|e| SessionError::io("read", path, e))? as u64;
    // A read that met the file's end says how long the file is, whatever it
    // was when it was looked at: one cut since then has no more to read, and
    // the place left in it is held to the length it has.
    let length = if read < budget.saturating_sub(beside) {
        start + read
    } else {
        length.max(start + read)
    };
    Ok(Appended {
        has_more: start + read < length,
        contents,
        start_offset: start,
        identity,
        rescan_reason,
        before: if start == 0 { Vec::new() } else { before },
        length,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header and records enough that a witness sees its whole 4 KiB.
    fn text() -> String {
        format!("{{\"id\":\"a\"}}\n{}", "{\"record\":1}\n".repeat(600))
    }

    /// A file that ends before a reader's place has changed, whenever it came
    /// to end there: found shorter, or cut after its length was looked at. It
    /// is never a file that cannot be read.
    #[test]
    fn a_file_that_ends_before_a_place_has_changed_whenever_it_came_to() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let text = text();
        let place = text.len() as u64;
        let write = |text: &str| std::fs::write(&path, text).unwrap();
        let open = || super::super::file::open(&path).unwrap();
        write(&text);
        let witness = Witness::at(&open(), place).unwrap().unwrap();
        let held = witness.holds(&open(), place).unwrap();
        assert_eq!(held.read, WITNESS_BYTES);
        assert_eq!(
            held.same.as_deref(),
            Some(&text.as_bytes()[text.len() - WITNESS_BYTES as usize..])
        );

        // Found shorter than it was, past the place or not: nothing is read.
        let cut = &text[..text.len() - 10];
        for shorter in [cut, &text[..20], ""] {
            write(shorter);
            counted::taken();
            assert_eq!(witness.holds(&open(), place).unwrap(), Held::default());
            assert_eq!(counted::taken(), 0, "{} bytes", shorter.len());
        }

        // Cut after its length was looked at: what the read still met is
        // counted, and the answer is the same.
        for shorter in [cut, &text[..20], ""] {
            write(&text);
            let file = open();
            let (at, shorter) = (path.clone(), shorter.to_owned());
            meanwhile::before_the_next_read(move || std::fs::write(at, shorter).unwrap());
            counted::taken();
            let held = witness.holds(&file, place).unwrap();
            assert_eq!(held.same, None);
            assert_eq!(held.read, counted::taken());
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "", "it was cut");

        // A place cannot be made in a file cut under it either.
        write(&text);
        let file = open();
        let at = path.clone();
        meanwhile::before_the_next_read(move || std::fs::write(at, "{\"id\":\"a\"}\n").unwrap());
        assert_eq!(Witness::at(&file, place).unwrap(), None);
        assert!(!record_starts_at(&open(), place).unwrap());
    }

    /// A read that fails is an error still, and tells nothing of the file.
    #[test]
    fn a_read_that_fails_is_an_error_and_a_file_that_ends_is_not() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("the disk failed"))
            }
        }
        impl Seek for Broken {
            fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
                Ok(0)
            }
        }
        assert_eq!(
            resting_on(Broken, 0, 8).unwrap_err().to_string(),
            "the disk failed"
        );
        let mut file = std::io::Cursor::new(b"abc".to_vec());
        assert_eq!(
            resting_on(&mut file, 1, 2).unwrap(),
            (Some(b"bc".to_vec()), 2)
        );
        assert_eq!(resting_on(&mut file, 1, 8).unwrap(), (None, 2));
        assert_eq!(resting_on(&mut file, 9, 2).unwrap(), (None, 0));
    }
}
