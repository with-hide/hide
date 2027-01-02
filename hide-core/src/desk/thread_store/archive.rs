//! A thread body commits a contiguous sequence of older parts. The save
//! worker writes the parts and their cursor pages first. A stop before the
//! body replacement leaves the old tail authoritative, never two copies.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use hide_platform::fs::{atomic, below};
use serde::{Deserialize, Serialize};

use super::{DeskItem, ThreadBody, ThreadFile, Within, read_capped};
use crate::desk::{
    MAX_END_ITEMS, MAX_ITEMS, MAX_RECORD_LINE_BYTES, MAX_RECORD_LINES, MAX_TEXT_BYTES,
};
use crate::model::{
    DESK_THREAD_PAGE_ITEMS, DeskApprovalState, DeskNotice, DeskThreadRead, DeskTurnLine,
};

/// Move a prefix in batches so one more message does not cost a new file.
/// Stop a batch at 100 placements or 512 KiB including tool lines, always
/// taking one whole item. Refuse an encoding over the body reader's hard
/// bound without releasing the pending batch.
const PART_ITEMS: usize = 100;
const PART_WEIGHT: usize = 512 * 1024;
const PART_BYTES: u64 = super::BODY_READ_CAP;
/// Each id belongs to one small, independently replaceable cursor page.
/// A queued message may be placed years after the ids on either side.
const IDS: u64 = 512;
const MAP_BYTES: u64 = 32 * 1024;
/// Stop admitting messages before a stalled writer accumulates more than
/// this many unsaved batches. Already admitted work may finish and the
/// next save retries everything, including the batch that failed.
const MAX_WAITING: usize = 32;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Archive {
    pub(crate) parts: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) topic: Option<u64>,
    replies: u32,
    pub(super) last_reply_part: u64,
    first_user: Option<u64>,
    // A stale index must never recreate an already archived question.
    #[serde(default)]
    pub(super) closed_ask: u64,
    #[serde(skip)]
    pub(super) recovered: bool,
    // An open question/approval remains in the live body. Reserve its
    // position as a one-item part until the answer can be written whole.
    pins: Vec<(u64, u64)>,
    #[serde(skip)]
    pending: Vec<Pending>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Pending {
    number: u64,
    items: Arc<Vec<DeskItem>>,
    saved: Arc<OnceLock<()>>,
}

#[derive(Serialize, Deserialize)]
struct Part<T> {
    thread: u64,
    number: u64,
    items: T,
}

type Locations = BTreeMap<u64, u64>;

fn pinned(item: &DeskItem) -> bool {
    item.waits_for_answer()
        || matches!(
            item,
            DeskItem::Approval {
                state: DeskApprovalState::Waiting,
                ..
            }
        )
}

fn lines(item: &DeskItem) -> &[DeskTurnLine] {
    match item {
        DeskItem::Reply { lines, .. } => lines,
        _ => &[],
    }
}

impl Archive {
    pub(super) fn validate(&self, items: &[DeskItem]) -> Result<(), String> {
        if self.parts >= GAP_TOP / 2
            || self.pins.len() > items.len()
            || self
                .pins
                .iter()
                .zip(items)
                .any(|(&(id, number), item)| id != item.id() || !(1..=self.parts).contains(&number))
            || self.pins.windows(2).any(|w| w[0].1 >= w[1].1)
            || self.last_reply_part > self.parts
        {
            return Err("invalid thread history positions".into());
        }
        Ok(())
    }

    pub(crate) fn empty(&self) -> bool {
        self.parts == 0
    }

    pub(crate) fn reserved(&self, id: u64) -> bool {
        self.pins.iter().any(|&(held, _)| held == id)
    }

    pub(crate) fn full(&self) -> bool {
        self.pending
            .iter()
            .filter(|p| p.saved.get().is_none())
            .count()
            >= MAX_WAITING
    }

    pub(super) fn reply_count(&self, head: u64) -> u32 {
        self.replies
            .saturating_sub(u32::from(self.first_user == Some(head)))
    }

