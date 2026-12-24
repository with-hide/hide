//! One reverse walk for a branch, a fresh session and a summary.
//! Item numbers name placements. They do not order them.

use super::{Conversation, DeskItem, MAX_CARRIED_BYTES, MAX_TEXT_BYTES};
use serde::{Deserialize, Serialize};

mod evidence;

pub(crate) const SUMMARY_BYTES: usize = 8 * 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Summary {
    pub topic: Option<u64>,
    pub cover: u64,
    /// The last placement seen at the room update. Words kept verbatim
    /// between cover and seen are not fresh changes on the next turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<u64>,
    pub text: String,
}

/// Only a later eligible turn can retry. No timer owns the conversation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Retry {
    pub through: u64,
    pub at_ms: u64,
}

impl Summary {
    pub(super) fn read(value: serde_json::Value) -> Option<Self> {
        if value.is_null() {
            return None;
        }
        let summary = serde_json::from_value::<Self>(value)
            .ok()
            .filter(|s| s.cover != 0 && !s.text.trim().is_empty() && s.text.len() <= SUMMARY_BYTES);
        if summary.is_none() {
            crate::diagnostic!(
                serde_json::json!({"component":"desk","kind":"desk.summary_invalid"})
            );
        }
        summary
    }
}

/// How a handover's first line starts when words are missing from it, and
/// when it cites where its summary's sources are read.
const MISSING_AFTER: &str = "Messages missing after the summary.";
const MISSING_BEFORE: &str = "No summary. Earlier messages missing.";
const SOURCES: &str = "Sources: hide thread read ";
/// What stands in their place for a reader on another device.
const MISSING_ELSEWHERE: &str = "Earlier messages are missing and cannot be read from this device. Take no external action that depends on them; ask in your reply for what you need.";

/// Handover `carried`, written for a reader on this device, as a bot of
/// another device is given it (PRD bot-other-device): the thread it was
/// carried from is not there, so its first line names no command to read it.
pub(crate) fn elsewhere(carried: &str) -> String {
    match carried.split_once('\n') {
        Some((first, rest))
            if first.starts_with(MISSING_AFTER) || first.starts_with(MISSING_BEFORE) =>
        {
            format!("{MISSING_ELSEWHERE}\n{rest}")
        }
        Some((first, rest)) if first.starts_with(SOURCES) => rest.to_owned(),
        _ => carried.to_owned(),
    }
}

impl Conversation {
    pub(crate) fn topic(&self) -> Option<u64> {
        self.items
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::Topic { id, .. } => Some(*id),
                _ => None,
            })
            .or(self.archive.topic)
    }

    pub(crate) fn carry(&self) -> Carry {
        Carry {
            candidate: self.summary.clone().filter(|s| s.topic == self.topic()),
            ..Carry::default()
        }
    }
}

#[derive(Clone)]
pub(crate) struct Word {
    pub id: u64,
    pub author: std::borrow::Cow<'static, str>,
    pub text: String,
}

#[derive(Clone, Default)]
pub(crate) struct Carry {
    /// It is read on another device, where no command reads this thread.
    elsewhere: bool,
    candidate: Option<Summary>,
    pub summary: Option<Summary>,
    // Newest first, through the requested endpoint.
    pub words: Vec<Word>,
    pub bytes: usize,
    pub cut: bool,
}

impl Carry {
    /// False ends the walk, either at the boundary or at a missing part.
    pub(crate) fn take(&mut self, items: &[DeskItem]) -> bool {
        self.collect(items, false)
    }

    pub(crate) fn read_delta(&mut self, items: &[DeskItem]) -> bool {
        self.collect(items, true)
    }

    fn collect(&mut self, items: &[DeskItem], delta: bool) -> bool {
        for item in items.iter().rev() {
            let (author, text) = match item {
                DeskItem::Topic { .. } => return false,
                DeskItem::Notice {
                    notice: crate::model::DeskNotice::HistoryGap,
                    ..
                } => {
                    self.cut = true;
                    return false;
                }
                // A bot's call is that bot's words, never the operator's
                // (PRD bot-to-bot-talk 3), and a guest's reply its own.
                DeskItem::User {
                    text,
                    author: crate::model::DeskThreadOpener::Bot { name, .. },
                    ..
                } => (name.clone().into(), text),
                DeskItem::User { text, .. } => ("Operator".into(), text),
                DeskItem::Reply {
                    bot: Some(bot),
                    text,
                    ..
                } if !item.holds_only_its_end() => (bot.clone().into(), text),
                DeskItem::Reply { agent, text, .. } if !item.holds_only_its_end() => {
                    (agent.label(), text)
                }
                _ => continue,
            };
            if self
                .candidate
                .as_ref()
                .is_some_and(|s| s.cover == item.id())
            {
                self.summary = self.candidate.take();
                return false;
            }
            if !delta
                && !self.words.is_empty()
                && (self.cut || self.bytes + text.len() > MAX_CARRIED_BYTES)
            {
                // A draft still has to locate the stored cover by place.
                // Do not copy any more words while looking for it.
                self.cut = true;
                if self.candidate.is_none() {
                    return false;
                }
                continue;
            }
            if self.bytes + text.len() > MAX_TEXT_BYTES && !self.words.is_empty() {
                self.cut = true;
                return false;
            }
            let text = if !delta && text.len() > MAX_CARRIED_BYTES {
                self.cut = true;
                &text[text.ceil_char_boundary(text.len() - MAX_CARRIED_BYTES)..]
            } else {
                text.as_str()
            };
            self.bytes += text.len();
            self.words.push(Word {
                id: item.id(),
                author,
                text: text.to_owned(),
            });
        }
        true
    }

