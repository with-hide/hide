//! One reverse walk for a branch, a fresh session and a summary.
//! Item numbers name placements. They do not order them.

use super::{Conversation, DeskItem, MAX_CARRIED_BYTES, MAX_TEXT_BYTES};
use serde::{Deserialize, Serialize};

pub(crate) const SUMMARY_BYTES: usize = 8 * 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Summary {
    pub topic: Option<u64>,
    pub cover: u64,
    pub text: String,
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
            if self.bytes + text.len() > MAX_TEXT_BYTES && !self.words.is_empty() {
                self.cut = true;
                return false;
            }
            self.bytes += text.len();
            self.words.push(Word {
                id: item.id(),
                author,
                text: text.clone(),
            });
            if !delta && self.candidate.is_none() && self.bytes >= MAX_CARRIED_BYTES {
                self.cut = true;
                return false;
            }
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
            && size.saturating_sub(1) + self.summary.as_ref().map_or(0, |s| s.text.len() + 1)
                <= MAX_CARRIED_BYTES
    }

    pub(crate) fn finish(self, earlier: Option<u64>) -> Option<String> {
        if self.words.is_empty() && self.summary.is_none() {
            return None;
        }
        let mut out = earlier
            .map(|n| format!("Earlier messages: hide thread read {n}\n"))
            .unwrap_or_default();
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

#[derive(Deserialize)]
struct Answer {
    lines: Vec<Line>,
}

#[derive(Deserialize)]
struct Line {
    item: String,
    text: String,
    quote: String,
}

impl Carry {
    /// Keep a recent suffix verbatim for a work handover. A room checkpoint
    /// consumes the full delta so a short next turn cannot trigger it again.
    pub(crate) fn summarize(
        &self,
        thread: u64,
        topic: Option<u64>,
        work: bool,
        ask: impl FnOnce(String, serde_json::Value, u64) -> Option<serde_json::Value>,
    ) -> Option<Summary> {
        use crate::labels::analysis::mask;
        use serde_json::json;
        let mut recent = 0;
        let mut bytes = 0;
        if work && self.words.len() > 1 {
            for word in &self.words {
                bytes += word.text.len() + word.author.len() + 3;
                if recent > 0 && bytes > MAX_CARRIED_BYTES / 2 {
                    break;
                }
                recent += 1;
            }
        }
        let delta = self.words.get(recent..)?;
        let cover = delta.first()?.id;
        let previous = self.summary.as_ref().map(|s| mask(&s.text));
        let messages: Vec<_> = delta.iter().rev().map(|word| {
            json!({"item":word.id.to_string(),"author":word.author,"words":mask(&word.text)})
        }).collect();
        let input =
            json!({"previous":previous,"messages":messages,"earlier_missing":self.cut}).to_string();
        let schema = json!({
            "type":"object","required":["lines"],"additionalProperties":false,
            "properties":{"lines":{"type":"array","items":{
                "type":"object","additionalProperties":false,"required":["item","text","quote"],
                "properties":{"item":{"type":"string"},"text":{"type":"string"},"quote":{"type":"string"}}
            }}}
        });
        let answer: Answer = serde_json::from_value(ask(input, schema, cover)?).ok()?;
        let mut text = String::new();
        for line in answer.lines {
            let item = line.item.parse::<u64>().ok()?;
            let source = format!("#{thread}:{item} ");
            let quote = line.quote.trim();
            if quote.is_empty()
                || quote.contains(['\r', '\n'])
                || line.text.contains(['\r', '\n'])
                || !(messages.iter().any(|m| {
                    m["item"] == line.item
                        && m["words"]
                            .as_str()
                            .is_some_and(|words| words.contains(quote))
                }) || previous.as_ref().is_some_and(|notes| {
                    notes.lines().any(|s| {
                        s.strip_prefix(&source)
                            .and_then(|s| s.split_once(" “"))
                            .and_then(|(_, words)| words.strip_suffix('”'))
                            == Some(quote)
                    })
                }))
            {
                return None;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            // Reserve the opening delimiter for the verbatim evidence. A
            // later update must never cite the generated description.
            let description = mask(&line.text).replace('“', "\"");
            text.push_str(&format!("{source}{description} “{quote}”"));
            if text.len() > SUMMARY_BYTES {
                return None;
            }
        }
        (!text.is_empty()).then_some(Summary { topic, cover, text })
    }
}