    fn stage(&mut self, number: u64, items: Vec<DeskItem>) {
        for item in &items {
            match item {
                DeskItem::Topic { id, .. } => {
                    self.topic = Some(*id);
                    continue;
                }
                DeskItem::Ask { id, .. } => {
                    self.closed_ask = self.closed_ask.max(*id);
                    continue;
                }
                DeskItem::User { id, .. } => {
                    self.first_user.get_or_insert(*id);
                }
                DeskItem::Reply { .. } if item.is_own_reply() => {
                    self.last_reply_part = number;
                }
                _ => continue,
            }
            self.replies = self.replies.saturating_add(1);
        }
        self.pending.push(Pending {
            number,
            items: Arc::new(items),
            saved: Arc::default(),
        });
    }

    pub(crate) fn split(&mut self, items: &mut Vec<DeskItem>) {
        self.pending.retain(|part| part.saved.get().is_none());
        // Pins always occupy the front of the live items, in placement order.
        for (id, number) in self.pins.clone() {
            if let Some(at) = items.iter().position(|item| item.id() == id) {
                if pinned(&items[at]) {
                    continue;
                }
                self.stage(number, vec![items.remove(at)]);
            }
            self.pins.retain(|&(held, _)| held != id);
        }
        let mut ends = 0;
        let mut other = 0;
        let mut text = 0;
        let mut count = 0;
        let mut bytes = 0;
        let mut cut = self.pins.len();
        for (at, item) in items.iter().enumerate().skip(cut).rev() {
            if matches!(item, DeskItem::SessionEnd { .. }) {
                ends += 1;
            } else {
                other += 1;
            }
            text += item.text_bytes();
            count += lines(item).len();
            bytes += lines(item).iter().map(DeskTurnLine::bytes).sum::<usize>();
            if ends > MAX_END_ITEMS
                || other > MAX_ITEMS
                || text > MAX_TEXT_BYTES
                || count > MAX_RECORD_LINES
                || bytes > MAX_RECORD_LINE_BYTES
            {
                cut = (at + 1).min(items.len().saturating_sub(1));
                break;
            }
        }
        let mut start = self.pins.len();
        while start < cut {
            self.parts += 1;
            if pinned(&items[start]) {
                self.pins.push((items[start].id(), self.parts));
                start += 1;
                continue;
            }
            let mut weight = 0;
            let mut end = start;
            // Leave a newest item for the running turn, even at a byte cap.
            while end + 1 < items.len() && end - start < PART_ITEMS && !pinned(&items[end]) {
                let item = &items[end];
                let size =
                    item.text_bytes() + lines(item).iter().map(DeskTurnLine::bytes).sum::<usize>();
                if end > start && weight + size > PART_WEIGHT {
                    break;
                }
                weight += size;
                end += 1;
            }
            cut = cut.saturating_sub(end - start);
            self.stage(self.parts, items.drain(start..end).collect());
        }
    }

