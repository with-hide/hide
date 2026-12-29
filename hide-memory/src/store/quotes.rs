//! The operator's words a card comes from, kept beside its source. A source
//! names an event of a session file, and the agent runtimes delete those
//! files (Claude Code after 30 days), so without the words a card outlives
//! every way to check it: whether a rule was meant for one task, or which of
//! two cards was said last and how.
//!
//! The analysis hands them over with the card, since it holds the event. A
//! source from before that, or a card whose words were not kept, is read
//! once more from its session file while the file is there
//! ([`MemoryStore::unquoted_session`]). They stay in this store: `hide memory
//! show` prints them, and nothing here sends them anywhere.

use super::hold::stored_line;
use super::*;
use crate::matcher::{COMPARISON_TERM_LIMIT, CardTerms, Query};
use std::collections::BTreeSet;

/// The most one source keeps, in characters: the few sentences a card rests
/// on, never a copy of the message.
pub const QUOTE_LIMIT_CHARS: usize = 300;
/// Where the kept sentences leave some of the message out.
const GAP: &str = " … ";

/// Finds the sources whose words were not looked for yet, so a pass with
/// none left reads nothing.
pub(super) const INDEX: &str = "CREATE INDEX IF NOT EXISTS memory_sources_unquoted ON memory_sources(item_id) WHERE human=1 AND quote IS NULL;";

/// The operator's words at one source, as the analysis hands them over.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedWords")]
pub struct SourceWords {
    /// [`words_digest`] of the whole message.
    pub digest: String,
    /// Its sentences the card comes from ([`quote`]).
    pub quote: Option<String>,
}

impl From<String> for SourceWords {
    fn from(digest: String) -> Self {
        Self {
            digest,
            quote: None,
        }
    }
}

/// A proposal an earlier build saved holds the digest alone.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedWords {
    Digest(String),
    Words {
        digest: String,
        quote: Option<String>,
    },
}

impl From<SavedWords> for SourceWords {
    fn from(saved: SavedWords) -> Self {
        match saved {
            SavedWords::Digest(digest) => digest.into(),
            SavedWords::Words { digest, quote } => Self { digest, quote },
        }
    }
}

/// The sentences of `said` the card `title` and `body` comes from, on one
/// line of at most [`QUOTE_LIMIT_CHARS`] with its secrets masked: a short
/// message whole, a longer one by the sentences that share the most words with
/// the card, in the order they were said. Markup is left as typed; what gives
/// the words to an agent escapes it.
pub fn quote(said: &str, title: &str, body: &str) -> String {
    let visible = said
        .chars()
        .filter(|character| !crate::is_invisible(*character))
        .collect::<String>();
    // Masked whole: a key's lines are one secret, and a sentence is not.
    let masked = redact(&visible).text;
    let sentences = sentences(&masked);
    let length = |index: &usize| sentences[*index].chars().count();
    let all = (0..sentences.len()).collect::<BTreeSet<_>>();
    if all.iter().map(|index| length(index) + 1).sum::<usize>() <= QUOTE_LIMIT_CHARS + 1 {
        return stored_line(&joined(&sentences, &all), QUOTE_LIMIT_CHARS);
    }
    let card = Query::with_limit(&format!("{title}\n{body}"), COMPARISON_TERM_LIMIT);
    let mut ranked = sentences
        .iter()
        .enumerate()
        .map(|(index, sentence)| (card.score(&CardTerms::new(sentence, &[])), index))
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| right.0.total_cmp(&left.0).then(left.1.cmp(&right.1)));
    let mut kept = BTreeSet::new();
    let mut room = QUOTE_LIMIT_CHARS;
    for (score, index) in ranked {
        let cost = length(&index) + GAP.chars().count();
        if kept.is_empty() {
            // The best sentence is kept even when it is cut.
            kept.insert(index);
            room = room.saturating_sub(cost);
        } else if score > 0.0 && cost <= room {
            kept.insert(index);
            room -= cost;
        }
    }
    stored_line(&joined(&sentences, &kept), QUOTE_LIMIT_CHARS)
}

/// How long a stretch with no full stop may be before it is cut at a space,
/// so the end of a long line typed without one can be chosen too.
const SENTENCE_CHARS: usize = 100;

/// The text's sentences: a line, or a part of one up to its full stop,
/// question or exclamation mark, or to the first space past
/// [`SENTENCE_CHARS`].
fn sentences(text: &str) -> Vec<&str> {
    text.lines()
        .flat_map(|line| {
            let mut parts = Vec::new();
            let (mut start, mut length) = (0, 0);
            let mut ended = false;
            for (at, character) in line.char_indices() {
                if (ended || length >= SENTENCE_CHARS) && character.is_whitespace() {
                    parts.push(&line[start..at]);
                    (start, length) = (at, 0);
                }
                length += 1;
                ended = matches!(character, '.' | '?' | '!' | '。' | '？' | '！');
            }
            parts.push(&line[start..]);
            parts
        })
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
        .collect()
}

