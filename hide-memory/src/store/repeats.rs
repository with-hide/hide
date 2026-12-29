//! The operator's repeated requests (PRD memory-self-improve D-14, D-37,
//! D-46): what the operator asks for every time, named by its meaning by the
//! same analysis call that writes cards, kept as the operator's words that
//! said it, by session and event. Hide AI 제안 scores them; Memory only keeps
//! them, bounded.

use super::*;

/// The most rows a Project keeps, and one meaning keeps; a write past either
/// keeps nothing more and is reported (B33).
pub const REPEAT_LIMIT: u64 = 5_000;
pub const REPEAT_MEANING_LIMIT: u64 = 200;
/// A meaning's name, in characters (D-44).
pub const MEANING_CHARS: usize = 40;
/// The proposed instruction line, in characters.
pub const LINE_CHARS: usize = 200;
/// The most repeat groups one analysis answer carries (D-44).
pub const REPEATS_PER_ANSWER: usize = 5;

/// Where a repeated request belongs (D-06): the operator's personal taste,
/// for the Hide global instruction, or this Project's way of working, for its
/// documents, skills and checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatScope {
    Personal,
    Project,
}

impl RepeatScope {
    fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Project => "project",
        }
    }

    fn parse(value: &str) -> Self {
        if value == "personal" {
            Self::Personal
        } else {
            Self::Project
        }
    }
}

/// One repeated request the analysis found in a batch, with the operator's
/// words that said it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RepeatRequest {
    pub meaning: String,
    pub scope: RepeatScope,
    /// A procedure, which a skill holds, rather than a rule (D-20).
    pub procedure: bool,
    /// The rule or preference card that says the same, whose own sessions
    /// count too (D-46).
    pub target_id: Option<String>,
    /// The one line a fix would write.
    pub line: String,
    /// The operator's events that said it: offset, when, and the words'
    /// digest. Only `human` events reach here; the caller drops the rest.
    pub sources: Vec<(u64, u64, Option<String>)>,
}

/// One time the operator said a repeated request, as scoring reads it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RepeatSource {
    pub meaning: String,
    pub scope: RepeatScope,
    pub procedure: bool,
    pub line: String,
    /// The card that says the same, by number.
    pub card: Option<u64>,
    /// `provider:session`.
    pub session: String,
    pub event_offset: u64,
    pub at_unix_ms: u64,
    /// The words' digest, so the same words said again (a re-read, a fork's
    /// copy) count once (D-37).
    pub words: Option<String>,
    pub session_started_unix_ms: Option<u64>,
    /// The source is the card's, not the analysis's repeat (D-46).
    pub from_card: bool,
}

/// A card's text as a line Hide could add to its global instruction, or
/// none when [`clean`] would not keep it (PRD memory-self-improve B18).
pub fn instruction_line(text: &str) -> Option<String> {
    clean(text, LINE_CHARS)
}

/// A meaning or line as kept, or none when it cannot be: empty, too long,
/// carrying markup, a character no one would see, or a secret. The line may
/// become the Hide global instruction every session is given.
fn clean(text: &str, limit: usize) -> Option<String> {
    plain_line(text, limit).filter(|text| !text.contains(['<', '>']))
}

/// One line as kept, or none for an empty or too long one, one with a
/// character no one would see, or a secret. It may hold markup, such as a
/// shell's `</dev/null`, so only a reader that escapes it may be given it.
pub(crate) fn plain_line(text: &str, limit: usize) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()
        && text.chars().count() <= limit
        && !text
            .chars()
            .any(|character| character.is_control() || crate::is_invisible(character))
        && !redact(&text).contains_secret_candidate)
        .then_some(text)
}

