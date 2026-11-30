//! Find over the open thread's whole record (`session_thread_find`), not
//! only the pages it keeps.
//!
//! A search walks the record from its newest page back to its start through
//! the same read every page takes (`Call::SessionThread`), on its own worker
//! outside the lock, so a device's pane is searched where its session runs
//! and every agent with a thread reader is searched alike. A hit is the
//! page it was found on, named by the cursors that page was read between,
//! and its update's place there: a page read backward depends only on what
//! the record holds before its end, so reading `Before(end)` again brings
//! the same page and the same update back. Showing a hit whose page is not
//! kept reads it; one that borders the oldest kept page joins them, and any
//! other replaces them and detaches the thread from the record's end.

use super::*;
use crate::model::{SessionThreadFindSnapshot, ThreadFindHit};
use crate::node_access::NodeLink;
use hide_session::thread::acp;
use std::sync::atomic::{AtomicBool, Ordering};

/// Hits a search keeps; past it the record's older part is not counted.
const MAX_HITS: usize = 1000;
/// Pages a search reads; 64 pages of at most 4 MiB each.
const MAX_PAGES: usize = 64;
const MAX_TERM_CHARS: usize = 256;
/// A busy node is asked again this many times, `BUSY_RETRY_MS` apart.
const BUSY_TRIES: usize = 3;

pub(in crate::runtime) struct ThreadFind {
    term: String,
    /// Set when the search is no longer wanted: another term, a cleared
    /// one, or the thread closed or replaced (`Drop`). The walk reads it
    /// before each page, so a search nobody waits for stops reading.
    cancel: Arc<AtomicBool>,
    searching: bool,
    /// Newest first.
    hits: Vec<Hit>,
    at: Option<usize>,
    truncated: bool,
    unavailable: Option<&'static str>,
}

impl Drop for ThreadFind {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

#[derive(Clone, Debug)]
struct Hit {
    start: ThreadCursor,
    end: ThreadCursor,
    update: usize,
}

impl ThreadFind {
    fn searching(term: String) -> Self {
        Self {
            term,
            cancel: Arc::new(AtomicBool::new(false)),
            searching: true,
            hits: Vec::new(),
            at: None,
            truncated: false,
            unavailable: None,
        }
    }

    fn current(&self) -> Option<&Hit> {
        self.at.and_then(|at| self.hits.get(at))
    }

    /// The record was replaced: its hits name pages it no longer holds.
    pub(super) fn record_changed(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.searching = false;
        self.hits.clear();
        self.at = None;
        self.truncated = false;
        self.unavailable = Some("record_changed");
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::runtime) struct ThreadFindPayload {
    pub generation: u64,
    /// An empty term ends the find.
    pub term: String,
    /// `1` shows the next older hit, `-1` the next newer, `0` the newest
    /// once a new term's search ends.
    #[serde(default)]
    pub step: i8,
}

/// What a walk found before it ended.
#[derive(Default)]
struct Walked {
    hits: Vec<Hit>,
    truncated: bool,
    unavailable: Option<&'static str>,
}

impl Runtime {
    /// A find's term or step from the screen. A term other than the find's
    /// starts a search of the whole record (the screen sends it on Enter,
    /// not on each key); the same term steps through what it found, round
    /// from either end; an empty one ends the find.
    pub(in crate::runtime) fn find_in_session_thread(
        &mut self,
        payload: ThreadFindPayload,
    ) -> bool {
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == payload.generation)
        else {
            return false;
        };
        let term: String = payload.term.chars().take(MAX_TERM_CHARS).collect();
        if term.trim().is_empty() {
            return open.find.take().is_some() && self.publish_thread_find();
        }
        if let Some(find) = open
            .find
            .as_mut()
            .filter(|find| find.term == term && find.unavailable.is_none())
        {
            if find.searching || find.hits.is_empty() {
                return false;
            }
            let len = find.hits.len() as isize;
            let at = find.at.map_or(0, |at| {
                (at as isize + isize::from(payload.step.signum())).rem_euclid(len) as usize
            });
            find.at = Some(at);
            return self.show_find_hit();
        }
        let Some(reference) = open.reference.clone() else {
            return false;
        };
        // The search it replaces is dropped, which stops its walk.
        let find = ThreadFind::searching(term.clone());
        let cancel = Arc::clone(&find.cancel);
        open.find = Some(find);
        let (generation, device) = (open.generation, open.device.clone());
        let link = self.linked_node(&device).map(|(_, link)| link);
        let needle = term.to_lowercase();
        let search = move || match link {
            Ok(link) => walk(link.as_ref(), &reference, &needle, &cancel),
            Err(_) => Walked {
                unavailable: Some("unavailable"),
                ..Walked::default()
            },
        };
        let changed = self.publish_thread_find();
        let Some(context) = self.worker_context.clone() else {
            let walked = search();
            return self.ingest_thread_find(generation, walked) || changed;
        };
        let spawned = thread::Builder::new()
            .name("hide-thread-find".to_owned())
            .spawn(move || {
                let walked = search();
                apply_in(&context, move |runtime| {
                    runtime.ingest_thread_find(generation, walked)
                });
            });
        if spawned.is_err() {
            crate::diagnostic!(serde_json::json!({"kind": "session_thread.find_worker_failed"}));
            return self.ingest_thread_find(
                generation,
                Walked {
                    unavailable: Some("unavailable"),
                    ..Walked::default()
                },
            ) || changed;
        }
        changed
    }

