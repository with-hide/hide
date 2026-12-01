//! Find over the open thread's whole record (`session_thread_find`), not
//! only the pages it keeps.
//!
//! A search reads the pages the thread keeps as the screen holds them, and
//! the rest of the record through the same read every page takes
//! (`Call::SessionThread`) on its own worker outside the lock: forward from
//! the newest kept page to the record's end while the thread is detached,
//! then back from the oldest kept page to the record's start. So a device's
//! pane is searched where its session runs, every agent with a thread reader
//! is searched alike, and a hit on a kept page is that page's own update. A
//! hit is the page it was found on, named by where it begins and ends and
//! how it was read, and its update's place there: a page read backward is
//! the same page read `Before` its end again, and one read forward the same
//! page read `From` its start. Showing a hit on a page the screen holds
//! moves nothing; one on the page before the oldest kept one, or after the
//! newest of a detached thread, joins them; any other replaces them and
//! detaches the thread from the record's end.

use super::*;
use crate::model::{SessionThreadFindSnapshot, ThreadFindHit, ThreadPageSnapshot};
use crate::node_access::NodeLink;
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
pub(super) struct Hit {
    pub(super) start: ThreadCursor,
    pub(super) end: ThreadCursor,
    /// The page was read forward from `start`, else backward to `end`.
    pub(super) forward: bool,
    pub(super) update: usize,
}

impl Hit {
    /// The read that brings the hit's page back.
    fn read(&self) -> ThreadRead {
        if self.forward {
            ThreadRead::From(self.start.clone())
        } else {
            ThreadRead::Before(self.end.clone())
        }
    }
}

/// A page the thread keeps, as a search reads it.
struct HeldPage {
    start: ThreadCursor,
    end: ThreadCursor,
    forward: bool,
    page: Arc<ThreadPageSnapshot>,
}

/// What a search reads: forward from `newer` to the record's end (a
/// detached thread's), the kept pages newest first, then `older` back to the
/// record's start.
struct Scope {
    newer: Option<ThreadCursor>,
    held: Vec<HeldPage>,
    older: Option<ThreadRead>,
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

    /// Marks the find as searching again without a walk, as a find whose
    /// walk is still out is.
    #[cfg(test)]
    pub(super) fn searching_again(&mut self) {
        self.searching = true;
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
    /// `1` shows the next older hit, `-1` the next newer; a new term's
    /// search lands on the newest hit whatever it says.
    #[serde(default)]
    pub step: i8,
}

/// What a walk found before it ended.
#[derive(Default)]
pub(super) struct Walked {
    pub(super) hits: Vec<Hit>,
    pub(super) truncated: bool,
    pub(super) unavailable: Option<&'static str>,
}

impl Runtime {
    /// A find's term or step from the screen. A term other than the find's
    /// starts a search of the whole record (the screen sends it on Enter,
    /// not on each key); the same term steps through what it found, round
    /// from either end, and searches again only when it found nothing or the
    /// record was replaced; an empty one ends the find. A step waits while
    /// the page of the last one is still being read.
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
        let reading = open.reading_older || (open.detached && open.reading);
        if let Some(find) = open.find.as_mut().filter(|find| find.term == term) {
            if find.searching {
                return false;
            }
            if !find.hits.is_empty() && find.unavailable != Some("record_changed") {
                if reading {
                    return false;
                }
                let len = find.hits.len() as isize;
                let at = find.at.map_or(0, |at| {
                    (at as isize + isize::from(payload.step.signum())).rem_euclid(len) as usize
                });
                find.at = Some(at);
                return self.show_find_hit();
            }
        }
        let Some(reference) = open.reference.clone() else {
            return false;
        };
        // The search it replaces is dropped, which stops its walk.
        let find = ThreadFind::searching(term.clone());
        let cancel = Arc::clone(&find.cancel);
        open.find = Some(find);
        let scope = self.find_scope();
        let Some(open) = self.session_thread.open.as_ref() else {
            return false;
        };
        let (generation, device) = (open.generation, open.device.clone());
        let link = self.linked_node(&device).map(|(_, link)| link);
        let needle = term.to_lowercase();
        let walked_by = Arc::clone(&cancel);
        let search = move || match link {
            Ok(link) => walk(link.as_ref(), &reference, &needle, &cancel, scope),
            Err(_) => Walked {
                unavailable: Some("unavailable"),
                ..Walked::default()
            },
        };
        let changed = self.publish_thread_find();
        let Some(context) = self.worker_context.clone() else {
            let walked = search();
            return self.ingest_thread_find(generation, &walked_by, walked) || changed;
        };
        let spawned = thread::Builder::new()
            .name("hide-thread-find".to_owned())
            .spawn(move || {
                let walked = search();
                apply_in(&context, move |runtime| {
                    runtime.ingest_thread_find(generation, &walked_by, walked)
                });
            });
        if spawned.is_err() {
            crate::diagnostic!(serde_json::json!({"kind": "session_thread.find_worker_failed"}));
            let failed = self
                .session_thread
                .open
                .as_ref()
                .and_then(|open| open.find.as_ref())
                .map(|find| Arc::clone(&find.cancel));
            if let Some(failed) = failed {
                return self.ingest_thread_find(
                    generation,
                    &failed,
                    Walked {
                        unavailable: Some("unavailable"),
                        ..Walked::default()
                    },
                ) || changed;
            }
        }
        changed
    }