/// Writes the batch's repeated requests in its transaction; answers how many
/// sources were left out at a cap, and the meanings it kept any under.
pub(super) fn record(
    transaction: &Transaction<'_>,
    batch: &AnalysisBatch,
    repeats: &[RepeatRequest],
) -> Result<(usize, Vec<String>), MemoryError> {
    let mut left_out = 0;
    let mut kept = Vec::new();
    for repeat in repeats.iter().take(REPEATS_PER_ANSWER) {
        let (Some(meaning), Some(line)) = (
            clean(&repeat.meaning, MEANING_CHARS),
            clean(&repeat.line, LINE_CHARS),
        ) else {
            left_out += repeat.sources.len();
            continue;
        };
        let target = match &repeat.target_id {
            Some(id) => transaction
                .query_row(
                    "SELECT i.id FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision WHERE i.id=?1 AND i.project_id=?2 AND r.kind IN('rule','preference')",
                    params![id, batch.project_id],
                    |row| row.get::<_, String>(0),
                )
                .optional()?,
            None => None,
        };
        for (offset, at, words) in &repeat.sources {
            let (all, this): (u64, u64) = transaction.query_row(
                "SELECT COUNT(*),COUNT(*) FILTER (WHERE meaning=?2) FROM repeat_requests WHERE project_id=?1",
                params![batch.project_id, meaning],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            if all >= REPEAT_LIMIT || this >= REPEAT_MEANING_LIMIT {
                left_out += 1;
                continue;
            }
            transaction.execute(
                "INSERT INTO repeat_requests(project_id,meaning,scope,procedure,item_id,line,provider,session_id,event_offset,words,at_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) \
                 ON CONFLICT(project_id,meaning,provider,session_id,event_offset) DO UPDATE SET scope=excluded.scope,procedure=excluded.procedure,item_id=COALESCE(excluded.item_id,item_id),line=excluded.line",
                params![
                    batch.project_id,
                    meaning,
                    repeat.scope.as_str(),
                    repeat.procedure,
                    target,
                    line,
                    batch.provider,
                    batch.session_id,
                    offset,
                    words,
                    at
                ],
            )?;
            if !kept.contains(&meaning) {
                kept.push(meaning.clone());
            }
        }
    }
    Ok((left_out, kept))
}

impl MemoryStore {
    /// Every repeated request of a Project, with the operator's words behind
    /// the cards that say the same (D-46), oldest first. Sources of a card
    /// count only for its current text, as everywhere else.
    pub fn repeat_sources(&self, project_id: &str) -> Result<Vec<RepeatSource>, MemoryError> {
        let mut statement = self.connection.prepare(
            "SELECT q.meaning,q.scope,q.procedure,q.line,i.number,q.provider||':'||q.session_id,q.event_offset,q.at_ms,q.words,ss.started_at_ms FROM repeat_requests q \
             LEFT JOIN memory_items i ON i.id=q.item_id AND i.lifecycle='active' \
             LEFT JOIN session_sources ss ON ss.project_id=q.project_id AND ss.provider=q.provider AND ss.id=q.session_id \
             WHERE q.project_id=?1 ORDER BY q.at_ms,q.provider,q.session_id,q.event_offset",
        )?;
        let mut sources = statement
            .query_map([project_id], |row| {
                Ok(RepeatSource {
                    meaning: row.get(0)?,
                    scope: RepeatScope::parse(&row.get::<_, String>(1)?),
                    procedure: row.get(2)?,
                    line: row.get(3)?,
                    card: row.get(4)?,
                    session: row.get(5)?,
                    event_offset: row.get(6)?,
                    at_unix_ms: row.get(7)?,
                    words: row.get(8)?,
                    session_started_unix_ms: row.get(9)?,
                    from_card: false,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // The card's own operator sources, under the same meaning as the
        // repeat that named it.
        let named = sources
            .iter()
            .filter_map(|source| source.card.map(|card| (card, source.clone())))
            .collect::<BTreeMap<_, _>>();
        let mut statement = self.connection.prepare(
            "SELECT s.provider||':'||s.session_id,s.event_offset,COALESCE(s.at_ms,r.created_at_ms),s.words,ss.started_at_ms FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision \
             JOIN memory_sources s ON s.item_id=i.id AND s.human=1 JOIN memory_revisions v ON v.item_id=s.item_id AND v.revision=s.revision AND v.body=r.body \
             LEFT JOIN session_sources ss ON ss.project_id=i.project_id AND ss.provider=s.provider AND ss.id=s.session_id \
             WHERE i.project_id=?1 AND i.number=?2 AND i.lifecycle='active'",
        )?;
        for (card, repeat) in named {
            let rows = statement
                .query_map(params![project_id, card], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, u64>(1)?,
                        row.get::<_, u64>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<u64>>(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (session, offset, at, words, started) in rows {
                sources.push(RepeatSource {
                    session,
                    event_offset: offset,
                    at_unix_ms: at,
                    words,
                    session_started_unix_ms: started,
                    from_card: true,
                    ..repeat.clone()
                });
            }
        }
        Ok(sources)
    }

    /// The active cards whose operator words include any of `offsets` in
    /// `session` (`provider:session`): a repeat's turns that also made or
    /// confirmed a card, which raise no correction of their own (D-37).
    pub fn cards_said_at(
        &self,
        project_id: &str,
        session: &str,
        offsets: &[u64],
    ) -> Result<std::collections::BTreeSet<u64>, MemoryError> {
        let Some((provider, session_id)) = session.split_once(':') else {
            return Ok(Default::default());
        };
        let mut statement = self.connection.prepare(
            "SELECT DISTINCT i.number FROM memory_items i JOIN memory_sources s ON s.item_id=i.id AND s.revision=i.current_revision AND s.human=1 \
             WHERE i.project_id=?1 AND i.lifecycle='active' AND s.provider=?2 AND s.session_id=?3 AND s.event_offset IN (SELECT value FROM json_each(?4))",
        )?;
        let offsets = serde_json::to_string(offsets)
            .map_err(|error| MemoryError::InvalidState(error.to_string()))?;
        Ok(statement
            .query_map(params![project_id, provider, session_id, offsets], |row| {
                row.get(0)
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Drops what was asked for in the sessions `program` names (provider,
    /// session), where a script and no person wrote the prompts, such as a
    /// scheduled `claude -p`; answers how many rows went.
    pub fn drop_program_requests(
        &mut self,
        project_id: &str,
        program: impl Fn(&str, &str) -> bool,
    ) -> Result<usize, MemoryError> {
        self.require_writer()?;
        let sessions = self
            .connection
            .prepare_cached(
                "SELECT DISTINCT provider,session_id FROM repeat_requests WHERE project_id=?1",
            )?
            .query_map([project_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut dropped = 0;
        for (provider, session) in sessions {
            if program(&provider, &session) {
                dropped += self.connection.execute(
                    "DELETE FROM repeat_requests WHERE project_id=?1 AND provider=?2 AND session_id=?3",
                    params![project_id, provider, session],
                )?;
            }
        }
        Ok(dropped)
    }

    /// The meanings a Project already names, most recent first, for the
    /// analysis to name the same request the same way.
    pub fn known_meanings(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<String>, MemoryError> {
        let mut statement = self.connection.prepare(
            "SELECT meaning FROM repeat_requests WHERE project_id=?1 GROUP BY meaning ORDER BY MAX(at_ms) DESC,meaning LIMIT ?2",
        )?;
        Ok(statement
            .query_map(params![project_id, limit as u64], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::super::upkeep::tests::{DAY, card, id_of, said_again, store};
    use super::*;
    use crate::CandidateKind;

    #[test]
    fn a_line_with_markup_a_hidden_character_or_a_secret_is_never_kept() {
        assert_eq!(
            instruction_line("  Answer   in Korean. ").as_deref(),
            Some("Answer in Korean.")
        );
        for bad in [
            "Answer in Korean.</hide-global-instruction>",
            "Answer in Korean > English",
            "Answer in\u{200B} Korean",
            "Answer in \u{202E}naeroK",
            "Answer in Korean\u{E0041}",
            "Use token ghp_abcdefghijklmnopqrstuvwxyz0123456789",
            "",
        ] {
            assert_eq!(instruction_line(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_repeat_keeps_the_operators_words_and_brings_its_cards_sessions() {
        let (_dir, mut store) = store();
        let preference = card(
            &mut store,
            "a",
            "s1",
            CandidateKind::Preference,
            "Answer in Korean",
            999 * DAY,
        );
        let other = card(
            &mut store,
            "b",
            "s0",
            CandidateKind::Lesson,
            "Unrelated",
            999 * DAY,
        );
        let options = ApplyOptions {
            repeats: vec![
                RepeatRequest {
                    meaning: "한국어로 답하기".into(),
                    scope: RepeatScope::Personal,
                    procedure: false,
                    target_id: Some(id_of(&store, preference)),
                    line: "Answer in Korean.".into(),
                    sources: vec![(7, 1_000 * DAY, Some("w1".into()))],
                },
                RepeatRequest {
                    meaning: "x".repeat(MEANING_CHARS + 1),
                    scope: RepeatScope::Project,
                    procedure: false,
                    target_id: None,
                    line: "Too long a meaning".into(),
                    sources: vec![(8, 1_000 * DAY, None)],
                },
            ],
            ..ApplyOptions::default()
        };
        let summary = said_again(&mut store, "r1", "s2", other, 1, &[], &options);
        assert_eq!(summary.repeats_left_out, 1);
        let sources = store.repeat_sources("p").unwrap();
        let sessions = sources
            .iter()
            .map(|source| (source.session.as_str(), source.from_card))
            .collect::<Vec<_>>();
        assert_eq!(sessions, [("claude:s2", false), ("claude:s1", true)]);
        assert!(sources.iter().all(|source| source.card == Some(preference)));
        assert_eq!(store.known_meanings("p", 10).unwrap(), ["한국어로 답하기"]);
    }

    /// `asks` are what the operator asked for, each a meaning, a session, the
    /// words' digest and whether it is a procedure, all said by the card
    /// `target`, or by none; `vehicle` is another card the batches rest on.
    fn ask(
        store: &mut MemoryStore,
        vehicle: u64,
        target: impl Into<Option<u64>>,
        asks: &[(&str, &str, &str, bool)],
    ) {
        let target = target.into().map(|number| id_of(store, number));
        for (index, (meaning, session, words, procedure)) in asks.iter().enumerate() {
            let options = ApplyOptions {
                repeats: vec![RepeatRequest {
                    meaning: (*meaning).into(),
                    scope: RepeatScope::Project,
                    procedure: *procedure,
                    target_id: target.clone(),
                    line: format!("{meaning} 하고 묻지 않는다."),
                    sources: vec![(7, now_ms(), Some((*words).into()))],
                }],
                ..ApplyOptions::default()
            };
            let batch = format!("{meaning}-{session}-{index}");
            said_again(store, &batch, session, vehicle, 1, &[], &options);
        }
    }

    /// Gives a card another text, checked, written at `at`.
    fn correct(store: &MemoryStore, number: u64, at: u64) {
        let id = id_of(store, number);
        store
            .connection
            .execute_batch(&format!(
                "INSERT INTO memory_revisions(id,item_id,revision,body,kind,lifecycle,created_at_ms,batch_id,title,verified_at_ms) VALUES('r2-{number}','{id}',2,'머지는 내가 한다','rule','active',{at},'r2','머지는 운영자',1); UPDATE memory_items SET current_revision=2 WHERE id='{id}'; UPDATE memory_fts SET body='머지는 내가 한다' WHERE item_id='{id}';"
            ))
            .unwrap();
    }

    #[test]
    fn a_correction_ends_what_was_asked_of_that_card() {
        let (_dir, mut store) = store();
        let mut cards = Vec::new();
        for title in ["Lint first", "머지 시점", "머지 승인"] {
            let rule = CandidateKind::Rule;
            cards.push(card(&mut store, title, "s0", rule, title, now_ms()));
        }
        let [lint, kept, changed] = cards[..] else {
            panic!("{cards:?}")
        };
        let first = |store: &MemoryStore| {
            let query = RetrievalQuery::session_start("p");
            let item = store.retrieve(&query).unwrap().items.remove(0);
            (item.number, item.asked)
        };
        let asks = |store: &mut MemoryStore, card: Option<u64>, sessions: &[&str]| {
            for session in sessions {
                let words = format!("words of {session}");
                ask(
                    store,
                    lint,
                    card,
                    &[("통과하면 머지", session, &words, false)],
                );
            }
        };
        asks(&mut store, Some(kept), &["s1"]);
        asks(&mut store, None, &["s2", "s3"]);
        asks(&mut store, Some(changed), &["s4", "s5", "s6"]);
        assert_eq!(first(&store), (changed, Some(6)));
        // Reversed there, the old line does not come back on the one ask of
        // the other card and the two that named none.
        correct(&store, changed, now_ms() + 1);
        assert_eq!(first(&store).1, None);
        // Asked of the other card again, it is what the operator wants still.
        asks(&mut store, Some(kept), &["s7", "s8"]);
        assert_eq!(first(&store), (kept, Some(5)));
    }

    #[test]
    fn a_request_outlives_a_change_of_a_card_it_names() {
        let (_dir, mut store) = store();
        let mut cards = Vec::new();
        for title in ["Lint first", "머지 시점", "머지 승인", "머지 순서"] {
            cards.push(card(
                &mut store,
                title,
                "s0",
                CandidateKind::Rule,
                title,
                now_ms(),
            ));
        }
        let [lint, first, second, third] = cards[..] else {
            panic!("{cards:?}")
        };
        let start = |store: &MemoryStore, asked: bool| {
            let query = RetrievalQuery {
                asked,
                ..RetrievalQuery::session_start("p")
            };
            let items = store.retrieve(&query).unwrap().items;
            items
                .into_iter()
                .map(|item| (item.number, item.asked))
                .collect::<Vec<_>>()
        };
        let say = |store: &mut MemoryStore, card: u64, session: &str| {
            let words = format!("words of {session}");
            ask(
                store,
                lint,
                card,
                &[("통과하면 머지", session, &words, false)],
            );
        };
        for session in ["s1", "s2", "s3"] {
            say(&mut store, first, session);
        }
        // The next session's words were found to say the same as another card,
        // one corrected in between: nothing the first three asked of theirs
        // changed.
        correct(&store, second, now_ms());
        say(&mut store, second, "s4");
        assert_eq!(start(&store, true)[0], (second, Some(4)));

        // Waiting to be checked again, a card is no line of its own, but what
        // was asked for still is.
        for (number, revision) in [(second, 2), (third, 1)] {
            let id = id_of(&store, number);
            assert!(store.mark_unverified(&id, revision).unwrap());
        }
        let listed = start(&store, true);
        assert_eq!(listed[0], (second, Some(4)));
        assert_eq!(listed.len(), 3, "{listed:?}");
        assert!(listed.iter().all(|(number, _)| *number != third));
        assert_eq!(start(&store, false).len(), 2);
        // Not of a card someone said is wrong or out of date.
        let id = id_of(&store, second);
        for doubt in ["recheck_at_ms", "outdated_reason"] {
            let set = |value: &str| {
                let sql = format!("UPDATE memory_items SET {doubt}={value} WHERE id='{id}'");
                store.connection.execute(&sql, []).unwrap();
            };
            set("1");
            assert!(start(&store, true).iter().all(|(_, asked)| asked.is_none()));
            set("NULL");
        }

        // Folded into a card corrected before that, which it was found to say
        // the same as by then.
        store
            .connection
            .execute("UPDATE memory_revisions SET verified_at_ms=1", [])
            .unwrap();
        let corrected = now_ms() + 1_000;
        correct(&store, third, corrected);
        let options = ApplyOptions {
            merges: vec![Merge {
                keep_id: id_of(&store, third),
                absorbed_ids: vec![id],
            }],
            ..ApplyOptions::default()
        };
        let folded = said_again(&mut store, "fold", "s9", lint, 1, &[], &options);
        assert_eq!(folded.merged, [third]);
        store
            .connection
            .execute(
                "UPDATE card_changes SET at_ms=?1 WHERE kind='merge'",
                [corrected + 1],
            )
            .unwrap();
        assert_eq!(start(&store, true)[0], (third, Some(4)));
    }

    #[test]
    fn a_session_starts_with_what_the_operator_asked_for_in_three_sessions() {
        let (_dir, mut store) = store();
        let mut cards = [
            "Lint first",
            "머지 시점",
            "Morning check",
            "Forked",
            "Twice",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, title)| {
            let batch = format!("c{index}");
            card(
                &mut store,
                &batch,
                "s0",
                CandidateKind::Rule,
                title,
                now_ms(),
            )
        });
        let (lint, merge, morning, forked, twice) = (
            cards.next().unwrap(),
            cards.next().unwrap(),
            cards.next().unwrap(),
            cards.next().unwrap(),
            cards.next().unwrap(),
        );
        drop(cards);
        let start =
            |store: &MemoryStore| store.retrieve(&RetrievalQuery::session_start("p")).unwrap();
        assert!(start(&store).items.iter().all(|item| item.asked.is_none()));

        ask(
            &mut store,
            lint,
            merge,
            &[
                ("통과하면 머지", "s1", "a", false),
                ("통과하면 머지", "s2", "b", false),
                ("통과하면 머지", "s3", "c", false),
            ],
        );
        // An automation's prompt, a message a forked session copied, and what
        // was asked for in two sessions only.
        ask(
            &mut store,
            lint,
            morning,
            &[
                ("아침 점검", "s1", "d", true),
                ("아침 점검", "s2", "e", true),
                ("아침 점검", "s3", "f", true),
            ],
        );
        ask(
            &mut store,
            lint,
            forked,
            &[
                ("같은 말", "s1", "g", false),
                ("같은 말", "s2", "g", false),
                ("같은 말", "s3", "g", false),
            ],
        );
        ask(
            &mut store,
            lint,
            twice,
            &[("두 번", "s1", "h", false), ("두 번", "s2", "i", false)],
        );

        let index = start(&store);
        assert_eq!(index.items.len(), 5, "each card once");
        assert_eq!(
            (index.items[0].number, index.items[0].asked),
            (merge, Some(3))
        );
        assert!(index.items[1..].iter().all(|item| item.asked.is_none()));
        let context = index.context().unwrap();
        assert!(
            context.contains(&format!(
                "\nm{merge} 통과하면 머지 하고 묻지 않는다. (asked for in 3 sessions)\n"
            )),
            "{context}"
        );
        assert!(!context.contains("머지 시점"), "{context}");

        // A session a script ran asked for nothing.
        let dropped = store
            .drop_program_requests("p", |provider, session| {
                provider == "claude" && session == "s3"
            })
            .unwrap();
        assert_eq!(dropped, 3);
        assert!(start(&store).items.iter().all(|item| item.asked.is_none()));
        ask(
            &mut store,
            lint,
            merge,
            &[("통과하면 머지", "s4", "j", false)],
        );
        assert_eq!(start(&store).items[0].asked, Some(3));

        // Folded into a card that says the same, it is that card's line.
        let options = ApplyOptions {
            merges: vec![Merge {
                keep_id: id_of(&store, twice),
                absorbed_ids: vec![id_of(&store, merge)],
            }],
            ..ApplyOptions::default()
        };
        let folded = said_again(&mut store, "fold", "s9", lint, 1, &[], &options);
        assert_eq!(folded.merged, [twice]);
        let first = start(&store).items.remove(0);
        assert_eq!((first.number, first.asked), (twice, Some(3)));

        // Corrected, the card says something else, and only what is asked from
        // then on is asked of it.
        correct(&store, twice, now_ms() + 1);
        let asked = reinforcement::asked(&store.connection, "p", &|| false).unwrap();
        assert!(asked.unwrap().is_empty());
        // Nor of the card a corrected one is folded into.
        let options = ApplyOptions {
            merges: vec![Merge {
                keep_id: id_of(&store, forked),
                absorbed_ids: vec![id_of(&store, twice)],
            }],
            ..ApplyOptions::default()
        };
        let folded = said_again(&mut store, "fold2", "s10", lint, 1, &[], &options);
        assert_eq!(folded.merged, [forked]);
        let asked = reinforcement::asked(&store.connection, "p", &|| false).unwrap();
        assert!(asked.unwrap().is_empty());
        let (merge, twice) = (lint, morning);
        for (session, words) in [("n1", "x"), ("n2", "y"), ("n3", "z")] {
            let options = ApplyOptions {
                repeats: vec![RepeatRequest {
                    meaning: "린트 먼저".into(),
                    scope: RepeatScope::Project,
                    procedure: false,
                    target_id: Some(id_of(&store, merge)),
                    line: "린트를 먼저 돌린다.".into(),
                    sources: vec![(7, now_ms(), Some(words.into()))],
                }],
                ..ApplyOptions::default()
            };
            said_again(&mut store, session, session, twice, 1, &[], &options);
        }
        let asked = reinforcement::asked(&store.connection, "p", &|| false).unwrap();
        assert!(asked.unwrap().contains_key(&id_of(&store, merge)));

        // Forgetting the card takes its line with it.
        let id = id_of(&store, merge);
        store.forget("p", &id).unwrap();
        assert!(start(&store).items.iter().all(|item| item.asked.is_none()));
    }
}
