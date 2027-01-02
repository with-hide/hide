//! One bot's threads by when each last moved, newest first, and the words a
//! person finds one by (`desk_thread_call` `threads`; bot contract B17, B20):
//! 개요's `모든 스레드` and `외부 대화`. What the threads' lines say is judged
//! under the lock; a thread's own record is read after it, on the caller's
//! thread ([`ThreadsRead::run`]), a bounded number of files at a time.

mod search;

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use super::{opened_in, passes_filter};
use crate::agent_state::phone::pathless;
use crate::desk::thread_store::{ThreadBody, ThreadLine, Within, read_body_within};
use crate::handle::FindThreads;
use crate::model::{
    DESK_FIND_CHARS, DESK_FOUND_CHARS, DESK_SEARCH_CHARS, DESK_THREAD_ROWS, DeskItem, DeskNotice,
    DeskThreadHit, DeskThreadRow, DeskThreadSpot, DeskThreadsPage, DeskThreadsPlace,
    DeskThreadsRead, DeskThreadsSearch,
};
use crate::runtime::Runtime;
use crate::runtime::desk::threads::{Facts, shown_title};

/// The record files one find reads at most before it answers with where to
/// go on: a thread's own and each older part of it. A thousand threads are
/// twenty-one answers, each short enough that words typed on meanwhile leave
/// little behind them.
const FIND_FILES: usize = 48;
/// The bytes one find takes in at most before it answers, read from disk or
/// looked through in memory: a read is held to what is left of them. The
/// first of an answer is held to a file's own cap alone, 8 MiB, so every
/// answer moves on.
const FIND_BYTES: u64 = 16 * 1024 * 1024;
/// The lists whose last turn is kept at most, the longest quiet leaving
/// first: more than every window and phone of one machine shows at a time.
const FIND_LISTS: usize = 64;
/// The characters kept before the words in a found line too long for a row.
const FOUND_BEFORE: usize = 24;
/// What a find answers once its list wants it no more; no window draws it.
const STOPPED: &str = "desk_threads_stopped";

/// The last turn of each list that asked (`DeskThreadsSearch`): a list
/// reads one thing at a time, and what it wants no more stops before its
/// next file. The find itself holds the flag, so an ended one leaves its
/// turn alone, which keeps a call that comes late from reading for nobody.
#[derive(Default)]
pub(in crate::runtime::desk) struct Finds(VecDeque<ListTurn>);

struct ListTurn {
    list: String,
    turn: u64,
    ended: bool,
    find: Weak<AtomicBool>,
}

impl Finds {
    /// The flag of a find `search` starts, in place of the one its list
    /// still has; stopped from the start when its turn is over.
    fn begin(&mut self, search: Option<&DeskThreadsSearch>) -> Arc<AtomicBool> {
        let stopped = Arc::new(AtomicBool::new(false));
        let Some(search) = search else {
            return stopped;
        };
        let held = self.take(&search.list);
        let over = held.as_ref().is_some_and(|held| {
            held.turn > search.turn || (held.turn == search.turn && held.ended)
        });
        if over {
            stopped.store(true, Ordering::SeqCst);
            self.0.extend(held);
            return stopped;
        }
        if let Some(held) = held {
            held.stop();
        }
        self.keep(ListTurn {
            list: search.list.clone(),
            turn: search.turn,
            ended: false,
            find: Arc::downgrade(&stopped),
        });
        stopped
    }

    /// Ends turn `search` of its list, and no later one.
    pub(super) fn stop(&mut self, search: &DeskThreadsSearch) {
        let held = self.take(&search.list);
        if let Some(held) = held {
            if held.turn > search.turn {
                self.0.push_back(held);
                return;
            }
            held.stop();
        }
        self.keep(ListTurn {
            list: search.list.clone(),
            turn: search.turn,
            ended: true,
            find: Weak::new(),
        });
    }

    fn take(&mut self, list: &str) -> Option<ListTurn> {
        let at = self.0.iter().position(|held| held.list == list)?;
        self.0.remove(at)
    }

    fn keep(&mut self, turn: ListTurn) {
        self.0.push_back(turn);
        while self.0.len() > FIND_LISTS {
            if let Some(quiet) = self.0.pop_front() {
                quiet.stop();
            }
        }
    }
}

impl ListTurn {
    fn stop(&self) {
        if let Some(find) = self.find.upgrade() {
            find.store(true, Ordering::SeqCst);
        }
    }
}

/// A page decided under the lock, its threads' records still to be read.
struct ThreadsRead {
    /// Newest first.
    threads: Vec<Thread>,
    /// A thread stands past the last of `threads`.
    more: bool,
    /// How many threads the read takes, none for a find.
    total: Option<u32>,
    rev: u64,
    needle: String,
    dir: Option<PathBuf>,
    stopped: Arc<AtomicBool>,
}

struct Thread {
    row: DeskThreadRow,
    spot: DeskThreadSpot,
    found: Found,
}

/// What a thread's line says of the words.
enum Found {
    /// It is listed, with the line the words stand in when that is neither
    /// its title nor its number.
    Listed(Option<DeskThreadHit>),
    /// Its record says: the one memory holds, else its file, from part
    /// `part` back when a page ended inside it.
    Record {
        held: Option<Box<ThreadBody>>,
        part: Option<u64>,
    },
}