    fn save(&self, dir: &Path, thread: u64) -> Result<(), String> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let folder = folder(dir, thread, true)?;
        for part in &self.pending {
            if part.saved.get().is_some() {
                continue;
            }
            let number = part.number;
            let path = part_path(&folder, number);
            let bytes = serde_json::to_vec(&Part {
                thread,
                number,
                items: part.items.as_slice(),
            })
            .map_err(|_| "could not encode history part")?;
            if bytes.len() as u64 > PART_BYTES {
                return Err(format!(
                    "thread {thread} part {number} exceeds the read limit"
                ));
            }
            // An interrupted save can leave an unpublished file here.
            // A retry of the same batch never adds a second file.
            match read_capped(&path, PART_BYTES) {
                Ok(Some(previous)) if previous == bytes => {}
                previous => {
                    if !matches!(previous, Ok(None)) {
                        preserve(&path, thread)?;
                    }
                    durable(&path, &bytes)?;
                }
            }
            let mut pages = BTreeMap::new();
            for item in part.items.iter() {
                let id = item.id();
                let page = id / IDS;
                if let std::collections::btree_map::Entry::Vacant(slot) = pages.entry(page) {
                    // A bad copy cannot hold up this thread or the store's
                    // other leaves. Preserve it before rebuilding from its peer.
                    let mut entries = Locations::new();
                    for spare in [true, false] {
                        match locations(&folder, page, spare) {
                            Ok(found) => entries.extend(found),
                            Err(_) => preserve(&map_path(&folder, page, spare), thread)?,
                        }
                    }
                    slot.insert(entries);
                }
                pages.get_mut(&page).unwrap().insert(id, number);
            }
            for (page, entries) in pages {
                let bytes =
                    serde_json::to_vec(&entries).map_err(|_| "could not encode history cursors")?;
                if bytes.len() as u64 > MAP_BYTES {
                    return Err("history cursor page too large".into());
                }
                durable(&map_path(&folder, page, false), &bytes)?;
                durable(&map_path(&folder, page, true), &bytes)?;
            }
        }
        Ok(())
    }
}

pub(super) fn committed(file: &ThreadFile) {
    if let ThreadFile::Body(body) = file {
        for part in &body.conversation.archive.pending {
            let _ = part.saved.set(());
        }
    }
}

fn preserve(path: &Path, thread: u64) -> Result<(), String> {
    let kept = crate::latest_file::move_aside(path, crate::links::now_ms())?;
    crate::diagnostic!(serde_json::json!({
        "component": "desk", "kind": "desk.history_file_preserved",
        "thread": thread, "file": kept.file_name().and_then(|name| name.to_str()),
    }));
    Ok(())
}

// A directory listing cannot give the complete post, reserved question
// positions or the ids already assigned in the tail. Keep one reduced
// body beside the parts, using the same codec and limits. It is never
// consulted in place of a present but unreadable body.
const RECOVERY: &str = "recovery.json";

fn save_recovery(dir: &Path, body: &ThreadBody) -> Result<(), String> {
    let live = &body.conversation;
    if live.archive.empty() {
        return Ok(());
    }
    let thread = body.number;
    let path = folder(dir, thread, true)?.join(RECOVERY);
    let reduced = body.parts_only();
    let bytes = super::encode(&ThreadFile::Body(Box::new(reduced)))?;
    match read_capped(&path, super::BODY_READ_CAP) {
        Ok(None) => {}
        Ok(Some(previous)) if previous == bytes => return Ok(()),
        Ok(Some(previous)) if super::decode_body(&previous, thread).is_ok() => {}
        _ => preserve(&path, thread)?,
    }
    durable(&path, &bytes)
}

/// The bytes of words `items` hold, what looking through them costs.
pub(super) fn text_bytes(items: &[DeskItem]) -> u64 {
    items
        .iter()
        .map(|item| match item {
            DeskItem::User { text, .. } | DeskItem::Reply { text, .. } => text.len() as u64,
            _ => 0,
        })
        .sum()
}

pub(super) fn recover(dir: &Path, thread: u64, allowed: u64) -> Within<ThreadBody> {
    let failed = |reason: String| Within::Failed {
        reason,
        bytes: 0,
        held: false,
    };
    let folder = match below::dir_below(dir, &[&hide_kit::layout::desk_thread_parts(thread)], false)
    {
        Ok(Some(folder)) => folder,
        Ok(None) => return Within::Missing,
        Err(error) => return failed(format!("thread {thread} history folder: {error}")),
    };
    let read = super::read_file_within(
        &folder.join(RECOVERY),
        super::BODY_READ_CAP,
        allowed,
        |bytes| {
            let mut body = super::decode_body(bytes, thread)?;
            let live = &mut body.conversation;
            if live.archive.empty() || live.items.len() != live.archive.pins.len() {
                return Err("invalid thread history recovery file".into());
            }
            live.archive.recovered = true;
            let id = live.next_id();
            live.items.push(gap(id));
            Ok(body)
        },
    );
    match read {
        Within::Missing => failed("missing body and history recovery file".into()),
        Within::Read { value, bytes } => {
            crate::diagnostic!(serde_json::json!({
                "component":"desk", "kind":"desk.thread_body_lost", "thread":thread, "parts":value.conversation.archive.parts,
            }));
            Within::Read { value, bytes }
        }
        read => read,
    }
}