    /// The kept pages and where the record goes on past them, taken under
    /// the lock as shared copies, so the walk reads them outside it.
    fn find_scope(&self) -> Scope {
        let Some(open) = self.session_thread.open.as_ref() else {
            return Scope {
                newer: None,
                held: Vec::new(),
                older: Some(ThreadRead::Newest),
            };
        };
        let pages = self
            .snapshot
            .session_thread_history
            .as_ref()
            .map(|history| history.pages.clone())
            .unwrap_or_default();
        let mut held = Vec::new();
        for (at, (kept, page)) in open.starts.iter().zip(pages).enumerate() {
            let end = open
                .starts
                .get(at + 1)
                .map(|next| &next.start)
                .or(open.tail_start.as_ref());
            if let Some(end) = end {
                held.push(HeldPage {
                    start: kept.start.clone(),
                    end: end.clone(),
                    forward: kept.forward,
                    page,
                });
            }
        }
        let tail = self
            .snapshot
            .session_thread
            .as_ref()
            .and_then(|thread| thread.tail.clone());
        if !open.detached
            && let (Some(start), Some(end), Some(page)) =
                (open.tail_start.clone(), open.tail_end.clone(), tail)
        {
            held.push(HeldPage {
                start,
                end,
                forward: true,
                page,
            });
        }
        held.reverse();
        let older = match open.oldest().or(open.tail_start.as_ref()) {
            Some(start) if start.at_start() => None,
            Some(start) => Some(ThreadRead::Before(start.clone())),
            None => Some(ThreadRead::Newest),
        };
        Scope {
            newer: open.detached.then(|| open.tail_start.clone()).flatten(),
            held,
            older,
        }
    }