impl Runtime {
    /// Reads what `read` asks for as far as the threads' lines say, and
    /// answers the read of the records that say the rest.
    pub(crate) fn desk_threads_read(
        &mut self,
        read: &DeskThreadsRead,
    ) -> Result<FindThreads, String> {
        if self.desk.worker.is_none() {
            return Err("desk_unavailable".into());
        }
        if read
            .search
            .as_ref()
            .is_some_and(|search| search.list.chars().count() > DESK_SEARCH_CHARS)
        {
            return Err("invalid_request".into());
        }
        let bot = self.desk.bots.live(Some(&read.bot))?.id.clone();
        let stopped = self.desk.threads.finds.begin(read.search.as_ref());
        let needle: String = read
            .find
            .as_deref()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(DESK_FIND_CHARS)
            .collect::<String>()
            .to_lowercase();
        let order = |line: &ThreadLine| (line.last_at_ms, line.number);
        let place = |spot: DeskThreadSpot| (spot.at_unix_ms, spot.thread);
        let section = self.snapshot.desk_threads.as_deref();
        let unread: Option<HashSet<u64>> = read.unread.then(|| {
            section.map_or_else(HashSet::new, |section| {
                section.reads.iter().copied().collect()
            })
        });
        // The threads that go on: in 내 차례, 읽을 것 or 작업 중.
        let ongoing: Option<(bool, HashSet<u64>)> = read.ongoing.map(|wanted| {
            let going = section.map_or_else(HashSet::new, |section| {
                [&section.asking, &section.reads, &section.active]
                    .into_iter()
                    .flatten()
                    .copied()
                    .collect()
            });
            (wanted, going)
        });
        let opened = read.opened.as_ref();
        // A thread a live automation still wakes rests between its runs and
        // is not over (round-3, scenarios 정한 것 28, 41): one an automation
        // opened leaves 끝남 to `자동화가`; a work thread a bot's follow-up
        // wakes was opened in the room, so it stands in 진행 중 with its
        // next time, the work it was given not done.
        let automated = self.automation_threads();
        let by_automation = |line: &ThreadLine| line.opener.automation().is_some();
        let followed = |line: &ThreadLine| automated.contains(&line.number) && !by_automation(line);
        let resting = read.ongoing == Some(false)
            && !matches!(opened, Some(crate::model::DeskThreadsOpened::Automation));
        let mut lines: Vec<&ThreadLine> = self
            .desk
            .threads
            .listed()
            // The hotkey's conversations stand in the 스레드 tab with what
            // else came from outside; the room's own never does.
            .filter(|line| {
                !line.lasting()
                    || (read.place == DeskThreadsPlace::All
                        && line.source == Some(crate::model::DeskThreadSource::Hotkey))
            })
            .filter(|line| match read.place {
                DeskThreadsPlace::Room => line.source.is_none(),
                DeskThreadsPlace::Outside => line.source.is_some(),
                DeskThreadsPlace::All => true,
            })
            .filter(|line| opened_in(line, opened))
            .filter(|line| self.desk.bots.owner(line.bot.as_deref()) == bot)
            .filter(|line| passes_filter(line, read.filter.as_ref()))
            .filter(|line| {
                unread
                    .as_ref()
                    .is_none_or(|unread| unread.contains(&line.number))
            })
            .filter(|line| {
                ongoing.as_ref().is_none_or(|(wanted, going)| {
                    (going.contains(&line.number) || followed(line)) == *wanted
                })
            })
            .filter(|line| !resting || !(automated.contains(&line.number) && by_automation(line)))
            .collect();
        let total = needle
            .is_empty()
            .then(|| u32::try_from(lines.len()).unwrap_or(u32::MAX));
        lines.sort_unstable_by_key(|line| std::cmp::Reverse(order(line)));
        let spot = |line: &ThreadLine| DeskThreadSpot {
            at_unix_ms: line.last_at_ms,
            thread: line.number,
            part: None,
        };
        lines.retain(|line| {
            read.since
                .is_none_or(|since| self.desk.threads.rev(line.number) > since)
                && read.from.is_none_or(|from| {
                    order(line) < place(from) || (from.part.is_some() && order(line) == place(from))
                })
        });
        // A list that only catches up most often finds nothing has moved.
        let facts = if lines.is_empty() {
            Default::default()
        } else {
            self.desk_all_thread_facts()
        };
        let none = Facts::default();
        let ai = self.agent_summary();
        let mut threads = Vec::new();
        let (mut listed, mut records) = (0, 0);
        let mut more = false;
        for line in lines {
            if listed == DESK_THREAD_ROWS || records == FIND_FILES {
                more = true;
                break;
            }
            let part = read
                .from
                .filter(|from| from.thread == line.number)
                .and_then(|from| from.part);
            let on_line = if part.is_some() {
                None
            } else {
                line_found(line, &shown_title(line, ai), &needle)
            };
            let found = match on_line {
                Some(hit) => {
                    listed += 1;
                    Found::Listed(hit)
                }
                None => {
                    records += 1;
                    Found::Record {
                        held: self.desk.threads.body(line.number).cloned().map(Box::new),
                        part,
                    }
                }
            };
            threads.push(Thread {
                row: self.desk_thread_row_of(line, facts.get(&line.number).unwrap_or(&none)),
                spot: spot(line),
                found,
            });
        }
        let page = ThreadsRead {
            threads,
            more,
            total,
            rev: self.desk.threads.last_rev(),
            needle,
            dir: self.desk.threads.dir(),
            stopped,
        };
        Ok(Box::new(move || page.run()))
    }
}

impl ThreadsRead {
    /// Reads the records the lines could not answer for and makes the page.
    /// Blocks on the disk, so never on the owner thread.
    fn run(self) -> Result<DeskThreadsPage, String> {
        let dir = self.dir.as_deref();
        let mut page = DeskThreadsPage {
            rev: self.rev,
            total: self.total,
            ..DeskThreadsPage::default()
        };
        let mut budget = Budget::default();
        let mut done: Option<DeskThreadSpot> = None;
        for thread in self.threads {
            let number = thread.spot.thread;
            if page.rows.len() == DESK_THREAD_ROWS {
                page.next = done;
                return Ok(page);
            }
            let hit = match thread.found {
                Found::Listed(hit) => Some(hit),
                Found::Record { held, part } => {
                    if self.stopped.load(Ordering::SeqCst) {
                        return Err(STOPPED.into());
                    }
                    let mut whole = true;
                    let mut hit = None;
                    let walked = Record { number, held }.walk(
                        Scan {
                            dir,
                            needle: &self.needle,
                            stopped: &self.stopped,
                            budget: &mut budget,
                            whole: &mut whole,
                        },
                        Start::Window(part),
                        |found, _| {
                            hit = Some(DeskThreadHit {
                                thread: number,
                                item: Some(found.item),
                                text: found.text,
                            });
                            false
                        },
                    )?;
                    if !whole {
                        page.unreadable.push(number);
                    }
                    match walked {
                        Walked::Full => {
                            page.next = done;
                            return Ok(page);
                        }
                        Walked::Nothing => None,
                        Walked::Found => Some(hit),
                        Walked::Until(part) => {
                            page.next = Some(DeskThreadSpot {
                                part: Some(part),
                                ..thread.spot
                            });
                            return Ok(page);
                        }
                    }
                }
            };
            if let Some(hit) = hit {
                page.rows.push(thread.row);
                page.hits.extend(hit);
            }
            done = Some(thread.spot);
        }
        page.next = done.filter(|_| self.more);
        Ok(page)
    }
}

#[derive(Default)]
struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    /// The bytes the next read may take: any a file can hold for the first,
    /// none once the files or the bytes are used up.
    fn left(&self) -> Option<u64> {
        if self.files == 0 {
            return Some(u64::MAX);
        }
        let left = FIND_BYTES.saturating_sub(self.bytes);
        (self.files < FIND_FILES && left > 0).then_some(left)
    }

    fn charge(&mut self, bytes: u64) {
        self.files += 1;
        self.bytes = self.bytes.saturating_add(bytes);
    }
}

/// Thread `number`'s record from its file, unless it takes more than
/// `allowed`. One that is gone or cannot be read is said in the log and in
/// the page: the rest of the list is still found.
fn read_file(dir: Option<&Path>, number: u64, allowed: u64) -> Within<ThreadBody> {
    let read = dir.map_or(Within::Missing, |dir| {
        read_body_within(dir, number, allowed)
    });
    let reason = match &read {
        Within::Missing => "no file",
        Within::Failed { reason, .. } => reason,
        Within::Over | Within::Read { .. } => return read,
    };
    crate::diagnostic!(serde_json::json!({
        "component": "desk", "kind": "desk.threads_find_unread",
        "thread": number, "reason": reason,
    }));
    read
}

