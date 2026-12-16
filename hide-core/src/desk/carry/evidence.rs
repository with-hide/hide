//! Select a bounded, contiguous prefix and accept only lines with evidence.
use super::{Carry, MAX_CARRIED_BYTES, SUMMARY_BYTES, Summary, Word};
use crate::labels::analysis::mask;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Line {
    item: String,
    text: String,
    quote: String,
}

impl Carry {
    // Preserve recent placements in both kinds of conversation. Consume
    // oldest first, one request per eligible turn, never a loop of calls.
    fn prefix(&self) -> &[Word] {
        let mut bytes = 0;
        let mut recent = 0;
        for word in &self.words {
            bytes += word.text.len() + word.author.len() + 3;
            if recent > 0 && bytes > MAX_CARRIED_BYTES / 2 {
                break;
            }
            recent += 1;
        }
        let older = &self.words[recent..];
        bytes = 0;
        let mut start = older.len();
        for word in older.iter().rev() {
            bytes += word.text.len();
            if start < older.len() && bytes > MAX_CARRIED_BYTES {
                break;
            }
            start -= 1;
        }
        &older[start..]
    }

    pub(crate) fn summarize(
        &self,
        thread: u64,
        topic: Option<u64>,
        ask: impl FnOnce(String, Value, u64) -> Result<Value, &'static str>,
    ) -> Result<Summary, &'static str> {
        let delta = self.prefix();
        let cover = delta.first().ok_or("no_prefix")?.id;
        let previous = self.summary.as_ref().map(|s| mask(&s.text));
        let mut messages = Vec::new();
        for word in delta.iter().rev() {
            let words = mask(&word.text);
            let item = word.id.to_string();
            if words.len() > MAX_CARRIED_BYTES {
                // A single long reply must not block all later updates.
                // Keep excerpts separate so a quote cannot span the gap.
                let half = MAX_CARRIED_BYTES / 2;
                let head = &words[..words.floor_char_boundary(half)];
                let tail = &words[words.ceil_char_boundary(words.len() - half)..];
                messages
                    .push(json!({"item":item,"author":word.author,"words":head,"excerpt":"start"}));
                messages
                    .push(json!({"item":item,"author":word.author,"words":tail,"excerpt":"end"}));
            } else {
                messages.push(json!({"item":item,"author":word.author,"words":words}));
            }
        }
        let input =
            json!({"previous":previous,"messages":messages,"earlier_missing":self.cut}).to_string();
        let schema = json!({
            "type":"object","required":["lines"],"additionalProperties":false,
            "properties":{"lines":{"type":"array","items":{
                "type":"object","additionalProperties":false,"required":["item","text","quote"],
                "properties":{"item":{"type":"string"},"text":{"type":"string"},"quote":{"type":"string"}}
            }}}
        });
        let answer = ask(input, schema, cover)?;
        let mut text = String::new();
        let mut accepted = false;
        for line in answer["lines"].as_array().ok_or("invalid_answer")? {
            let Ok(line) = serde_json::from_value::<Line>(line.clone()) else {
                continue;
            };
            let Ok(item) = line.item.parse::<u64>() else {
                continue;
            };
            let source = format!("#{thread}:{item} ");
            let quote = line.quote.trim();
            let old: Vec<_> = previous
                .as_deref()
                .unwrap_or_default()
                .lines()
                .filter(|s| s.starts_with(&source))
                .collect();
            let valid = !quote.is_empty()
                && !quote.contains(['\r', '\n'])
                && !line.text.contains(['\r', '\n'])
                && (messages.iter().any(|m| {
                    m["item"] == line.item
                        && m["words"]
                            .as_str()
                            .is_some_and(|words| words.contains(quote))
                }) || old.iter().any(|s| {
                    s.split_once(" “")
                        .and_then(|(_, words)| words.strip_suffix('”'))
                        == Some(quote)
                }));
            if valid {
                // A later update must never cite the generated description.
                let description = mask(&line.text).replace('“', "\"");
                append(&mut text, &format!("{source}{description} “{quote}”"))?;
                accepted = true;
            } else {
                // An imprecise rewrite cannot erase an earlier restriction.
                for original in old {
                    append(&mut text, original)?;
                }
            }
        }
        if !accepted {
            return Err("uncited");
        }
        Ok(Summary {
            topic,
            cover,
            seen: self.words.first().map(|w| w.id),
            text,
        })
    }
}

fn append(text: &mut String, line: &str) -> Result<(), &'static str> {
    if text.lines().any(|prior| prior == line) {
        return Ok(());
    }
    if text.len() + usize::from(!text.is_empty()) + line.len() > SUMMARY_BYTES {
        return Err("oversize");
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(line);
    Ok(())
}