    /// A walk's answer, taken by the find still searching on this thread;
    /// one whose find was replaced or ended was stopped and is dropped.
    fn ingest_thread_find(&mut self, generation: u64, walked: Walked) -> bool {
        let Some(find) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == generation)
            .and_then(|open| open.find.as_mut())
            .filter(|find| find.searching && !find.cancel.load(Ordering::SeqCst))
        else {
            return false;
        };
        find.searching = false;
        find.truncated = walked.truncated;
        find.unavailable = walked.unavailable;
        find.at = (!walked.hits.is_empty()).then_some(0);
        find.hits = walked.hits;
        self.show_find_hit()
    }

    /// Brings the find's current hit into the kept pages, then publishes
    /// the find. A kept page shows it as it is; the page that ends where the
    /// oldest kept one begins is read as an older page; any other page is
    /// read in place of the kept ones.
    fn show_find_hit(&mut self) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        let Some(hit) = open.find.as_ref().and_then(ThreadFind::current).cloned() else {
            return self.publish_thread_find();
        };
        let kept = open
            .starts
            .iter()
            .position(|start| *start == hit.start)
            .is_some_and(|at| {
                open.starts.get(at + 1).or(open.tail_start.as_ref()) == Some(&hit.end)
            });
        let Some(reference) = open.reference.clone().filter(|_| !kept) else {
            return self.publish_thread_find();
        };
        let borders = open.starts.first() == Some(&hit.end)
            && (open.detached || open.starts.len() < HISTORY_PAGES);
        let kind = if borders {
            ReadKind::Older
        } else {
            open.rearrange();
            open.detached = true;
            ReadKind::Jump
        };
        open.reading_older = true;
        let (generation, epoch, device) = (open.generation, open.epoch, open.device.clone());
        let changed = self.set_session_thread(|thread| thread.older = ThreadOlder::Loading)
            | self.publish_thread_find();
        self.spawn_thread_read(
            (generation, epoch),
            &device,
            reference.request(ThreadRead::Before(hit.end)),
            kind,
        );
        changed
    }

    /// The find section for the open thread: no find is an empty term.
    pub(super) fn publish_thread_find(&mut self) -> bool {
        let generation = self.session_thread.generation;
        let find = self
            .session_thread
            .open
            .as_ref()
            .and_then(|open| open.find.as_ref());
        let next = find.map_or_else(
            || SessionThreadFindSnapshot {
                generation,
                ..SessionThreadFindSnapshot::default()
            },
            |find| SessionThreadFindSnapshot {
                generation,
                term: find.term.clone(),
                index: find.at.map_or(0, |at| at + 1),
                total: find.hits.len(),
                truncated: find.truncated,
                searching: find.searching,
                unavailable_reason: find.unavailable,
                current: find.current().map(|hit| ThreadFindHit {
                    record: hit.start.incarnation().to_owned(),
                    start: hit.start.position(),
                    update: hit.update,
                }),
            },
        );
        if self.snapshot.session_thread_find.as_deref() == Some(&next) {
            return false;
        }
        self.snapshot.session_thread_find = Some(Arc::new(next));
        true
    }
}

/// Reads the record from its newest page back to its start, newest hit
/// first, until `cancel` is set or a cap is reached. A node that cannot
/// answer ends it with what it found; a record replaced under its cursors
/// ends it with nothing, since its hits name the old record.
fn walk(
    link: &dyn NodeLink,
    reference: &ThreadReference,
    needle: &str,
    cancel: &AtomicBool,
) -> Walked {
    let mut walked = Walked::default();
    let mut read = ThreadRead::Newest;
    for _ in 0..MAX_PAGES {
        if cancel.load(Ordering::SeqCst) {
            return walked;
        }
        let page = match ask(link, reference.request(read)) {
            Ok(page) => page,
            Err(ReadFailure::Stale) => {
                return Walked {
                    unavailable: Some("record_changed"),
                    ..Walked::default()
                };
            }
            Err(_) => {
                walked.unavailable = Some("unavailable");
                return walked;
            }
        };
        for (update, entry) in page.updates.iter().enumerate().rev() {
            if !words(entry).is_some_and(|text| text.to_lowercase().contains(needle)) {
                continue;
            }
            if walked.hits.len() == MAX_HITS {
                walked.truncated = true;
                return walked;
            }
            walked.hits.push(Hit {
                start: page.start.clone(),
                end: page.end.clone(),
                update,
            });
        }
        if page.start.at_start() {
            return walked;
        }
        read = ThreadRead::Before(page.start);
    }
    walked.truncated = true;
    walked
}

fn ask(link: &dyn NodeLink, request: ThreadRequest) -> Result<ThreadPage, ReadFailure> {
    let mut tries = 0;
    loop {
        let call = Call::SessionThread {
            request: request.clone(),
        };
        match crate::node_access::call_as::<ThreadPage>(link, call, READ_TIMEOUT) {
            Ok(page) => return Ok(page),
            Err(error) => {
                let failure = ReadFailure::of(&error);
                if failure != ReadFailure::Busy || tries == BUSY_TRIES {
                    return Err(failure);
                }
                tries += 1;
                thread::sleep(Duration::from_millis(BUSY_RETRY_MS));
            }
        }
    }
}

/// The words a find matches in an update: the operator's own and the
/// agent's, as the conversation draws them in its bubbles and answers; a
/// letter, an interruption, a thought and a tool call are not searched.
fn words(update: &acp::SessionUpdate) -> Option<&str> {
    let chunk = match update {
        acp::SessionUpdate::AgentMessageChunk(chunk) => chunk,
        acp::SessionUpdate::UserMessageChunk(chunk) => {
            let origin = chunk
                .meta
                .as_ref()
                .and_then(|meta| meta.get("hide"))
                .and_then(|hide| hide.get("origin"));
            if origin.is_some() {
                return None;
            }
            chunk
        }
        _ => return None,
    };
    match &chunk.content {
        acp::ContentBlock::Text(text) => Some(&text.text),
        _ => None,
    }
}