/// What a thread's line says of `needle`, without its record: none when only
/// the record can say. With no words every thread is listed.
fn line_found(line: &ThreadLine, title: &str, needle: &str) -> Option<Option<DeskThreadHit>> {
    if needle.is_empty()
        || pathless(title).to_lowercase().contains(needle)
        || numbered(line.number, needle)
    {
        return Some(None);
    }
    let hit = |item, text| {
        Some(DeskThreadHit {
            thread: line.number,
            item,
            text,
        })
    };
    if let Some(text) = found_line(&line.text, needle) {
        return Some(hit(line.head_item, text));
    }
    line.summary()
        .and_then(|summary| found_line(summary, needle))
        .map(|text| hit(line.last_reply, text))
}

/// Whether `needle` is how number `number` starts, as `#12` or `12`.
fn numbered(number: u64, needle: &str) -> bool {
    let digits = needle.strip_prefix('#').unwrap_or(needle);
    !digits.is_empty() && number.to_string().starts_with(digits)
}

/// The next part to visit (zero is the head) and, inside it, the next
/// matching message. An item identifies a place even if the tail grows.
#[derive(Clone, Copy, Default)]
struct Position {
    part: Option<u64>,
    item: Option<u64>,
}

enum Start {
    Window(Option<u64>),
    Search(Position),
}

#[derive(serde::Serialize)]
struct Match {
    thread: u64,
    item: u64,
    at_unix_ms: u64,
    text: String,
}

struct Record {
    number: u64,
    held: Option<Box<ThreadBody>>,
}

struct Scan<'a> {
    dir: Option<&'a Path>,
    needle: &'a str,
    stopped: &'a AtomicBool,
    budget: &'a mut Budget,
    whole: &'a mut bool,
}

impl Record {
    fn walk(
        self,
        scan: Scan<'_>,
        from: Start,
        visit: impl FnMut(Match, Position) -> bool,
    ) -> Result<Walked, String> {
        let Scan {
            dir,
            needle,
            stopped,
            budget,
            whole,
        } = scan;
        let Some(allowed) = budget.left() else {
            return Ok(Walked::Full);
        };
        let paid = self.held.is_none();
        let body = match self.held {
            Some(body) => body,
            None => match read_file(dir, self.number, allowed) {
                Within::Over => return Ok(Walked::Full),
                Within::Read { value, bytes } => {
                    budget.charge(bytes);
                    Box::new(value)
                }
                failed => {
                    budget.charge(match failed {
                        Within::Failed { bytes, .. } => bytes,
                        _ => 0,
                    });
                    *whole = false;
                    return Ok(Walked::Nothing);
                }
            },
        };
        Walk {
            body: &body,
            paid,
            dir,
            needle,
            stopped,
            whole,
        }
        .back(from, budget, visit)
    }
}

enum Walked {
    Full,
    Found,
    Nothing,
    /// The budget ran out before this part was read.
    Until(u64),
}

/// One thread's record searched from its newest message back.
struct Walk<'a> {
    body: &'a ThreadBody,
    /// The record was read for this find, so its newest part costs no more.
    paid: bool,
    dir: Option<&'a Path>,
    needle: &'a str,
    stopped: &'a AtomicBool,
    /// Turned off by a part that could not be read.
    whole: &'a mut bool,
}

impl Walk<'_> {
    /// Visit matching posts and replies in reverse placement order.
    /// A window stops at one. A search can resume at a specific post.
    fn back(
        self,
        start: Start,
        budget: &mut Budget,
        mut visit: impl FnMut(Match, Position) -> bool,
    ) -> Result<Walked, String> {
        let Self { body, needle, .. } = self;
        let hit = |item, at_unix_ms, text| Match {
            thread: body.number,
            item,
            at_unix_ms,
            text,
        };
        let newest = body.conversation.archive.parts + 1;
        let (from, resume) = match start {
            Start::Window(part) => (part.map(|n| n.min(newest)), None),
            Start::Search(position) => (position.part, position.item),
        };
        let first = from.unwrap_or(newest);
        if first > newest {
            return Err(search::BAD_CURSOR.into());
        }
        for number in (1..=first).rev() {
            if self.stopped.load(Ordering::SeqCst) {
                return Err(STOPPED.into());
            }
            let paid = self.paid && number == newest;
            // The part a page goes on from is read whatever is left, so
            // each page moves on.
            let allowed = if paid || (from.is_some() && number == first) {
                u64::MAX
            } else {
                match budget.left() {
                    Some(left) => left,
                    None => return Ok(Walked::Until(number)),
                }
            };
            let part = match body.history_part_within(self.dir, number, allowed) {
                Within::Over => return Ok(Walked::Until(number)),
                Within::Read { value, bytes } => {
                    if !paid {
                        budget.charge(bytes);
                    }
                    value
                }
                Within::Failed { bytes, .. } => {
                    budget.charge(bytes);
                    *self.whole = false;
                    continue;
                }
                Within::Missing => {
                    budget.charge(0);
                    *self.whole = false;
                    continue;
                }
            };
            let end = if number == first
                && let Some(id) = resume
            {
                let at = part
                    .iter()
                    .rposition(|item| item.id() == id)
                    .ok_or(search::BAD_CURSOR)?;
                at + 1
            } else {
                part.len()
            };
            for item in part[..end].iter().rev() {
                let (text, time) = match item {
                    // Its thread, searched too, holds the same words.
                    item if item.called_answer() => continue,
                    DeskItem::User { text, at_ms, .. } | DeskItem::Reply { text, at_ms, .. } => {
                        (text, *at_ms)
                    }
                    DeskItem::Notice {
                        notice: DeskNotice::HistoryGap,
                        ..
                    } => {
                        *self.whole = false;
                        continue;
                    }
                    _ => continue,
                };
                if item.id() != body.head.item
                    && let Some(text) = found_line(text, needle)
                    && !visit(
                        hit(item.id(), time, text),
                        Position {
                            part: Some(number),
                            item: Some(item.id()),
                        },
                    )
                {
                    return Ok(Walked::Found);
                }
            }
        }
        if let Some(text) = found_line(&body.head.text, needle)
            && !visit(
                hit(body.head.item, body.head.at_ms, text),
                Position {
                    part: Some(0),
                    item: None,
                },
            )
        {
            return Ok(Walked::Found);
        }
        Ok(Walked::Nothing)
    }
}

