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
    pub author: &'static str,
    pub text: String,
}

#[derive(Clone, Default)]
pub(crate) struct Carry {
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
                DeskItem::User { text, .. } => ("Operator", text),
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

    pub(crate) fn finish(self, thread: u64) -> Option<String> {
        if self.words.is_empty() && self.summary.is_none() {
            return None;
        }
        let fits = self.fits();
        let mut out = match &self.summary {
            Some(summary) if !fits => format!(
                "Some messages between the summary and the recent words are missing. Read them with hide thread read {thread} --after {}.\n",
                summary.cover
            ),
            Some(_) => format!("Sources: hide thread read {thread}\n"),
            None if !fits => format!("Earlier messages: hide thread read {thread}\n"),
            None => String::new(),
        };
        if let Some(summary) = self.summary {
            out.push_str(&summary.text);
            if !self.words.is_empty() {
                out.push('\n');
            }
        }
        let mut bytes = out.len();
        let mut count = 0;
        for word in &self.words {
            bytes += word.author.len() + 2 + word.text.len() + usize::from(count != 0);
            if count != 0 && bytes > MAX_CARRIED_BYTES {
                break;
            }
            count += 1;
        }
        for (i, word) in self.words[..count].iter().rev().enumerate() {
            if i != 0 {
                out.push('\n');
            }
            out.push_str(word.author);
            out.push_str(": ");
            let cut = word.text.ceil_char_boundary(
                (out.len() + word.text.len()).saturating_sub(MAX_CARRIED_BYTES),
            );
            out.push_str(&word.text[cut..]);
        }
        Some(out)
    }
}