fn durable(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic::write_file_durable(path, bytes, atomic::DurableAccess::Private)
        .map(|_| ())
        .map_err(|error| format!("history write failed: {error}"))
}

fn folder(dir: &Path, thread: u64, make: bool) -> Result<PathBuf, String> {
    below::dir_below(dir, &[&hide_kit::layout::desk_thread_parts(thread)], make)
        .map_err(|error| format!("thread {thread} history folder: {error}"))?
        .ok_or_else(|| format!("thread {thread} history folder missing"))
}

pub(super) fn remove(dir: &Path, thread: u64) -> Result<(), String> {
    below::remove_dir_below(dir, &[&hide_kit::layout::desk_thread_parts(thread)])
        .map_err(|error| format!("thread {thread} history removal: {error}"))
}

pub(super) fn companions(path: &Path, file: Option<&ThreadFile>) -> Result<(), String> {
    let dir = path.parent().ok_or("thread store has no parent")?;
    match file {
        Some(ThreadFile::Body(body)) => {
            body.conversation.archive.save(dir, body.number)?;
            save_recovery(dir, body)
        }
        Some(_) => Ok(()),
        None => {
            let number = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("room-").unwrap_or(s).parse().ok())
                .ok_or("invalid thread file")?;
            remove(dir, number)
        }
    }
}

fn part_path(folder: &Path, number: u64) -> PathBuf {
    folder.join(format!("{number}.json"))
}

fn map_path(folder: &Path, page: u64, spare: bool) -> PathBuf {
    let prefix = if spare { "copy" } else { "ids" };
    folder.join(format!("{prefix}-{page}.json"))
}

fn locations(folder: &Path, page: u64, spare: bool) -> Result<Locations, String> {
    let Some(bytes) = read_capped(&map_path(folder, page, spare), MAP_BYTES)? else {
        return Ok(Locations::new());
    };
    let entries: Locations =
        serde_json::from_slice(&bytes).map_err(|_| "invalid history cursors")?;
    if entries.keys().any(|id| id / IDS != page) {
        return Err("wrong history cursor page".into());
    }
    Ok(entries)
}

fn decode_part(bytes: &[u8], thread: u64, number: u64) -> Result<Vec<DeskItem>, String> {
    let part: Part<Vec<serde_json::Value>> =
        serde_json::from_slice(bytes).map_err(|_| "invalid history part")?;
    if part.thread != thread
        || part.number != number
        || part.items.is_empty()
        || part.items.len() > PART_ITEMS
    {
        return Err("wrong or incomplete history part".into());
    }
    let items = crate::desk::decode_items(part.items);
    if items.is_empty() {
        return Err("no readable items in history part".into());
    }
    Ok(items)
}

// Gap cursors are distinct from the monotonically allocated item ids and
// exactly representable by a JS reader. They never enter the conversation.
const GAP_TOP: u64 = (1 << 53) - 1;
/// Maximum ranges visited in a page, including the anchor and live tail.
const READ_PARTS: u64 = 6;

fn gap(id: u64) -> DeskItem {
    DeskItem::Notice {
        id,
        notice: DeskNotice::HistoryGap,
        agent: None,
        detail: None,
        bot: None,
        limit: None,
    }
}

#[derive(Default)]
pub(crate) struct Window {
    pub start: Option<crate::model::DeskStartingMessage>,
    pub items: Vec<DeskItem>,
    pub more: bool,
    pub newer: bool,
    pub has_reply: bool,
}