/// The line of `text` that holds `needle` (lowercase), from a little before
/// it when the line is longer than a row, with `…` where it was cut. A
/// project's chip is read by its name, so neither the words looked for nor a
/// cut inside it ever brings the folder's path, which a phone is not sent.
fn found_line(text: &str, needle: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = pathless(line.trim());
        let lower = line.to_lowercase();
        let at = lower[..lower.find(needle)?].chars().count();
        let length = line.chars().count();
        // A letter can grow as it is lowered, so the place counted there is
        // kept inside the line as it was written.
        let start = if length <= DESK_FOUND_CHARS {
            0
        } else {
            at.saturating_sub(FOUND_BEFORE).min(length - 1)
        };
        let mut found = String::new();
        if start > 0 {
            found.push('…');
        }
        found.extend(line.chars().skip(start).take(DESK_FOUND_CHARS));
        if start + DESK_FOUND_CHARS < length {
            found.push('…');
        }
        Some(found)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::super::tests::{call, started};
    use crate::desk::AdapterId;
    use crate::desk::thread_store::{ThreadBody, ThreadLine, ThreadProject, ThreadVerdict};
    use crate::model::{
        DESK_THREAD_ROWS, DeskItem, DeskThreadOpener, DeskThreadPreview, DeskThreadSource,
    };
    use crate::runtime::Runtime;

    /// A thread titled `text` that last moved at `at`, as `change` makes it.
    fn thread(
        runtime: &mut Runtime,
        text: &str,
        at: u64,
        change: impl FnOnce(&mut ThreadLine),
    ) -> u64 {
        let mut line = ThreadLine {
            last_at_ms: at,
            ..ThreadLine::new(at, Some(AdapterId::CLAUDE), text, &[])
        };
        change(&mut line);
        let body = ThreadBody::lost(&mut line);
        runtime.desk.threads.create(line, body)
    }

    fn from_connection(name: &str) -> impl FnOnce(&mut ThreadLine) {
        let opener = DeskThreadOpener::Connection {
            id: format!("id-{name}"),
            name: name.into(),
        };
        move |line| {
            line.opener = opener;
            line.source = Some(DeskThreadSource::Connection);
        }
    }

    /// The operator writes `words` in thread `number`, one message each.
    fn say(runtime: &mut Runtime, number: u64, words: &[&str]) -> Vec<u64> {
        let body = runtime.desk.threads.body_mut(number).unwrap();
        words
            .iter()
            .map(|text| {
                let id = body.conversation.next_id();
                body.conversation.push(DeskItem::User {
                    id,
                    text: (*text).into(),
                    at_ms: 0,
                    mentions: Vec::new(),
                    attachments: Vec::new(),
                    author: Default::default(),
                    intent: None,
                    spoken: false,
                    call: None,
                });
                id
            })
            .collect()
    }

    /// Thread `number`'s record on disk alone, as one at rest stands.
    fn rest_on_disk(runtime: &mut Runtime, number: u64) {
        runtime
            .desk
            .threads
            .changed_written(number)
            .expect("a store keeps the thread")
            .wait(std::time::Duration::from_secs(10))
            .unwrap();
        runtime.desk.threads.drop_body(number);
        assert!(runtime.desk.threads.body(number).is_none());
    }

    fn read(runtime: &mut Runtime, read: Value) -> Value {
        call(runtime, json!({ "threads": read })).unwrap()
    }

    fn numbers(page: &Value) -> Vec<u64> {
        page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["number"].as_u64().unwrap())
            .collect()
    }

    #[test]
    fn a_connected_pane_searches_the_host_and_skips_a_migrated_title() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let number = thread(&mut runtime, "port title", 1, |_| {});
        let item = say(&mut runtime, number, &["port decision"])[0];
        let host = runtime.node.as_str();
        let search = |device: Option<&str>| {
            let command = serde_json::from_value(json!({
                "search":{"words":"port","bot":"hide","device":device}
            }))
            .unwrap();
            runtime
                .desk_thread_search("connected", "pane", &command)?
                .settle()
        };
        for device in [None, Some(host)] {
            let page = search(device).unwrap();
            assert_eq!(page["device_id"], host);
            assert_eq!(page["hits"].as_array().unwrap().len(), 1);
            assert_eq!(page["hits"][0]["item"], item);
            assert_eq!(page["hits"][0]["text"], "port decision");
        }
        assert_eq!(
            search(Some("connected")).unwrap_err(),
            "thread_on_another_device"
        );
    }

    fn search_port(runtime: &mut Runtime, cursor: Value) -> Result<Value, String> {
        let command = json!({"search":{"words":"port","bot":"hide","cursor":cursor}});
        runtime.desk_thread_command("pane", &serde_json::from_value(command).unwrap())
    }

    #[test]
    fn a_live_search_resumes_at_the_same_message_after_a_notice() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let number = thread(&mut runtime, "title", 1, |_| {});
        let items = say(&mut runtime, number, &["port"; DESK_THREAD_ROWS + 1]);
        let first = search_port(&mut runtime, Value::Null).unwrap();
        assert_eq!(first["hits"].as_array().unwrap().len(), DESK_THREAD_ROWS);
        let body = runtime.desk.threads.body_mut(number).unwrap();
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Notice {
            id,
            notice: crate::model::DeskNotice::Preparing,
            agent: None,
            detail: None,
            bot: None,
            limit: None,
        });
        let next = search_port(&mut runtime, first["next"].clone()).unwrap();
        assert_eq!(next["hits"].as_array().unwrap().len(), 1);
        assert_eq!(next["hits"][0]["item"], items[0]);
        assert!(next["next"].is_null());
    }

    #[test]
    fn a_search_refuses_a_missing_part_or_message_in_the_cursor() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let number = thread(&mut runtime, "title", 1, |_| {});
        say(&mut runtime, number, &["port"; 3]);
        for position in ["99:2", "99:0", "1:100"] {
            let cursor = format!("{number}:1:{position}");
            assert_eq!(
                search_port(&mut runtime, json!(cursor)).unwrap_err(),
                "desk_search_cursor"
            );
        }
    }

    #[test]
    fn excluded_threads_cannot_change_a_search_page_or_supply_a_cursor() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(
            &mut runtime,
            json!({"bot_create":{"name":"other","agent":"claude"}}),
        )
        .unwrap();
        let old = thread(&mut runtime, "회의", 1, |_| {});
        let message = format!("{}결제{}", "가".repeat(250), "나".repeat(250));
        say(&mut runtime, old, &[&message]);
        let newer = thread(&mut runtime, "회의", 2, |_| {});
        say(&mut runtime, newer, &["결제"]);
        let search = |runtime: &mut Runtime, cursor: Value| {
            runtime.desk_thread_command(
                "pane",
                &serde_json::from_value(
                    json!({"search":{"words":"결제","bot":"hide","cursor":cursor}}),
                )
                .unwrap(),
            )
        };
        let first = search(&mut runtime, Value::Null).unwrap();
        assert_eq!(first["hits"][0]["thread"], newer);
        let excerpt = first["hits"][1]["text"].as_str().unwrap();
        assert!(excerpt.contains("결제") && excerpt.chars().count() <= 200);
        assert!(first["next"].is_null());
        let recent = runtime.desk_recent_threads(newer);
        assert_eq!(recent.threads.len(), 1);
        assert_eq!(recent.threads[0].number, old);
        assert!(!recent.more);
        let other = thread(&mut runtime, "결제", 3, |line| {
            line.bot = Some("b1".into())
        });
        say(&mut runtime, other, &["결제"]);
        let orphan = thread(&mut runtime, "회의", 3, |line| {
            line.bot = Some("gone".into())
        });
        say(&mut runtime, orphan, &["결제"]);
        for source in [
            DeskThreadSource::Hotkey,
            DeskThreadSource::Terminal,
            DeskThreadSource::Program,
        ] {
            let excluded = thread(&mut runtime, "회의", 4, |line| line.source = Some(source));
            say(&mut runtime, excluded, &["결제"]);
        }
        for at in 5..60 {
            let outside = thread(&mut runtime, "회의", at, from_connection("outside"));
            say(&mut runtime, outside, &["결제"]);
        }
        assert_eq!(runtime.desk_recent_threads(newer), recent);
        assert_eq!(runtime.desk_recent_threads(orphan), Default::default());
        assert_eq!(runtime.desk_recent_threads(u64::MAX), Default::default());
        assert_eq!(search(&mut runtime, Value::Null).unwrap(), first);
        assert_eq!(
            search(&mut runtime, json!(format!("{other}:3:-:0"))).unwrap_err(),
            "desk_search_cursor"
        );
        assert_eq!(
            search(&mut runtime, json!("bad")).unwrap_err(),
            "desk_search_cursor"
        );
        let read = serde_json::from_value(json!({"read":{"thread":other}})).unwrap();
        assert_eq!(
            runtime.desk_thread_command("pane", &read).unwrap()["head"]["text"],
            "결제"
        );
        for at in 60..108 {
            thread(&mut runtime, "another", at, |_| {});
        }
        let empty = search(&mut runtime, Value::Null).unwrap();
        assert_eq!(empty["hits"], json!([]));
        assert_eq!(search(&mut runtime, empty["next"].clone()).unwrap(), first);
    }

    /// Bot contract B20: the thread that moved last stands first, however
    /// long ago it was opened, a page at a time; what was written from
    /// outside stands in its own list alone (B17), and the bot's numbers
    /// count each list as it is read.
    #[test]
    fn threads_are_read_by_when_they_last_moved_and_outside_ones_apart() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let app = ThreadProject {
            id: "/work/app".into(),
            label: "app".into(),
        };
        let mut made = Vec::new();
        for at in 1..=DESK_THREAD_ROWS as u64 + 3 {
            made.push(thread(&mut runtime, "글", at, |line| {
                if at % 2 == 0 {
                    line.projects = vec![app.clone()];
                }
            }));
        }
        // The first one opened moves again, past every later one.
        runtime.desk.threads.line_mut(made[0]).unwrap().last_at_ms = 1_000;
        let outside = [
            thread(&mut runtime, "조회수", 10, from_connection("Hermes")),
            thread(&mut runtime, "공개일", 2_000, from_connection("Hermes")),
            thread(&mut runtime, "메모", 500, |line| {
                line.opener = DeskThreadOpener::Operator {
                    from: Some("Muse".into()),
                };
                line.source = Some(DeskThreadSource::Program);
            }),
        ];
        runtime.compose_desk_threads();

        let mut newest = made.clone();
        newest.rotate_left(1);
        newest.reverse();
        let first = read(&mut runtime, json!({"bot": "hide"}));
        assert_eq!(numbers(&first), newest[..DESK_THREAD_ROWS]);
        let rest = read(&mut runtime, json!({"bot": "hide", "from": first["next"]}));
        assert_eq!(numbers(&rest), newest[DESK_THREAD_ROWS..]);
        assert_eq!(rest["next"], Value::Null);

        let in_app = read(
            &mut runtime,
            json!({"bot": "hide", "filter": {"kind": "project", "id": "/work/app"}}),
        );
        let even: Vec<u64> = newest
            .iter()
            .copied()
            .filter(|number| (number - made[0]) % 2 == 1)
            .collect();
        assert_eq!(numbers(&in_app), even);

        let away = read(&mut runtime, json!({"bot": "hide", "place": "outside"}));
        assert_eq!(numbers(&away), [outside[1], outside[2], outside[0]]);

        let section = serde_json::to_value(runtime.snapshot.desk_threads.as_deref()).unwrap();
        let bot = &section["bots"][0];
        assert_eq!(bot["listed"], made.len());
        assert_eq!(
            bot["outside"],
            json!([
                {"place": "connection", "id": "id-Hermes", "name": "Hermes", "threads": 2, "last_at_unix_ms": 2000, "last_words": "공개일"},
                {"place": "program", "name": "Muse", "threads": 1, "last_at_unix_ms": 500, "last_words": "메모"},
            ])
        );
        let counted: Vec<u64> = bot["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part["threads"].as_u64().unwrap())
            .collect();
        assert_eq!(
            counted,
            // The talk from outside worked in no project, and counts there too.
            [
                even.len() as u64,
                (made.len() - even.len() + outside.len()) as u64
            ],
            "a project's number is what its filter lists"
        );
        assert_eq!(
            call(&mut runtime, json!({"threads": {"bot": "gone"}})),
            Err("desk_bot_unknown".into())
        );
    }

    /// Mission-168 T1: the 스레드 tab reads every thread of the bot, the
    /// hotkey's conversations among them, narrowed by where each was opened
    /// as the kept filter says, in what goes on and what is over apart, each
    /// read counting what it takes; the bot's numbers count each way in.
    #[test]
    fn the_thread_tab_reads_every_thread_by_where_it_was_opened_and_whether_it_goes_on() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let answered = |line: &mut ThreadLine| {
            line.last_reply = Some(2);
            line.last_reply_at_ms = Some(line.last_at_ms);
        };
        let here = thread(&mut runtime, "첫 장면", 10, |_| {});
        let fresh = thread(&mut runtime, "썸네일", 20, answered);
        let automated = thread(&mut runtime, "새 댓글", 30, |line| {
            line.opener = DeskThreadOpener::Automation {
                id: "auto-1".into(),
                name: "새 댓글 확인".into(),
                day: "12-18".into(),
                run: None,
            };
        });
        let hermes = thread(&mut runtime, "조회수", 40, from_connection("Hermes"));
        let muse = thread(&mut runtime, "메모", 50, |line| {
            line.opener = DeskThreadOpener::Operator {
                from: Some("Muse".into()),
            };
            line.source = Some(DeskThreadSource::Program);
        });
        let hotkey = thread(&mut runtime, "댓글 답", 60, |line| {
            line.source = Some(DeskThreadSource::Hotkey);
        });
        runtime.compose_desk_threads();

        let all = |opened: Value| json!({"bot": "hide", "place": "all", "opened": opened});
        let every = read(&mut runtime, json!({"bot": "hide", "place": "all"}));
        assert_eq!(
            numbers(&every),
            [hotkey, muse, hermes, automated, fresh, here]
        );
        assert_eq!(every["total"], 6);
        let page = read(&mut runtime, all(json!({"kind": "room"})));
        assert_eq!(
            (numbers(&page), &page["total"]),
            (vec![fresh, here], &json!(2))
        );
        let page = read(&mut runtime, all(json!({"kind": "automation"})));
        assert_eq!(numbers(&page), [automated]);
        let page = read(&mut runtime, all(json!({"kind": "outside"})));
        assert_eq!(numbers(&page), [hotkey, muse, hermes]);
        let page = read(
            &mut runtime,
            all(json!({"kind": "place", "place": "connection", "id": "id-Hermes"})),
        );
        assert_eq!(numbers(&page), [hermes]);
        let page = read(
            &mut runtime,
            all(json!({"kind": "place", "place": "program", "name": "Muse"})),
        );
        assert_eq!(numbers(&page), [muse]);
        let page = read(
            &mut runtime,
            all(json!({"kind": "place", "place": "hotkey"})),
        );
        assert_eq!(numbers(&page), [hotkey]);

        // 진행 중 is what stands in 내 차례, 읽을 것 or 작업 중; 끝남 the rest.
        let going = read(
            &mut runtime,
            json!({"bot": "hide", "place": "all", "ongoing": true}),
        );
        assert_eq!((numbers(&going), &going["total"]), (vec![fresh], &json!(1)));
        let over = read(
            &mut runtime,
            json!({"bot": "hide", "place": "all", "ongoing": false}),
        );
        assert_eq!(numbers(&over), [hotkey, muse, hermes, automated, here]);
        // A find counts what it found, never what it takes.
        let found = read(
            &mut runtime,
            json!({"bot": "hide", "place": "all", "find": "메모"}),
        );
        assert_eq!((numbers(&found), found.get("total")), (vec![muse], None));
        // The room's own lists stay as an older screen reads them.
        let room = read(&mut runtime, json!({"bot": "hide"}));
        assert_eq!(numbers(&room), [automated, fresh, here]);

        let section = serde_json::to_value(runtime.snapshot.desk_threads.as_deref()).unwrap();
        assert_eq!(
            section["bots"][0]["opened"],
            json!({"room": 2, "automation": 1, "outside": 3})
        );
    }

    /// Bot contract B20: a thread is found by its title, its number, its
    /// first post and anything written in it, on disk and in an older part
    /// of its record, and a hit past the title says where the words stand.
    #[test]
    fn a_thread_is_found_by_its_title_its_number_and_the_words_written_in_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        runtime.ai_settings = Some(hide_ai::AiSettings {
            enabled: true,
            chosen: true,
            agent_summary: true,
            ..hide_ai::AiSettings::default()
        });
        let titled = thread(&mut runtime, "댓글을 봐 줘", 10, |line| {
            line.ai_title = Some("Thumbnail 문구 후보".into());
        });
        let posted = thread(
            &mut runtime,
            "첫 줄은 다른 말\n둘째 줄에 thumbnail 이야기",
            20,
            |_| {},
        );
        let spoken = thread(&mut runtime, "지난 영상", 30, |_| {});
        let long = format!("{} THUMBNAIL 은 {}", "가".repeat(300), "나".repeat(300));
        let said = say(
            &mut runtime,
            spoken,
            &["처음", &format!("한 줄\n{long}"), "끝"],
        );
        rest_on_disk(&mut runtime, spoken);
        // Enough words that the first ones leave for an older part.
        let old = thread(&mut runtime, "오래된 글", 40, |_| {});
        let mut words = vec!["thumbnail 을 처음 말한 곳"];
        words.resize(1_300, "다른 말");
        let first = say(&mut runtime, old, &words)[0];
        rest_on_disk(&mut runtime, old);
        thread(&mut runtime, "아무 말", 50, |_| {});

        let found = read(&mut runtime, json!({"bot": "hide", "find": " Thumbnail "}));
        assert_eq!(numbers(&found), [old, spoken, posted, titled]);
        assert_eq!(found["next"], Value::Null);
        let hits = found["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 3, "a title needs no line under it");
        assert_eq!(
            hits[0],
            json!({"thread": old, "item": first, "text": "thumbnail 을 처음 말한 곳"})
        );
        assert_eq!(hits[1]["item"], said[1]);
        let line = hits[1]["text"].as_str().unwrap();
        assert!(line.starts_with("…가") && line.ends_with("나…") && line.contains(" THUMBNAIL "));
        assert_eq!(hits[2]["thread"], posted);
        assert_eq!(hits[2]["text"], "둘째 줄에 thumbnail 이야기");

        let by_number = read(
            &mut runtime,
            json!({"bot": "hide", "find": format!("#{posted}")}),
        );
        assert_eq!(numbers(&by_number), [posted]);
        let none = read(&mut runtime, json!({"bot": "hide", "find": "없는 말"}));
        assert_eq!((numbers(&none), &none["next"]), (Vec::new(), &Value::Null));
    }

    /// A find reads so many files and answers where to go on, inside one
    /// long thread too, so every answer is short and every word is reached
    /// once.
    #[test]
    fn a_find_reads_a_bounded_number_of_files_at_a_time_and_reaches_every_word() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        // The oldest words of the oldest thread, past more files than one read takes.
        let long = thread(&mut runtime, "긴 글", 1, |_| {});
        let mut words = vec!["찾을 말"];
        words.resize(100 * (super::FIND_FILES + 10), "다른 말");
        let first = say(&mut runtime, long, &words)[0];
        rest_on_disk(&mut runtime, long);
        for at in 0..super::FIND_FILES as u64 {
            let quiet = thread(&mut runtime, "조용한 글", 10 + at, |_| {});
            rest_on_disk(&mut runtime, quiet);
        }
        let mut from = Value::Null;
        let mut found = Vec::new();
        let mut pages = 0;
        loop {
            let page = read(
                &mut runtime,
                json!({"bot": "hide", "find": "찾을 말", "from": from}),
            );
            pages += 1;
            found.extend(page["hits"].as_array().unwrap().clone());
            from = page["next"].clone();
            if from.is_null() {
                break;
            }
            assert!(pages < 10, "a find goes on from where it ended");
        }
        assert!(pages > 2, "{pages} pages");
        assert_eq!(
            found,
            [json!({"thread": long, "item": first, "text": "찾을 말"})]
        );
    }

    /// A project's chip is found by its name and shown by it: the line is cut
    /// after the folder's path left it, so no part of the path, which a phone
    /// is not sent, comes with the words (PRD Hide Bot 2 B40).
    #[test]
    fn a_found_line_never_holds_a_project_s_path() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let path = format!("/private/{}/account-name", "client/".repeat(40));
        let words = format!("@project({path} app) 정리해 줘");
        // In its title, its first post, the line under its title and a
        // message of its record, each a thread of its own.
        let titled = thread(&mut runtime, &words, 1, |_| {});
        let posted = thread(&mut runtime, "제목", 2, |line| {
            line.text = format!("둘째 줄\n{words}");
        });
        let summed = thread(&mut runtime, "제목", 3, |_| {});
        let line = runtime.desk.threads.line_mut(summed).unwrap();
        line.last_reply = Some(2);
        line.preview = Some(DeskThreadPreview::Text { text: "답".into() });
        line.verdict = Some(ThreadVerdict {
            reply: 2,
            line: words.clone(),
            question: false,
            end: None,
            ids: Vec::new(),
        });
        let said = thread(&mut runtime, "제목", 4, |_| {});
        say(&mut runtime, said, &[&words]);
        let page = read(&mut runtime, json!({"bot": "hide", "find": "app"}));
        let rows: Vec<&Value> = page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| &row["number"])
            .collect();
        assert_eq!(rows, [said, summed, posted, titled]);
        let hits: Vec<&Value> = page["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| &hit["text"])
            .collect();
        assert_eq!(hits, ["@project(app app) 정리해 줘"; 4]);
        for hidden in ["account-name", "client/client"] {
            let page = read(&mut runtime, json!({"bot": "hide", "find": hidden}));
            assert_eq!(page["rows"], json!([]), "{hidden}");
        }
    }

    /// A thread that changes while a find goes on can stand ahead of where
    /// it goes on from, so the list reads what changed since the answer it
    /// has, by the count of changes: one that moves within the same
    /// millisecond as the newest, or behind it by a clock set back, too.
    #[test]
    fn what_changed_while_a_list_was_read_is_read_again_by_itself() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let made: Vec<u64> = (1..=super::FIND_FILES as u64 + 2)
            .map(|at| thread(&mut runtime, "조용한 글", at, |_| {}))
            .collect();
        let newest = made.len() as u64;
        let find = |more: Value| {
            let mut read = json!({"bot": "hide", "find": "찾을 말"});
            read.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            read
        };
        let first = read(&mut runtime, find(json!({})));
        assert!(numbers(&first).is_empty());
        // The two oldest, not read yet, take the words: one at the very time
        // of the newest, whose number is greater, one a little before it.
        for (thread, at) in [(made[0], newest), (made[1], newest - 1)] {
            say(&mut runtime, thread, &["찾을 말", "다른 말"]);
            runtime.desk.threads.line_mut(thread).unwrap().last_at_ms = at;
            runtime.desk.threads.changed(thread);
        }
        let rest = read(&mut runtime, find(json!({"from": first["next"]})));
        assert_eq!((numbers(&rest), &rest["next"]), (vec![], &Value::Null));
        let moved = read(&mut runtime, find(json!({"since": first["rev"]})));
        assert_eq!(numbers(&moved), made[..2]);
        let still = read(&mut runtime, find(json!({"since": moved["rev"]})));
        assert_eq!((numbers(&still), &still["next"]), (vec![], &Value::Null));
    }

    /// Bot contract B17, B19: 읽을 것 counts the threads started in Hide and
    /// is read whole past the rows a window holds; an answer to something
    /// outside counts in its place alone.
    #[test]
    fn every_thread_to_read_is_listed_and_an_outside_one_is_not_counted_there() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let answered = |line: &mut ThreadLine| {
            line.last_reply = Some(2);
            line.last_reply_at_ms = Some(line.last_at_ms);
        };
        let many = DESK_THREAD_ROWS as u64 + crate::model::DESK_LIVE_ROWS as u64 + 5;
        let made: Vec<u64> = (1..=many)
            .map(|at| thread(&mut runtime, "글", at, answered))
            .collect();
        let quiet = thread(&mut runtime, "다 읽은 글", 5_000, |_| {});
        let away = thread(&mut runtime, "조회수", 6_000, |line| {
            from_connection("Hermes")(line);
            answered(line);
        });
        runtime.compose_desk_threads();
        let section = serde_json::to_value(runtime.snapshot.desk_threads.as_deref()).unwrap();
        assert!(
            section["reads"].as_array().unwrap().contains(&json!(away)),
            "the sidebar still lists it"
        );
        assert_eq!(section["bots"][0]["counts"]["reads"], many);
        assert_eq!(section["bots"][0]["outside_unread"], true);
        let mut from = Value::Null;
        let mut listed = Vec::new();
        loop {
            let page = read(
                &mut runtime,
                json!({"bot": "hide", "unread": true, "from": from}),
            );
            listed.extend(numbers(&page));
            from = page["next"].clone();
            if from.is_null() {
                break;
            }
        }
        let newest: Vec<u64> = made.into_iter().rev().collect();
        assert_eq!(listed, newest);
        assert!(!listed.contains(&quiet));
    }

    /// A record that cannot be read, or an older part of one, may hold the
    /// words, so the answer names its thread; what could be read is found.
    #[test]
    fn a_find_names_the_threads_it_could_not_read_whole() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let broken = thread(&mut runtime, "깨진 글", 10, |_| {});
        let cut = thread(&mut runtime, "긴 글", 20, |_| {});
        let mut words = vec!["찾을 말"];
        words.resize(1_300, "다른 말");
        say(&mut runtime, cut, &words);
        let sound = thread(&mut runtime, "성한 글", 30, |_| {});
        say(&mut runtime, sound, &["찾을 말"]);
        for number in [broken, cut, sound] {
            rest_on_disk(&mut runtime, number);
        }
        let dir = runtime.desk.threads.dir().unwrap();
        std::fs::write(hide_kit::layout::desk_thread_file(&dir, broken), "{").unwrap();
        let parts = dir.join(format!("{cut}.parts"));
        // The missing part is visited before the match in the oldest part.
        std::fs::remove_file(parts.join("2.json")).unwrap();
        let partial = read(&mut runtime, json!({"bot": "hide", "find": "찾을 말"}));
        assert_eq!(numbers(&partial), [sound, cut]);
        assert_eq!(partial["unreadable"], json!([cut, broken]));
        for part in std::fs::read_dir(&parts).unwrap() {
            std::fs::write(part.unwrap().path(), "{").unwrap();
        }
        let page = read(&mut runtime, json!({"bot": "hide", "find": "찾을 말"}));
        assert_eq!(numbers(&page), [sound]);
        assert_eq!(page["unreadable"], json!([cut, broken]));
        assert_eq!(page["next"], Value::Null);
    }

    /// A list has one find at a time. Its next turn, or a stop, ends the one
    /// still reading whatever order the calls come in, and never a later
    /// turn's or another list's.
    #[test]
    fn a_find_no_list_wants_any_more_stops() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let quiet = thread(&mut runtime, "글", 1, |_| {});
        rest_on_disk(&mut runtime, quiet);
        let find = |runtime: &mut Runtime, list: &str, turn: u64| {
            let read =
                json!({"bot": "hide", "find": "찾을 말", "search": {"list": list, "turn": turn}});
            runtime
                .desk_threads_read(&serde_json::from_value(read).unwrap())
                .unwrap()
        };
        let stop = |runtime: &mut Runtime, list: &str, turn: u64| {
            let stop = json!({"threads_stop": {"list": list, "turn": turn}});
            call(runtime, stop).unwrap();
        };
        let ends = |find: crate::handle::FindThreads| find().err();
        let stopped = Some("desk_threads_stopped".to_owned());

        let replaced = find(&mut runtime, "a", 1);
        let newer = find(&mut runtime, "a", 2);
        let other = find(&mut runtime, "b", 1);
        stop(&mut runtime, "a", 1);
        assert_eq!(ends(replaced), stopped);
        assert_eq!(
            ends(newer),
            None,
            "a stop that comes late ends its own turn"
        );
        assert_eq!(ends(other), None, "another list reads on");
        let late = find(&mut runtime, "a", 1);
        assert_eq!(ends(late), stopped, "a read that comes late reads nothing");
        let left = find(&mut runtime, "b", 2);
        stop(&mut runtime, "b", 2);
        assert_eq!(ends(left), stopped);
        let after = find(&mut runtime, "b", 2);
        assert_eq!(ends(after), stopped, "nor one whose stop came first");
        for list in 0..=super::FIND_LISTS {
            stop(&mut runtime, &format!("c-{list}"), 1);
        }
        assert_eq!(runtime.desk.threads.finds.0.len(), super::FIND_LISTS);
    }

    /// A find takes in no more than its share, whatever is in the records:
    /// from disk, or looked through where memory still holds them.
    #[test]
    fn a_find_takes_in_a_bounded_number_of_bytes_at_a_time() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let heavy = "가".repeat(super::FIND_BYTES as usize / 3 / 3);
        let made: Vec<u64> = (1..=4)
            .map(|at| {
                let number = thread(&mut runtime, "무거운 글", at, |_| {});
                let body = runtime.desk.threads.body_mut(number).unwrap();
                body.head.text = heavy.clone();
                rest_on_disk(&mut runtime, number);
                number
            })
            .collect();
        let first = read(&mut runtime, json!({"bot": "hide", "find": "찾을 말"}));
        assert_eq!(first["next"]["thread"], made[2], "two files, not three");
        let rest = read(
            &mut runtime,
            json!({"bot": "hide", "find": "찾을 말", "from": first["next"]}),
        );
        assert_eq!(rest["next"], Value::Null);

        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let made: Vec<u64> = (1..=4)
            .map(|at| {
                let number = thread(&mut runtime, "들고 있는 글", at, |_| {});
                say(&mut runtime, number, &[&heavy]);
                number
            })
            .collect();
        let first = read(&mut runtime, json!({"bot": "hide", "find": "찾을 말"}));
        assert_eq!(
            first["next"],
            json!({"at_unix_ms": 1, "thread": made[0], "part": 1}),
            "three records in memory, not four"
        );
        let rest = read(
            &mut runtime,
            json!({"bot": "hide", "find": "찾을 말", "from": first["next"]}),
        );
        assert_eq!(rest["next"], Value::Null);
    }

    /// What could not be read cost what was read of it: broken records and
    /// the ones lost records are recovered from are in the same share.
    #[test]
    fn a_find_pays_for_what_it_could_not_read() {
        let broken = "{".repeat(super::FIND_BYTES as usize / 3);
        for recovered in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, _received) = started(root.path());
            let made: Vec<u64> = (1..=5)
                .map(|at| {
                    let number = thread(&mut runtime, "깨진 글", at, |_| {});
                    rest_on_disk(&mut runtime, number);
                    number
                })
                .collect();
            let dir = runtime.desk.threads.dir().unwrap();
            for &number in &made {
                let file = hide_kit::layout::desk_thread_file(&dir, number);
                if recovered {
                    std::fs::remove_file(&file).unwrap();
                    let parts = dir.join(hide_kit::layout::desk_thread_parts(number));
                    std::fs::create_dir_all(&parts).unwrap();
                    std::fs::write(parts.join("recovery.json"), &broken).unwrap();
                } else {
                    std::fs::write(&file, &broken).unwrap();
                }
            }
            let first = read(&mut runtime, json!({"bot": "hide", "find": "찾을 말"}));
            assert_eq!(first["unreadable"], json!([made[4], made[3], made[2]]));
            assert_eq!(first["next"]["thread"], made[2], "recovered: {recovered}");
        }
    }

    /// The places past the cap leave the longest at rest first, and one a
    /// connection still stands in never.
    #[test]
    fn the_quietest_places_leave_the_outside_list_and_a_standing_connection_stays() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        thread(&mut runtime, "가장 오래된 말", 1, from_connection("Hermes"));
        for at in 2..=crate::model::DESK_OUTSIDE_PLACES as u64 + 2 {
            thread(&mut runtime, "말", at, |line| {
                line.opener = DeskThreadOpener::Operator {
                    from: Some(format!("program-{at}")),
                };
                line.source = Some(DeskThreadSource::Program);
            });
        }
        let compose = |stands: bool| {
            let mut outside = super::super::super::overview::Outside::default();
            for line in runtime.desk.threads.lines() {
                outside.add(line, false);
            }
            let (places, more) = outside.compose(|id| stands && id == "id-Hermes");
            assert_eq!((places.len(), more), (crate::model::DESK_OUTSIDE_PLACES, 2));
            places.last().unwrap().name.clone().unwrap()
        };
        assert_eq!(compose(false), "program-3");
        assert_eq!(compose(true), "Hermes");
    }

    /// The call and its answer are what `contracts/hided-ws.schema.json` says.
    #[test]
    fn the_contract_names_what_the_call_takes_and_answers() {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../../contracts/hided-ws.schema.json"
        ))
        .unwrap();
        let defs = &schema["$defs"];
        let names = |value: &Value| -> BTreeSet<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        for at in 0..=DESK_THREAD_ROWS as u64 {
            thread(&mut runtime, "첫 말", at, |line| line.head_item = Some(1));
        }
        thread(&mut runtime, "밖", 1, from_connection("Hermes"));
        runtime.compose_desk_threads();
        let spot = names(&defs["deskThreadSpot"]["properties"]);
        assert_eq!(
            spot,
            ["at_unix_ms", "part", "thread"].map(String::from).into()
        );
        // Every field the contract names is one the core takes.
        let every = json!({
            "bot": "hide", "place": "room", "filter": {"kind": "no_project"}, "find": "말",
            "from": {"at_unix_ms": 99, "thread": 99, "part": 1},
            "since": 0, "unread": false, "ongoing": true, "opened": {"kind": "outside"},
            "search": {"list": "list-1", "turn": 1},
        });
        assert_eq!(names(&every), names(&defs["deskThreadsRead"]["properties"]));
        let page = read(&mut runtime, json!({"bot": "hide"}));
        assert_eq!(names(&page), names(&defs["deskThreadsPage"]["properties"]));
        read(&mut runtime, every);
        // The 스레드 tab's read, its filter as this Hide keeps it.
        read(
            &mut runtime,
            json!({"bot": "hide", "place": "all", "filter": {"kind": "no_project"}, "opened": {"kind": "place", "place": "connection", "id": "id-Hermes"}}),
        );
        let body = thread(&mut runtime, "제목", 200, |line| {
            line.text = "둘째 줄\n찾을 말".into();
            line.head_item = Some(1);
        });
        let hit = read(&mut runtime, json!({"bot": "hide", "find": "찾을 말"}));
        assert_eq!(hit["hits"][0]["thread"], body);
        assert_eq!(
            names(&hit["hits"][0]),
            names(&defs["deskThreadHit"]["properties"])
        );
        let section = serde_json::to_value(runtime.snapshot.desk_threads.as_deref()).unwrap();
        assert_eq!(
            names(&section["bots"][0]["outside"][0]),
            names(&defs["deskOutsidePlace"]["properties"])
        );
    }
}
