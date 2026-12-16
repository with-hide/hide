//! Message results for an agent. A window stops at one match per row.
//! An agent needs the other matches too, including older decisions in
//! the same record. Both spend the same budget walking those records.

use std::sync::atomic::AtomicBool;

use super::{Budget, DESK_THREAD_ROWS, FIND_FILES, Match, Position, Record, Scan, Start, Walked};
use crate::model::{DESK_FOUND_CHARS, DeskThreadCommand};
use crate::workspace_control::Caller;
use crate::{DeskThreadAnswer, runtime::Runtime};

pub(super) const BAD_CURSOR: &str = "desk_search_cursor";

#[derive(serde::Serialize)]
struct Page {
    bot: String,
    device_id: String,
    hits: Vec<Match>,
    unreadable: Vec<u64>,
    next: Option<String>,
}

/// A cursor identifies a row still in the scoped list at the same time.
/// It never selects a file directly. A dash starts at the live tail.
struct Cursor {
    thread: u64,
    moved: u64,
    position: Position,
}

impl Cursor {
    fn parse(value: &str) -> Result<Self, &'static str> {
        let mut fields = value.split(':');
        let thread = fields
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(BAD_CURSOR)?;
        let moved = fields
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(BAD_CURSOR)?;
        let part = match fields.next() {
            Some("-") => None,
            Some(s) => Some(s.parse().map_err(|_| BAD_CURSOR)?),
            None => return Err(BAD_CURSOR),
        };
        let item = fields
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(BAD_CURSOR)?;
        if fields.next().is_some() || (item != 0 && matches!(part, None | Some(0))) {
            return Err(BAD_CURSOR);
        }
        Ok(Self {
            thread,
            moved,
            position: Position {
                part,
                item: (item != 0).then_some(item),
            },
        })
    }

    fn encode(&self) -> String {
        let part = self
            .position
            .part
            .map_or_else(|| "-".to_owned(), |n| n.to_string());
        format!(
            "{}:{}:{part}:{}",
            self.thread,
            self.moved,
            self.position.item.unwrap_or(0)
        )
    }
}

impl Runtime {
    pub(crate) fn desk_thread_search(
        &self,
        device_id: &str,
        caller: &str,
        command: &DeskThreadCommand,
    ) -> Result<DeskThreadAnswer, String> {
        let DeskThreadCommand::Search {
            words,
            bot,
            device,
            cursor,
        } = command
        else {
            return Err("invalid_request".into());
        };
        if !command.valid() {
            return Err("invalid_request".into());
        }
        // A pane can run on a connected device. Its thread records still
        // belong to this core, just as they do for an explicit read.
        let host = self.node.as_str();
        if device.as_deref().is_some_and(|id| id != host) {
            return Err("thread_on_another_device".into());
        }
        let bot = match Caller::parse(caller) {
            Caller::Desk { grant } => {
                if device_id != host {
                    return Err("thread_on_another_device".into());
                }
                let (own, _) = self.desk_seat_bot(grant).ok_or("desk_not_running")?;
                if let Some(thread) = self.desk_grant_thread(grant)
                    && self.desk.threads.recorded_bot(thread) != Some(own.as_str())
                {
                    return Err("desk_search_bot".into());
                }
                if let Some(key) = bot
                    && self.desk_bot_named(key).as_ref() != Some(&own)
                {
                    return Err("desk_search_bot".into());
                }
                own
            }
            Caller::Access { connection, .. } if !crate::access::is_local(connection) => {
                return Err(crate::access::BOT_TALK_ONLY.into());
            }
            _ => {
                let talker = self.desk_talker(caller)?;
                if talker.is_some() && self.desk_posts() == crate::runtime::desk::DeskPosts::Off {
                    return Err(crate::access::BOT_OFF.into());
                }
                self.desk_talk_bot(talker.as_ref(), bot.as_deref())?
                    .ok_or("desk_search_bot")?
            }
        };
        if self.desk.bots.unreadable.is_some() {
            return Err("desk_bots_unreadable".into());
        }
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable".into());
        }
        let mut lines: Vec<_> = self.desk.threads.history(&bot).collect();
        lines.sort_unstable_by_key(|line| std::cmp::Reverse((line.last_at_ms, line.number)));
        let mut position = Position::default();
        if let Some(cursor) = cursor {
            let cursor = Cursor::parse(cursor)?;
            let at = lines
                .iter()
                .position(|line| line.number == cursor.thread && line.last_at_ms == cursor.moved)
                .ok_or(BAD_CURSOR)?;
            lines.drain(..at);
            position = cursor.position;
        }
        let cursor_at = |line: &crate::desk::thread_store::ThreadLine| Cursor {
            thread: line.number,
            moved: line.last_at_ms,
            position: Position::default(),
        };
        let next = lines.get(FIND_FILES).map(|line| cursor_at(line).encode());
        let records: Vec<_> = lines
            .into_iter()
            .take(FIND_FILES)
            .map(|line| {
                let record = Record {
                    number: line.number,
                    held: self.desk.threads.body(line.number).cloned().map(Box::new),
                };
                (cursor_at(line), record)
            })
            .collect();
        let dir = self.desk.threads.dir();
        let needle = words.trim().to_lowercase();
        let mut page = Page {
            bot,
            device_id: host.to_owned(),
            hits: Vec::new(),
            unreadable: Vec::new(),
            next,
        };
        Ok(DeskThreadAnswer::finding(Box::new(move || {
            let mut budget = Budget::default();
            for (mut cursor, record) in records {
                let mut whole = true;
                let scan = Scan {
                    dir: dir.as_deref(),
                    needle: &needle,
                    stopped: &AtomicBool::new(false),
                    budget: &mut budget,
                    whole: &mut whole,
                };
                let start = Start::Search(std::mem::take(&mut position));
                let walked = record.walk(scan, start, |mut hit, at| {
                    // A migrated conversation can have a title in place of a first post.
                    if hit.item == 0 {
                        return true;
                    }
                    if page.hits.len() == DESK_THREAD_ROWS {
                        cursor.position = at;
                        return false;
                    }
                    // A row's ellipses also count towards the command's excerpt limit.
                    if hit.text.chars().count() > DESK_FOUND_CHARS {
                        hit.text = hit
                            .text
                            .chars()
                            .take(DESK_FOUND_CHARS - 1)
                            .chain(['…'])
                            .collect();
                    }
                    page.hits.push(hit);
                    true
                })?;
                if !whole {
                    page.unreadable.push(cursor.thread);
                }
                match walked {
                    Walked::Nothing => continue,
                    Walked::Until(part) => cursor.position.part = Some(part),
                    Walked::Full | Walked::Found => {}
                }
                page.next = Some(cursor.encode());
                break;
            }
            Ok(page)
        })))
    }
}