impl ThreadBody {
    fn location(&self, dir: Option<&Path>, id: u64) -> Result<u64, String> {
        let archive = &self.conversation.archive;
        if let Some(&(_, number)) = archive.pins.iter().find(|&&(held, _)| held == id) {
            return Ok(number);
        }
        if self.conversation.items.iter().any(|item| item.id() == id) {
            return Ok(archive.parts + 1);
        }
        if let Some(part) = archive
            .pending
            .iter()
            .find(|p| p.items.iter().any(|item| item.id() == id))
        {
            return Ok(part.number);
        }
        if let Some(number) = GAP_TOP
            .checked_sub(id)
            .filter(|n| (1..=archive.parts).contains(n))
        {
            return Ok(number);
        }
        let dir = dir.filter(|_| !archive.empty()).ok_or("item_not_found")?;
        let folder = folder(dir, self.number, false)?;
        for spare in [false, true] {
            match locations(&folder, id / IDS, spare) {
                Ok(entries) => {
                    if let Some(&number) = entries.get(&id)
                        && (1..=archive.parts).contains(&number)
                    {
                        return Ok(number);
                    }
                }
                Err(reason) => crate::diagnostic!(serde_json::json!({
                    "component":"desk","kind":"desk.history_cursor_failed","thread":self.number,"page":id/IDS,"reason":reason
                })),
            }
        }
        Err("item_not_found".into())
    }

