//! The calls Hide writes down itself, for an agent whose own records hold no
//! day (Hermes, `super::hermes`): one normalized [`Event`] a line, in files
//! of Hide's own on the machine the agent runs on, which the ledger lists and
//! reads as it does an agent's session files.
//!
//! The files are the account's and not one daemon's: two accounts of the
//! agent, two installations of Hide and a retried hook may all write, and the
//! ledger keeps a call once by its key.
//!
//! So a line outlives the build that wrote it, and builds of two versions
//! write into one file. What a line says never changes: a later build may add
//! a field every older line reads without, and neither takes one away, gives
//! it another meaning, nor makes a call's key another way
//! (`super::hermes::event`), or a call two builds were told would count twice.

use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hide_platform::fs::lock::{Mode, Waited, lock_file};
use hide_platform::fs::private;

use super::records::{bounded, required};
use super::{Calls, Event};
use crate::Agent;

/// Where the files are, below the home (`hide_kit::layout::usage_calls`).
const FOLDER: [&str; 2] = [".hide", "usage"];
/// How many whole days a file stays: as long as the ledger takes a call.
const KEPT_DAYS: u64 = 45;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const LOCK_WITHIN: Duration = Duration::from_secs(1);

/// What the files may take: past `file` bytes a day goes on in another file,
/// and past `total` the oldest file goes, read or not.
struct Limits {
    file: u64,
    total: u64,
}

const LIMITS: Limits = Limits {
    file: 4 * 1024 * 1024,
    total: 64 * 1024 * 1024,
};

/// The folder of `agent`'s files under `home`.
pub fn folder(home: &Path, agent: Agent) -> PathBuf {
    home.join(FOLDER[0]).join(FOLDER[1]).join(agent.as_str())
}

/// Writes `events` down, whole or, on an error, to be written again. Answers
/// how many files the size limit dropped before their days were over: a call
/// in them the ledger had not read is lost.
pub fn keep(home: &Path, agent: Agent, events: &[Event], now_ms: u64) -> io::Result<usize> {
    keep_within(&folder(home, agent), events, now_ms, &LIMITS)
}

/// `<days since 1970>-<number>.jsonl`, in that order.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Day {
    day: u64,
    number: u64,
}

impl Day {
    fn of(name: &str) -> Option<Self> {
        let (day, number) = name.strip_suffix(".jsonl")?.split_once('-')?;
        Some(Self {
            day: day.parse().ok()?,
            number: number.parse().ok()?,
        })
    }

    fn name(&self) -> String {
        format!("{}-{}.jsonl", self.day, self.number)
    }
}

/// The files kept, oldest first, each with its size.
fn files(folder: &Path) -> io::Result<Vec<(Day, u64)>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if let Some(day) = entry.file_name().to_str().and_then(Day::of) {
            files.push((day, entry.metadata()?.len()));
        }
    }
    files.sort_unstable();
    Ok(files)
}

fn keep_within(folder: &Path, events: &[Event], now_ms: u64, limits: &Limits) -> io::Result<usize> {
    if events.is_empty() {
        return Ok(0);
    }
    let mut lines = Vec::new();
    for event in events {
        serde_json::to_writer(&mut lines, event)?;
        lines.push(b'\n');
    }
    private::own_dir(folder)?;
    let lock = private::open_own_file(&folder.join("lock"), true)?;
    let Waited::Locked(_lock) = lock_file(lock, Mode::Exclusive, LOCK_WITHIN, &|| false)? else {
        return Err(io::ErrorKind::TimedOut.into());
    };
    let files = files(folder)?;
    let today = now_ms / DAY_MS;
    let added = lines.len() as u64;
    let number = files
        .iter()
        .rfind(|(file, _)| file.day == today)
        .map_or(0, |(file, size)| {
            file.number + u64::from(size + added > limits.file)
        });
    let current = Day { day: today, number };
    let mut total = files.iter().map(|(_, size)| size).sum::<u64>() + added;
    let mut early = 0;
    for (file, size) in files.iter().filter(|(file, _)| *file != current) {
        let over = file.day + KEPT_DAYS < today;
        // One that cannot go now stays, tried again at the next write, and
        // the next oldest makes the room.
        if (over || total > limits.total) && fs::remove_file(folder.join(file.name())).is_ok() {
            total -= size;
            early += usize::from(!over);
        }
    }
    if total > limits.total {
        return Err(io::ErrorKind::StorageFull.into());
    }
    let mut file = private::open_own_file(&folder.join(current.name()), true)?;
    // A write that was cut off left part of a line, which its writer writes
    // again: what follows starts on a line of its own.
    if file.seek(SeekFrom::End(0))? > 0 {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            lines.insert(0, b'\n');
        }
    }
    file.write_all(&lines)?;
    Ok(early)
}