fn joined(sentences: &[&str], kept: &BTreeSet<usize>) -> String {
    let mut text = String::new();
    let mut previous = None;
    for index in kept {
        match previous {
            Some(previous) if previous + 1 == *index => text.push(' '),
            Some(_) => text.push_str(GAP),
            None => {}
        }
        text.push_str(sentences[*index]);
        previous = Some(*index);
    }
    text
}

/// One session whose operator words some cards still lack.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnquotedSession {
    pub provider: String,
    pub session_id: String,
    pub sources: Vec<UnquotedSource>,
}

/// One of its sources, with the card the words are kept for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnquotedSource {
    pub item_id: String,
    pub event_offset: u64,
    pub content_hash: String,
    pub title: String,
    pub body: String,
}

impl MemoryStore {
    /// The session said longest ago that an active card's operator words were
    /// not read from yet, since its file goes first, of the ones `reads`
    /// (by provider and session id) says can be read now; none when every one
    /// was.
    pub fn unquoted_session(
        &self,
        project_id: &str,
        reads: impl Fn(&str, &str) -> bool,
    ) -> Result<Option<UnquotedSession>, MemoryError> {
        const UNQUOTED: &str = "FROM memory_sources s JOIN memory_items i ON i.id=s.item_id \
             JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision \
             WHERE s.human=1 AND s.quote IS NULL AND i.project_id=?1 AND i.lifecycle='active' AND s.provider!=?2";
        let waiting = self
            .connection
            .prepare(&format!("SELECT s.provider,s.session_id {UNQUOTED} GROUP BY s.provider,s.session_id ORDER BY MIN(COALESCE(s.at_ms,0)),s.provider,s.session_id"))?
            .query_map(params![project_id, crate::HAND_ADDED_PROVIDER], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let Some((provider, session_id)) = waiting
            .into_iter()
            .find(|(provider, session)| reads(provider, session))
        else {
            return Ok(None);
        };
        let mut statement = self.connection.prepare(&format!(
            "SELECT s.item_id,s.event_offset,s.content_hash,r.title,r.body {UNQUOTED} AND s.provider=?3 AND s.session_id=?4 ORDER BY s.event_offset,s.item_id"
        ))?;
        let sources = statement
            .query_map(
                params![project_id, crate::HAND_ADDED_PROVIDER, provider, session_id],
                |row| {
                    Ok(UnquotedSource {
                        item_id: row.get(0)?,
                        event_offset: row.get(1)?,
                        content_hash: row.get(2)?,
                        title: row.get(3)?,
                        body: row.get(4)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some(UnquotedSession {
            provider,
            session_id,
            sources,
        }))
    }

    /// Keeps what reading `session` gave each of its sources: `said` answers
    /// the operator's message at an offset, and a source it has none for is
    /// not looked for again. Answers how many got their words.
    pub fn keep_quotes(
        &mut self,
        session: &UnquotedSession,
        said: impl Fn(u64) -> Option<String>,
    ) -> Result<usize, MemoryError> {
        self.require_writer()?;
        let transaction = self.connection.transaction()?;
        let mut kept = 0;
        for source in &session.sources {
            let words = said(source.event_offset)
                .map(|said| quote(&said, &source.title, &source.body))
                .unwrap_or_default();
            kept += usize::from(!words.is_empty());
            transaction.execute(
                "UPDATE memory_sources SET quote=?1 WHERE item_id=?2 AND provider=?3 AND session_id=?4 AND event_offset=?5 AND content_hash=?6 AND human=1",
                params![
                    words,
                    source.item_id,
                    session.provider,
                    session.session_id,
                    source.event_offset,
                    source.content_hash
                ],
            )?;
        }
        transaction.commit()?;
        Ok(kept)
    }
}

/// Adds the column and its index, unless another opener did while this one
/// waited for the write lock.
pub(super) fn migrate_version_twenty_six(connection: &Connection) -> Result<(), MemoryError> {
    connection.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| -> Result<(), MemoryError> {
        let actual: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match actual {
            26 => {
                // A store a test took back a version has the column already.
                let has: bool = connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('memory_sources') WHERE name='quote')",
                    [],
                    |row| row.get(0),
                )?;
                if !has {
                    connection
                        .execute_batch("ALTER TABLE memory_sources ADD COLUMN quote TEXT;")?;
                }
                connection.execute_batch(&format!("{INDEX} PRAGMA user_version=27;"))?;
                Ok(())
            }
            27..=SCHEMA_VERSION => Ok(()),
            found => Err(MemoryError::WrongSchema {
                found,
                expected: SCHEMA_VERSION,
            }),
        }
    })();
    match result {
        Ok(()) => connection.execute_batch("COMMIT")?,
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK");
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::upkeep::tests::{card, id_of, store};
    use super::*;
    use crate::CandidateKind;

    #[test]
    fn a_short_message_is_kept_whole_and_a_long_one_by_the_sentences_the_card_comes_from() {
        assert_eq!(
            quote("ㅇㅇ 초록 되면\n머지해", "CI가 초록이면 PR 머지", ""),
            "ㅇㅇ 초록 되면 머지해"
        );
        // A mission's brief whose last line became a rule for every task.
        let brief = format!(
            "이 일을 미션으로 진행해 주세요. 스레드 세션이 직접 지휘합니다.\n{}\n머지는 운영자가 정한다. 끝나면 알려 주세요.",
            "화면 목업과 결정 문서를 먼저 읽고 단계마다 검증 기록을 남긴다. ".repeat(20)
        );
        let kept = quote(
            &brief,
            "머지 시점은 운영자가 정함",
            "CI가 통과해도 머지 여부는 운영자에게 확인한다.",
        );
        assert!(kept.contains("머지는 운영자가 정한다."), "{kept}");
        assert!(kept.chars().count() <= QUOTE_LIMIT_CHARS, "{kept}");
        // Typed in one breath, with no full stop to cut at.
        let breath = quote(
            &format!(
                "{} 그리고 머지는 내가 직접 할게",
                "이거 화면 좀 더 다듬고 간격도 맞추고 ".repeat(20)
            ),
            "머지는 운영자가 직접",
            "",
        );
        assert!(breath.contains("머지는 내가 직접 할게"), "{breath}");
        // Nothing in common, such as words in another language: its beginning.
        let other = quote(&"All of it is in English here. ".repeat(30), "제목", "본문");
        assert!(
            other.starts_with("All of it is in English here."),
            "{other}"
        );
    }

    #[test]
    fn kept_words_carry_no_secret_and_no_character_no_one_sees() {
        let kept = quote(
            "토큰은 sk-live\u{200b}value1234567890abcdef 이고 Hide & Peek은 이렇게 써\u{202e}줘",
            "토큰",
            "",
        );
        assert!(!kept.contains("1234567890abcdef"), "{kept}");
        assert!(!kept.contains(['\u{200b}', '\u{202e}']), "{kept}");
        assert!(kept.ends_with("이고 Hide & Peek은 이렇게 써줘"), "{kept}");
    }

    #[test]
    fn a_session_said_longest_ago_is_asked_for_first_and_each_source_once() {
        let (_dir, mut store) = store();
        let newer = card(
            &mut store,
            "b1",
            "newer",
            CandidateKind::Rule,
            "Merge on green",
            200,
        );
        let older = card(
            &mut store,
            "b2",
            "older",
            CandidateKind::Rule,
            "Answer in Korean",
            100,
        );
        let quotes = |store: &MemoryStore, number| {
            store
                .detail("p", &id_of(store, number))
                .unwrap()
                .sources
                .into_iter()
                .map(|source| source.quote)
                .collect::<Vec<_>>()
        };

        // A node of an earlier build reads none of this agent's sessions:
        // they wait for it, never given up.
        assert_eq!(
            store
                .unquoted_session("p", |agent, _| agent != "claude")
                .unwrap(),
            None
        );
        let session = store.unquoted_session("p", |_, _| true).unwrap().unwrap();
        assert_eq!(session.session_id, "older");
        let kept = store
            .keep_quotes(&session, |offset| {
                (offset == 1).then(|| "한국어로 답해".to_owned())
            })
            .unwrap();
        assert_eq!(kept, 1);
        assert_eq!(quotes(&store, older), [Some("한국어로 답해".to_owned())]);

        // Its file is gone: it has no words, and is not asked for again.
        let session = store.unquoted_session("p", |_, _| true).unwrap().unwrap();
        assert_eq!(session.session_id, "newer");
        assert_eq!(store.keep_quotes(&session, |_| None).unwrap(), 0);
        assert_eq!(quotes(&store, newer), [None]);
        assert_eq!(store.unquoted_session("p", |_, _| true).unwrap(), None);
    }

    #[test]
    fn a_version_twenty_six_store_keeps_its_cards_and_asks_for_their_words() {
        let (dir, mut store) = store();
        card(
            &mut store,
            "b1",
            "s1",
            CandidateKind::Rule,
            "Merge on green",
            100,
        );
        store
            .connection
            .execute_batch("DROP INDEX memory_sources_unquoted; ALTER TABLE memory_sources DROP COLUMN quote; PRAGMA user_version=26;")
            .unwrap();
        drop(store);

        let store = MemoryStore::open(&dir.path().join("memory.sqlite3")).unwrap();
        let session = store.unquoted_session("p", |_, _| true).unwrap().unwrap();
        assert_eq!(session.session_id, "s1");
        assert_eq!(session.sources[0].title, "Merge on green");
    }

    #[test]
    fn a_proposal_an_earlier_build_saved_reads_its_digest() {
        let saved: SourceWords = serde_json::from_str("\"abc\"").unwrap();
        assert_eq!(saved, "abc".to_owned().into());
        let now = SourceWords {
            digest: "abc".into(),
            quote: Some("머지해".into()),
        };
        let written = serde_json::to_string(&now).unwrap();
        assert_eq!(serde_json::from_str::<SourceWords>(&written).unwrap(), now);
    }
}