    /// A single find step, also the unit of work for paging. No stored
    /// bytes are read by a lock holder. A failed part occupies its own
    /// position, so the next turn of the page can pass it either way.
    pub(crate) fn history_part(&self, dir: Option<&Path>, number: u64) -> Cow<'_, [DeskItem]> {
        match self.history_part_within(dir, number, u64::MAX) {
            Within::Read { value, .. } => value,
            _ => Cow::Owned(vec![gap(GAP_TOP - number)]),
        }
    }

    /// [`Self::history_part`] while it takes no more than `allowed` bytes,
    /// from disk or looked through in memory, with a part that cannot be
    /// read said as one.
    pub(crate) fn history_part_within(
        &self,
        dir: Option<&Path>,
        number: u64,
        allowed: u64,
    ) -> Within<Cow<'_, [DeskItem]>> {
        let archive = &self.conversation.archive;
        let held = |items| {
            let bytes = text_bytes(items);
            if bytes > allowed {
                Within::Over
            } else {
                let value = Cow::Borrowed(items);
                Within::Read { value, bytes }
            }
        };
        if number > archive.parts {
            return held(&self.conversation.items[archive.pins.len()..]);
        }
        if let Some(&(id, _)) = archive.pins.iter().find(|&&(_, n)| n == number)
            && let Some(item) = self.conversation.items.iter().find(|item| item.id() == id)
        {
            return held(std::slice::from_ref(item));
        }
        if let Some(part) = archive
            .pending
            .iter()
            .find(|p| p.number == number && p.saved.get().is_none())
        {
            return held(&part.items);
        }
        let thread = self.number;
        let folder = dir
            .ok_or_else(|| "no history folder".to_owned())
            .and_then(|dir| folder(dir, thread, false));
        let read = match folder {
            Ok(folder) => {
                super::read_file_within(&part_path(&folder, number), PART_BYTES, allowed, |bytes| {
                    decode_part(bytes, thread, number).map(Cow::Owned)
                })
            }
            Err(reason) => Within::Failed {
                reason,
                bytes: 0,
                held: false,
            },
        };
        let (reason, bytes, held) = match read {
            Within::Missing => ("missing history part".to_owned(), 0, false),
            Within::Failed {
                reason,
                bytes,
                held,
            } => (reason, bytes, held),
            read => return read,
        };
        crate::diagnostic!(
            serde_json::json!({"component":"desk","kind":"desk.history_gap","thread":thread,"part":number,"reason":reason})
        );
        Within::Failed {
            reason,
            bytes,
            held,
        }
    }

    /// Locate by id, walk by placement. A distant find returns a bounded
    /// window starting at the hit, with an after cursor back towards today.
    pub(crate) fn window(
        &self,
        dir: Option<&Path>,
        read: &DeskThreadRead,
        budget: usize,
    ) -> Result<Window, String> {
        let archive = &self.conversation.archive;
        let tail = archive.parts + 1;
        let mut out = Window::default();
        if read
            .after
            .is_some_and(|id| self.queued.iter().any(|message| message.id == id))
        {
            return Ok(out);
        }
        let anchor = read.after.or(read.through).or(read.before);
        let start = anchor
            .map(|id| self.location(dir, id))
            .transpose()?
            .unwrap_or(tail);
        let forward = read.after.is_some() || read.through.is_some();
        // These edges are known even when the anchor's file is gone.
        out.more = read.through.is_some() && start > 1;
        out.newer = !forward && read.before.is_some();
        let mut used = 0;
        let mut number = start;
        loop {
            let part = self.history_part(dir, number);
            let mut slice = &part[..];
            if number == start
                && let Some(id) = anchor
                // An item named before the file disappeared: show its gap
                // once, then resume from the gap cursor on the next read.
                && !matches!(slice, [DeskItem::Notice { id: gap, notice:DeskNotice::HistoryGap, .. }] if *gap != id)
            {
                let at = slice
                    .iter()
                    .position(|item| item.id() == id)
                    .ok_or("item_not_found")?;
                if forward {
                    if read.through == Some(self.head.item) {
                        return Err("item_not_found".into());
                    }
                    out.more |= read.through.is_some()
                        && slice[..at].iter().any(|item| item.id() != self.head.item);
                    slice = &slice[at + usize::from(read.after.is_some())..];
                } else {
                    slice = &slice[..at];
                }
            }
            if forward && number == start {
                let reply = DeskItem::is_own_reply;
                out.has_reply = archive.last_reply_part > start
                    || slice.iter().any(reply)
                    || (start < tail && self.conversation.items.iter().any(reply));
            }
            for index in 0..slice.len() {
                let item = &slice[if forward {
                    index
                } else {
                    slice.len() - 1 - index
                }];
                if item.id() == self.head.item {
                    continue;
                }
                let size =
                    item.text_bytes() + lines(item).iter().map(DeskTurnLine::bytes).sum::<usize>();
                if (forward && Some(item.id()) == read.before)
                    || out.items.len() == DESK_THREAD_PAGE_ITEMS
                    || (used + size > budget && !out.items.is_empty())
                {
                    if forward {
                        out.newer = true;
                    } else {
                        out.more = true;
                        out.items.reverse();
                    }
                    return Ok(out);
                }
                out.items.push(item.clone());
                used += size;
            }
            if (forward && number == tail) || (!forward && number == 1) {
                break;
            }
            if number.abs_diff(start) + 1 == READ_PARTS {
                if forward {
                    out.newer = true;
                } else {
                    out.more = true;
                }
                break;
            }
            if forward {
                number += 1;
            } else {
                number -= 1;
            }
        }
        if !forward {
            out.items.reverse();
        }
        Ok(out)
    }
}

fn starts_thread(item: &DeskItem) -> bool {
    matches!(item, DeskItem::User { .. } | DeskItem::Reply { .. }) && !item.holds_only_its_end()
}

impl ThreadBody {
    /// The same bounded snapshot serves recovery and unlocked reads of
    /// older parts. Pending files are shared with the writer.
    pub(crate) fn parts_only(&self) -> Self {
        let live = &self.conversation;
        ThreadBody {
            number: self.number,
            bot: self.bot.clone(),
            head: self.head.clone(),
            conversation: super::Conversation {
                results: live.results.clone(),
                summary: live.summary.clone(),
                summary_retry: live.summary_retry.clone(),
                generation: live.generation,
                initial: live.initial.clone(),
                next_id: live.next_id,
                turns: live.turns,
                dropped: live.dropped,
                archive: live.archive.clone(),
                items: live.items[..live.archive.pins.len()].to_vec(),
            },
            queued: Vec::new(),
            settled_ask: self.settled_ask,
            heard: Vec::new(),
            turn: None,
            given: Default::default(),
        }
    }