/// The calls of a file Hide wrote down.
pub(crate) fn begin() -> Calls {
    Calls {
        read_bytes: 0,
        counted_elsewhere: false,
        parse: Box::new(|record, _| parse(record).map(|event| vec![event])),
    }
}

/// A line as its writer left it. A line that says less than a call must is
/// skipped alone rather than failing the file it stands in.
fn parse(bytes: &[u8]) -> Result<Event, &'static str> {
    let mut event: Event = serde_json::from_slice(bytes).map_err(|_| "record_invalid")?;
    if event.key.len() != 64 || !event.key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("identity_missing");
    }
    required(Some(event.session.clone()), 128)?;
    required(Some(event.model.clone()), 128)?;
    bounded(event.cwd.clone(), 4096)?;
    bounded(event.provider.clone(), 128)?;
    event.tokens = event.tokens.consistent()?;
    Ok(event)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Tokens;

    fn call(number: usize) -> Event {
        Event {
            key: format!("{number:064x}"),
            at_ms: 0,
            model: "model".into(),
            tokens: Tokens::default(),
            recorded_cost_micro_usd: None,
            session: "session".into(),
            cwd: None,
            provider: None,
            incomplete: false,
        }
    }

    fn numbers(folder: &Path) -> Vec<(u64, u64)> {
        let files = files(folder).unwrap();
        files.iter().map(|(f, _)| (f.day, f.number)).collect()
    }

    #[test]
    fn the_files_stay_under_their_size_and_say_when_a_day_left_early() {
        let home = tempfile::tempdir().unwrap();
        let folder = folder(home.path(), Agent::Hermes);
        let line = serde_json::to_vec(&call(0)).unwrap().len() as u64 + 1;
        // Two calls a file and three files in all.
        let limits = Limits {
            file: 2 * line,
            total: 6 * line,
        };
        let keep =
            |number, day| keep_within(&folder, &[call(number)], day * DAY_MS + 1, &limits).unwrap();
        assert_eq!([keep(0, 100), keep(1, 100), keep(2, 100)], [0, 0, 0]);
        assert_eq!(numbers(&folder), [(100, 0), (100, 1)]);
        assert_eq!([keep(3, 101), keep(4, 101), keep(5, 102)], [0, 0, 0]);
        // The seventh call takes the oldest file with it, before its days
        // were over.
        assert_eq!(keep(6, 102), 1);
        assert_eq!(numbers(&folder), [(100, 1), (101, 0), (102, 0)]);
        // A file whose days are over leaves without a word: 45 whole days
        // after its own are kept.
        assert_eq!(keep(7, 101 + KEPT_DAYS), 0);
        assert_eq!(numbers(&folder), [(101, 0), (102, 0), (146, 0)]);
        // A clock set back finds its own day again and makes no file for
        // every call.
        assert_eq!([keep(8, 103), keep(9, 103)], [0, 1]);
        assert_eq!(numbers(&folder), [(102, 0), (103, 0), (146, 0)]);
        let kept: u64 = files(&folder).unwrap().iter().map(|(_, size)| size).sum();
        assert!(kept <= limits.total);
    }

    #[test]
    fn a_file_that_cannot_go_holds_up_no_write_and_the_limit_stands() {
        let home = tempfile::tempdir().unwrap();
        let folder = folder(home.path(), Agent::Hermes);
        let line = serde_json::to_vec(&call(0)).unwrap().len() as u64 + 1;
        // A folder at a file's name is removed as no file is, on any system.
        fs::create_dir_all(folder.join("1-0.jsonl")).unwrap();
        let stuck = files(&folder).unwrap()[0].1;
        let limits = Limits {
            file: line,
            total: 2 * line + stuck,
        };
        let keep = |number| keep_within(&folder, &[call(number)], 100 * DAY_MS, &limits);
        assert_eq!([0, 1, 2].map(|number| keep(number).unwrap()), [0, 0, 1]);
        assert_eq!(numbers(&folder), [(1, 0), (100, 1), (100, 2)]);
        let none = Limits {
            file: line,
            total: line - 1,
        };
        let refused = keep_within(&folder, &[call(3)], 100 * DAY_MS, &none).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::StorageFull);
    }

    #[test]
    fn a_line_cut_off_in_its_writing_costs_no_other_line() {
        let home = tempfile::tempdir().unwrap();
        let folder = folder(home.path(), Agent::Hermes);
        keep_within(&folder, &[call(1)], 1, &LIMITS).unwrap();
        let file = folder.join("0-0.jsonl");
        let mut torn = fs::read(&file).unwrap();
        torn.extend_from_slice(&serde_json::to_vec(&call(2)).unwrap()[..40]);
        fs::write(&file, torn).unwrap();
        keep_within(&folder, &[call(2), call(3)], 1, &LIMITS).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        let read: Vec<_> = text
            .lines()
            .filter_map(|l| parse(l.as_bytes()).ok())
            .collect();
        assert_eq!(read, [call(1), call(2), call(3)]);
        assert_eq!(text.lines().count(), 4);
    }

    /// A line of the first build that wrote one, and one of a later build
    /// that says more: a file two builds write reads alike.
    #[test]
    fn a_line_of_another_build_reads_the_same() {
        let first = r#"{"key":"KEY","at_ms":1798325848842,"model":"m","tokens":{"input":801,"output":51,"cache_read":200,"cache_write":0,"cache_write_1h":0,"reasoning":10},"recorded_cost_micro_usd":null,"session":"s","cwd":"/work/app","provider":"custom","incomplete":true}"#
            .replace("KEY", &"a".repeat(64));
        let later = first.replacen('{', r#"{"added":{"later":1},"#, 1);
        let mut call = call(0);
        call.key = "a".repeat(64);
        call.at_ms = 1_798_325_848_842;
        call.model = "m".into();
        call.tokens = Tokens {
            input: 801,
            output: 51,
            cache_read: 200,
            reasoning: Some(10),
            ..Tokens::default()
        };
        call.session = "s".into();
        call.cwd = Some("/work/app".into());
        call.provider = Some("custom".into());
        call.incomplete = true;
        assert_eq!(parse(first.as_bytes()), Ok(call.clone()));
        assert_eq!(parse(later.as_bytes()), Ok(call.clone()));
        assert_eq!(serde_json::to_string(&call).unwrap(), first);
    }

    /// The longest line the fields' own limits allow is far inside the 256
    /// KiB a step reads a record in.
    #[test]
    fn the_longest_line_is_read_whole() {
        let mut long = call(1);
        long.session = "s".repeat(128);
        long.model = "m".repeat(128);
        long.provider = Some("p".repeat(128));
        long.cwd = Some("\\".repeat(4096));
        let line = serde_json::to_vec(&long).unwrap();
        assert!(line.len() < 16 * 1024);
        assert_eq!(parse(&line), Ok(long));
    }
}