    /// A walk's answer, taken only by the find that started it: one whose
    /// find was replaced or ended is dropped.
    pub(super) fn ingest_thread_find(
        &mut self,
        generation: u64,
        walked_by: &Arc<AtomicBool>,
        walked: Walked,
    ) -> bool {
        let Some(find) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == generation)
            .and_then(|open| open.find.as_mut())
            .filter(|find| find.searching && Arc::ptr_eq(&find.cancel, walked_by))
        else {
            return false;
        };
        if let Some(reason) = walked.unavailable {
            crate::diagnostic!(serde_json::json!({
                "kind": "session_thread.find_stopped", "generation": generation,
                "reason": reason, "hits": walked.hits.len(),
            }));
        }
        find.searching = false;
        find.truncated = walked.truncated;
        find.unavailable = walked.unavailable;
        find.at = (!walked.hits.is_empty()).then_some(0);
        find.hits = walked.hits;
        self.show_find_hit()
    }

    /// Brings the find's current hit into the kept pages, then publishes
    /// the find. A page the screen holds shows it as it is; the page before
    /// the oldest kept one is read as an older page, and the page after a
    /// detached thread's newest as a newer one; any other page is read in
    /// place of the kept ones, and a read still out for the last hit gives
    /// way to it.
    fn show_find_hit(&mut self) -> bool {
        let Some(open) = self.session_thread.open.as_ref() else {
            return false;
        };
        let Some(hit) = open.find.as_ref().and_then(ThreadFind::current).cloned() else {
            return self.publish_thread_find();
        };
        let has = |page: &ThreadPageSnapshot| page.updates.len() > hit.update;
        let in_history = self
            .snapshot
            .session_thread_history
            .as_ref()
            .is_some_and(|history| {
                open.starts
                    .iter()
                    .zip(&history.pages)
                    .any(|(kept, page)| kept.start == hit.start && has(page))
            });
        let in_tail = !open.detached
            && open.tail_start.as_ref() == Some(&hit.start)
            && self
                .snapshot
                .session_thread
                .as_ref()
                .and_then(|thread| thread.tail.as_deref())
                .is_some_and(has);
        let Some(reference) = open.reference.clone().filter(|_| !(in_history || in_tail)) else {
            return self.publish_thread_find();
        };
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        let older = !hit.forward
            && !open.reading_older
            && open.oldest() == Some(&hit.end)
            && (open.detached || open.starts.len() < HISTORY_PAGES);
        let newer = hit.forward
            && open.detached
            && !open.reading
            && !open.reading_older
            && open.tail_start.as_ref() == Some(&hit.start);
        let kind = if older {
            open.reading_older = true;
            ReadKind::Older
        } else if newer {
            open.reading = true;
            ReadKind::Newer
        } else {
            open.rearrange();
            open.detached = true;
            open.reading_older = true;
            ReadKind::Jump(hit.forward)
        };
        let (generation, epoch, device) = (open.generation, open.epoch, open.device.clone());
        let changed = self.set_session_thread(|thread| match kind {
            ReadKind::Newer => thread.newer = ThreadOlder::Loading,
            _ => thread.older = ThreadOlder::Loading,
        }) | self.publish_thread_find();
        self.spawn_thread_read(
            (generation, epoch),
            &device,
            reference.request(hit.read()),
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

/// Searches `scope`, newest hit first, until `cancel` is set or a cap is
/// reached: forward past a detached thread's pages, the kept pages, then
/// back to the record's start. A node that cannot answer ends it with what
/// it found; a record replaced under its cursors ends it with nothing, since
/// its hits name the old record; a cancelled walk answers nothing.
fn walk(
    link: &dyn NodeLink,
    reference: &ThreadReference,
    needle: &str,
    cancel: &AtomicBool,
    scope: Scope,
) -> Walked {
    let mut walked = Walked::default();
    let mut pages = 0;
    let found = |updates: &[Value], start: &ThreadCursor, end: &ThreadCursor, forward: bool| {
        updates
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, update)| {
                words(update).is_some_and(|text| text.to_lowercase().contains(needle))
            })
            .map(|(update, _)| Hit {
                start: start.clone(),
                end: end.clone(),
                forward,
                update,
            })
            .collect::<Vec<_>>()
    };
    let mut read = |request: ThreadRead, walked: &mut Walked| -> Option<(ThreadPage, Vec<Value>)> {
        if cancel.load(Ordering::SeqCst) {
            *walked = Walked::default();
            return None;
        }
        if pages == MAX_PAGES {
            walked.truncated = true;
            return None;
        }
        pages += 1;
        match ask(link, reference.request(request)) {
            Ok(page) => {
                // Indexed as the screen's copy of the page indexes them (`ReadPage::of`).
                let values = page
                    .updates
                    .iter()
                    .filter_map(|update| serde_json::to_value(update).ok())
                    .collect();
                Some((page, values))
            }
            Err(ReadFailure::Stale) => {
                *walked = Walked {
                    unavailable: Some("record_changed"),
                    ..Walked::default()
                };
                None
            }
            Err(_) => {
                walked.unavailable = Some("unavailable");
                None
            }
        }
    };
    let keep = |walked: &mut Walked, hits: Vec<Hit>| -> bool {
        for hit in hits {
            if walked.hits.len() == MAX_HITS {
                walked.truncated = true;
                return false;
            }
            walked.hits.push(hit);
        }
        true
    };
    if let Some(mut from) = scope.newer {
        let mut ahead = Vec::new();
        loop {
            let Some((page, values)) = read(ThreadRead::From(from.clone()), &mut walked) else {
                if walked.unavailable.is_some() || cancel.load(Ordering::SeqCst) {
                    return walked;
                }
                break;
            };
            let mut hits = found(&values, &page.start, &page.end, true);
            hits.extend(ahead);
            ahead = hits;
            if !page.more {
                break;
            }
            from = page.end;
        }
        if !keep(&mut walked, ahead) {
            return walked;
        }
    }
    for held in scope.held {
        let hits = found(&held.page.updates, &held.start, &held.end, held.forward);
        if !keep(&mut walked, hits) {
            return walked;
        }
    }
    let mut next = scope.older;
    while let Some(request) = next {
        let Some((page, values)) = read(request, &mut walked) else {
            return walked;
        };
        if !keep(&mut walked, found(&values, &page.start, &page.end, false)) {
            return walked;
        }
        next = (!page.start.at_start()).then_some(ThreadRead::Before(page.start));
    }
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
                // A production back-off on the walk's own worker, bounded by
                // `BUSY_TRIES`: a busy node answers when its queue drains,
                // which nothing announces to the caller.
                #[allow(clippy::disallowed_methods)]
                thread::sleep(Duration::from_millis(BUSY_RETRY_MS));
            }
        }
    }
}

/// The words a find matches in an update as the screen holds it: the
/// operator's own and the agent's, as the conversation draws them in its
/// bubbles and answers; a letter, an interruption, a thought and a tool call
/// are not searched.
fn words(update: &Value) -> Option<&str> {
    match update.get("sessionUpdate")?.as_str()? {
        "agent_message_chunk" => {}
        "user_message_chunk" if update.pointer("/_meta/hide/origin").is_none() => {}
        _ => return None,
    }
    let content = update.get("content")?;
    if content.get("type")?.as_str()? != "text" {
        return None;
    }
    content.get("text")?.as_str()
}