    /// Take just the needed live words. The caller resolves older cursors
    /// and reads their parts after releasing the runtime lock.
    pub(crate) fn initial(
        &self,
        through: Option<u64>,
        check: bool,
    ) -> impl FnOnce(Option<&Path>) -> Result<crate::desk::Initial, String> + use<> {
        let mut carry = self.conversation.carry();
        let tail = self.conversation.archive.parts + 1;
        let items = self.history_part(None, tail);
        let at = through.and_then(|id| items.iter().position(|item| item.id() == id));
        let archived = through.is_some() && at.is_none();
        let invalid = at.is_some_and(|at| !starts_thread(&items[at]));
        let stopped =
            !check && !archived && !carry.take(&items[..at.map_or(items.len(), |at| at + 1)]);
        let older = (!stopped && tail > 1 && (archived || !check)).then(|| self.parts_only());
        let number = self.number;
        move |dir: Option<&Path>| {
            if invalid {
                return Err("item_not_found".into());
            }
            if let Some(body) = older {
                let last = match through.filter(|_| archived) {
                    Some(id) => body.location(dir, id)?,
                    None => tail - 1,
                };
                for n in (1..=last).rev() {
                    let part = body.history_part(dir, n);
                    let mut slice = &part[..];
                    if archived
                        && n == last
                        && let Some(id) = through
                    {
                        let at = slice
                            .iter()
                            .position(|item| item.id() == id && starts_thread(item))
                            .ok_or("item_not_found")?;
                        slice = &slice[..=at];
                    }
                    if check {
                        break;
                    }
                    if !carry.take(slice) {
                        break;
                    }
                    if n > 1 && n + 31 <= last {
                        carry.cut = true;
                        break;
                    }
                }
            } else if archived {
                return Err("item_not_found".into());
            }
            Ok(crate::desk::Initial {
                start: through,
                carried: carry.finish(number),
            })
        }
    }

    /// Read one placement, including when the post was edited on a host
    /// that knows nothing about the conversation. A gap has no quotation.
    /// `bots` are the bots that may have written it, the room's own first,
    /// which wrote every reply that names no other.
    pub(crate) fn starting_message(
        &self,
        dir: Option<&Path>,
        id: u64,
        bots: &[crate::model::DeskThreadOpener],
    ) -> Option<crate::model::DeskStartingMessage> {
        let part = self.history_part(dir, self.location(dir, id).ok()?);
        let item = part.iter().find(|item| item.id() == id)?;
        let (author, agent, at_unix_ms, text, mentions, attachments) = match item {
            DeskItem::User {
                author,
                at_ms,
                text,
                mentions,
                attachments,
                ..
            } => (
                author.clone(),
                None,
                *at_ms,
                text,
                mentions.clone(),
                attachments.clone(),
            ),
            DeskItem::Reply {
                agent,
                at_ms,
                text,
                bot,
                ..
            } if !item.holds_only_its_end() => {
                let wrote = |one: &&crate::model::DeskThreadOpener| matches!(one, crate::model::DeskThreadOpener::Bot { id, .. } if Some(id) == bot.as_ref());
                let author = bots.iter().find(wrote).or(bots.first())?.clone();
                (author, Some(*agent), *at_ms, text, Vec::new(), Vec::new())
            }
            _ => return None,
        };
        let end = text.floor_char_boundary(text.len().min(crate::desk::MAX_MESSAGE_BYTES));
        Some(crate::model::DeskStartingMessage {
            item: id,
            author,
            agent,
            at_unix_ms,
            text: text[..end].to_owned(),
            mentions,
            attachments,
        })
    }
}