    pub(crate) fn fits(&self) -> bool {
        let size = self
            .words
            .iter()
            .map(|w| w.author.len() + 3 + w.text.len())
            .sum::<usize>();
        !self.cut
            && size.saturating_sub(1)
                + self.summary.as_ref().map_or(0, |s| {
                    s.text.len() + 1 + "Sources: hide thread read ".len() + 20 + 1
                })
                <= MAX_CARRIED_BYTES
    }

    pub(crate) fn bytes_since(&self, at: u64) -> usize {
        self.words
            .iter()
            .take_while(|w| w.id != at)
            .map(|w| w.text.len())
            .sum()
    }

    /// Reserve the whole read instruction before selecting the first
    /// word. Its cursor is a placement, never an item number minus one.
    fn gap(&self, thread: u64, first: u64, partial: bool) -> String {
        if self.elsewhere {
            return format!("{MISSING_ELSEWHERE}\n");
        }
        let read = match &self.summary {
            Some(summary) => format!(
                "{MISSING_AFTER} Run hide thread read {thread} --after {} --json. While newer is true, repeat --after with the last returned item id and stop at #{thread}:{first}.",
                summary.cover
            ),
            None => format!(
                "{MISSING_BEFORE} Run hide thread read {thread} --before {first} --json. While more is true, repeat --before with the first returned item id. Stop at the latest topic or the start."
            ),
        };
        let partial = if partial {
            format!(
                " Item #{thread}:{first} is partial. Read that item too with hide thread read {thread}."
            )
        } else {
            String::new()
        };
        let end = self.words[0].id;
        format!(
            "{read}{partial} Use only items in this topic through #{thread}:{end}, in placement order. Recover restrictions, holds and source material before any external action. If unavailable, ask the operator and take no external action. You can still prepare a local draft as requested.\n"
        )
    }

    /// [`Self::finish`] for a bot of another device: the thread is not on its
    /// device, so what is missing is said and no command there can read it.
    pub(crate) fn finish_elsewhere(mut self, thread: u64) -> Option<String> {
        self.elsewhere = true;
        self.finish(thread)
    }

    pub(crate) fn finish(self, thread: u64) -> Option<String> {
        if self.words.is_empty() && self.summary.is_none() {
            return None;
        }
        let gap = !self.words.is_empty() && !self.fits();
        let summary = self
            .summary
            .as_ref()
            .map(Summary::handover)
            .unwrap_or_default();
        let mut bytes = summary.len() + usize::from(!summary.is_empty());
        if gap {
            bytes += self.gap(thread, u64::MAX, false).len();
        } else if self.summary.is_some() && !self.elsewhere {
            bytes += format!("{SOURCES}{thread}\n").len();
        }
        let mut count = 0;
        for word in &self.words {
            let size = word.author.len() + 2 + word.text.len() + usize::from(count != 0);
            if bytes + size > MAX_CARRIED_BYTES {
                break;
            }
            bytes += size;
            count += 1;
        }
        let partial = count == 0 && !self.words.is_empty();
        if partial {
            count = 1;
        }
        let mut out = if gap {
            self.gap(thread, self.words[count - 1].id, partial)
        } else if self.summary.is_some() && !self.elsewhere {
            format!("{SOURCES}{thread}\n")
        } else {
            String::new()
        };
        if !summary.is_empty() {
            out.push_str(&summary);
            if count != 0 {
                out.push('\n');
            }
        }
        for (i, word) in self.words[..count].iter().rev().enumerate() {
            if i != 0 {
                out.push('\n');
            }
            out.push_str(&word.author);
            out.push_str(": ");
            let cut = word.text.ceil_char_boundary(
                (out.len() + word.text.len()).saturating_sub(MAX_CARRIED_BYTES),
            );
            out.push_str(&word.text[cut..]);
        }
        Some(out)
    }
}
