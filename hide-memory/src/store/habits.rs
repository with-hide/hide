//! What agents keep getting wrong in a Project, as cards of their own kind
//! ([`CandidateKind::Habit`]). A turn's end names the points where its agent
//! lost time ([`HabitNote`]); once the same mistake is seen in
//! [`HABIT_SESSIONS`] sessions, one card says what to do instead, every new
//! session starts with it, and each later time an agent makes it again is one
//! more source of the card.
//!
//! A habit is a card and not a list beside them, so it is searched, shown,
//! forgotten, brought back and archived as every card is, and the receipt of
//! a session's start says which sessions had been told. Three things differ:
//! no repository document is checked for it, it is never offered for one, and
//! none of its sources is the operator's words.

use super::*;
use std::collections::HashMap;

/// The fewest sessions the same mistake is seen in before it is a habit.
pub const HABIT_SESSIONS: usize = 3;
/// How far back the notes a habit is found in go.
pub const HABIT_WINDOW_MS: u64 = 14 * DAY_MS;
/// The habits a search for new ones is told of, the last seen first; a
/// mistake of an older one is found again as a new habit.
pub const KNOWN_HABIT_LIMIT: usize = 40;
/// The provider the batch of a search is kept under.
const BATCH_PROVIDER: &str = "habits";
/// A habit nobody repeated is said to have stopped once this many sessions
/// were told of it, and it would have been seen this many times more at the
/// pace it was seen before.
const QUIET_TIMES: u64 = 3;
/// ...and never sooner than this, whatever that pace was.
const QUIET_FLOOR_MS: u64 = 3 * DAY_MS;

/// One point where an agent lost time, as the end of its turn named it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HabitNote {
    pub provider: String,
    pub session_id: String,
    pub at_unix_ms: u64,
    pub text: String,
}

impl HabitNote {
    /// What tells the note from another of the same session.
    fn digest(&self) -> String {
        words_digest(&self.text)
    }

    pub(crate) fn session(&self) -> (&str, &str) {
        (&self.provider, &self.session_id)
    }
}

/// A habit already found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KnownHabit {
    pub item_id: String,
    pub rule: String,
    /// The operator forgot it: its notes are still taken, so the mistake is
    /// not found as new the next day, and no session is told.
    pub forgotten: bool,
}

/// What a search found, to be written at once.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FoundHabits {
    /// Known habits seen again, each with its notes.
    pub again: Vec<(String, Vec<HabitNote>)>,
    pub new: Vec<NewHabit>,
    /// Notes looked at and left out for good: the group they were in is no
    /// habit, so only later notes can make it one.
    pub passed: Vec<HabitNote>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewHabit {
    pub title: String,
    pub rule: String,
    pub notes: Vec<HabitNote>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HabitSummary {
    /// The cards made, by number.
    pub created: Vec<u64>,
    /// Notes put on a habit already known.
    pub again: usize,
    /// Habits left out: the Project is full, or the sentence held a secret.
    pub refused: usize,
}

/// How a habit went since sessions are told of it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HabitState {
    /// The sessions it was seen in.
    pub sessions: u64,
    /// Those that made it though they had been told.
    pub repeated: u64,
    /// Told, and not seen again for as long as it would have taken to see it
    /// [`QUIET_TIMES`] times before.
    pub quiet: bool,
}

/// A session with one of a habit's notes and whether the card had been given
/// to it, by card: the card, when it was written, the session, when the note
/// was made, and whether a receipt says it was given.
const SEEN: &str = "SELECT s.item_id,i.created_at_ms,s.provider||':'||s.session_id,s.at_ms,\
EXISTS(SELECT 1 FROM injection_receipt_items g JOIN injection_receipts ir ON ir.id=g.receipt_id WHERE g.item_id=i.id AND ir.runtime=s.provider AND ir.session_id=s.session_id) \
FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision JOIN memory_sources s ON s.item_id=i.id \
WHERE i.project_id=?1 AND i.lifecycle='active' AND r.kind='habit'";

impl MemoryStore {
    /// When habits were last looked for in the Project.
    pub fn habits_sought_at(&self, project_id: &str) -> Result<Option<u64>, MemoryError> {
        Ok(self.connection.query_row(
            "SELECT MAX(created_at_ms) FROM analysis_batches WHERE project_id=?1 AND provider=?2",
            params![project_id, BATCH_PROVIDER],
            |row| row.get(0),
        )?)
    }

    /// The habits found so far, the last seen first, the forgotten ones
    /// among them.
    pub fn known_habits(&self, project_id: &str) -> Result<Vec<KnownHabit>, MemoryError> {
        let mut statement = self.connection.prepare(
            "SELECT i.id,r.body,i.lifecycle!='active' FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision \
             WHERE i.project_id=?1 AND r.kind='habit' \
             ORDER BY (SELECT MAX(s.at_ms) FROM memory_sources s WHERE s.item_id=i.id) DESC,i.number DESC LIMIT ?2",
        )?;
        Ok(statement
            .query_map(params![project_id, KNOWN_HABIT_LIMIT as u64], |row| {
                Ok(KnownHabit {
                    item_id: row.get(0)?,
                    rule: row.get(1)?,
                    forgotten: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// The notes no search has settled: on no habit, forgotten or not, and
    /// not passed over.
    pub fn unsettled_notes(
        &self,
        project_id: &str,
        notes: Vec<HabitNote>,
    ) -> Result<Vec<HabitNote>, MemoryError> {
        let mut settled = self.connection.prepare(
            "SELECT EXISTS(SELECT 1 FROM memory_sources s JOIN memory_items i ON i.id=s.item_id JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision \
               WHERE i.project_id=?1 AND r.kind='habit' AND s.provider=?2 AND s.session_id=?3 AND s.content_hash=?4) \
             OR EXISTS(SELECT 1 FROM analysis_batches b WHERE b.project_id=?1 AND b.provider=?2 AND b.session_id=?3 AND b.content_hash=?4)",
        )?;
        let mut left = Vec::new();
        for note in notes {
            let known: bool = settled.query_row(
                params![project_id, note.provider, note.session_id, note.digest()],
                |row| row.get(0),
            )?;
            if !known {
                left.push(note);
            }
        }
        Ok(left)
    }

    /// Keeps what a search at `now_unix_ms` found, which also says the
    /// Project was looked at. A Project whose Memory was turned off meanwhile
    /// refuses it.
    pub fn keep_habits(
        &mut self,
        project_id: &str,
        analysis_provider: &str,
        found: &FoundHabits,
        now_unix_ms: u64,
    ) -> Result<HabitSummary, MemoryError> {
        self.require_writer()?;
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let enabled = transaction
            .query_row(
                "SELECT enabled FROM projects WHERE id=?1",
                [project_id],
                |row| row.get::<_, bool>(0),
            )
            .optional()?
            .ok_or(MemoryError::ProjectMissing)?;
        if !enabled {
            return Err(MemoryError::Disabled);
        }
        let sought = now_unix_ms.to_string();
        let batch = AnalysisBatch {
            id: stable_id("habits", &[project_id, &sought]),
            project_id: project_id.to_owned(),
            provider: BATCH_PROVIDER.to_owned(),
            analysis_provider: analysis_provider.to_owned(),
            session_id: sought.clone(),
            content_hash: sought,
            created_at_unix_ms: now_unix_ms,
        };
        let mut read = transaction.prepare("INSERT OR IGNORE INTO analysis_batches(id,project_id,provider,analysis_provider,session_id,content_hash,created_at_ms) VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
        read.execute(params![
            batch.id,
            batch.project_id,
            batch.provider,
            batch.analysis_provider,
            batch.session_id,
            batch.content_hash,
            batch.created_at_unix_ms
        ])?;
        // A passed note is an input of its session that was read, as every
        // other batch is.
        for note in &found.passed {
            let digest = note.digest();
            read.execute(params![
                stable_id(
                    "habit-note",
                    &[project_id, &note.provider, &note.session_id, &digest]
                ),
                project_id,
                note.provider,
                analysis_provider,
                note.session_id,
                digest,
                now_unix_ms
            ])?;
        }
        drop(read);
        // Only the newest search says when the Project was looked at; an
        // older one stays while a card names it as where it came from.
        transaction.execute(
            "DELETE FROM analysis_batches WHERE project_id=?1 AND provider=?2 AND id!=?3 AND NOT EXISTS(SELECT 1 FROM memory_revisions r WHERE r.batch_id=analysis_batches.id)",
            params![project_id, BATCH_PROVIDER, batch.id],
        )?;
        let mut summary = HabitSummary::default();
        for (item_id, notes) in &found.again {
            // The card may have been corrected into another kind meanwhile.
            let revision = transaction
                .query_row(
                    "SELECT i.current_revision FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision WHERE i.id=?1 AND i.project_id=?2 AND r.kind='habit'",
                    params![item_id, project_id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(revision) = revision {
                summary.again += attach_notes(&transaction, item_id, revision, notes)?;
            }
        }
        for (index, habit) in found.new.iter().enumerate() {
            let rule = redact(habit.rule.trim());
            if rule.contains_secret_candidate
                || rule.text.is_empty()
                || count_live(&transaction, project_id)? >= ACTIVE_MEMORY_LIMIT
            {
                summary.refused += 1;
                continue;
            }
            let item_id = stable_id("memory", &[&batch.id, &index.to_string(), &rule.text]);
            let card = CardText::new(&rule.text, &habit.title, &[]);
            let candidate = Candidate {
                text: rule.text.clone(),
                title: habit.title.clone(),
                aliases: Vec::new(),
                kind: CandidateKind::Habit,
                confidence: 1.0,
                salience: 0.5,
                source_offsets: Vec::new(),
                human_offsets: Vec::new(),
                source_times: BTreeMap::new(),
                source_words: BTreeMap::new(),
                cited_paths: Vec::new(),
                relation: CandidateRelation::New,
            };
            let (number, _) = create_item(&transaction, &batch, &candidate, &item_id, &card)?;
            // Nothing in the repository says whether a habit is one: it rests
            // on its notes, so it is given from the start.
            transaction.execute(
                "UPDATE memory_revisions SET verified_at_ms=?2,docs_compared=1 WHERE item_id=?1 AND revision=1",
                params![item_id, now_unix_ms],
            )?;
            attach_notes(&transaction, &item_id, 1, &habit.notes)?;
            summary.created.push(number);
        }
        transaction.commit()?;
        certify_projection(&self.connection)?;
        Ok(summary)
    }

    /// How each habit of the Project went, by card number.
    pub fn habit_states(
        &self,
        project_id: &str,
        now_unix_ms: u64,
    ) -> Result<HashMap<u64, HabitState>, MemoryError> {
        let seen = seen(&self.connection, project_id)?;
        let mut told = self.connection.prepare(
            "SELECT i.number,(SELECT COUNT(DISTINCT ir.runtime||':'||ir.session_id) FROM injection_receipt_items g JOIN injection_receipts ir ON ir.id=g.receipt_id WHERE g.item_id=i.id) FROM memory_items i WHERE i.id=?1",
        )?;
        seen.into_iter()
            .map(|(item_id, seen)| {
                let (number, told): (u64, u64) =
                    told.query_row([&item_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
                Ok((number, seen.state(told, now_unix_ms)))
            })
            .collect()
    }
}

/// When one habit was seen.
#[derive(Default)]
struct Seen {
    told_since: u64,
    /// The first and last note of each session, and whether it had been told
    /// when it made the last.
    sessions: BTreeMap<String, (u64, u64, bool)>,
}

impl Seen {
    fn state(&self, told: u64, now: u64) -> HabitState {
        let repeated = self
            .sessions
            .values()
            .filter(|(_, last, told)| *told && *last > self.told_since)
            .count() as u64;
        let before = self
            .sessions
            .values()
            .filter(|(first, _, _)| *first <= self.told_since)
            .map(|(first, _, _)| *first)
            .collect::<Vec<_>>();
        // What passed on average between two sessions that made it.
        let pace = before.iter().min().map_or(0, |first| {
            self.told_since.saturating_sub(*first) / before.len().max(1) as u64
        });
        let quiet_from = pace.saturating_mul(QUIET_TIMES).max(QUIET_FLOOR_MS);
        HabitState {
            sessions: self.sessions.len() as u64,
            repeated,
            quiet: repeated == 0
                && told >= QUIET_TIMES
                && now.saturating_sub(self.told_since) >= quiet_from,
        }
    }
}

/// When each habit was seen, by card.
fn seen(connection: &Connection, project_id: &str) -> Result<HashMap<String, Seen>, MemoryError> {
    let mut statement = connection.prepare_cached(SEEN)?;
    let mut rows = statement.query([project_id])?;
    let mut seen = HashMap::<String, Seen>::new();
    while let Some(row) = rows.next()? {
        let habit = seen.entry(row.get(0)?).or_default();
        habit.told_since = row.get(1)?;
        let at = row.get::<_, Option<u64>>(3)?.unwrap_or(habit.told_since);
        let told: bool = row.get(4)?;
        habit
            .sessions
            .entry(row.get(2)?)
            .and_modify(|(first, last, given)| {
                *first = (*first).min(at);
                *last = (*last).max(at);
                *given |= told;
            })
            .or_insert((at, at, told));
    }
    Ok(seen)
}

/// How often and how lately each habit was seen, for the order a session is
/// told of them in, or `None` once `expired`. A session's start reads it, so
/// it leaves the receipts alone.
pub(super) fn support(
    connection: &Connection,
    project_id: &str,
    expired: &dyn Fn() -> bool,
) -> Result<Option<HashMap<String, reinforcement::Support>>, MemoryError> {
    let mut statement = connection.prepare_cached(
        "SELECT i.id,COUNT(DISTINCT s.provider||':'||s.session_id),MAX(s.at_ms) FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision JOIN memory_sources s ON s.item_id=i.id \
         WHERE i.project_id=?1 AND i.lifecycle='active' AND r.kind='habit' GROUP BY i.id",
    )?;
    let mut rows = statement.query([project_id])?;
    let mut support = HashMap::new();
    while let Some(row) = rows.next()? {
        if expired() {
            return Ok(None);
        }
        support.insert(
            row.get(0)?,
            reinforcement::Support {
                sessions: row.get(1)?,
                last_said_at_ms: row.get(2)?,
            },
        );
    }
    Ok(Some(support))
}

/// Puts notes on a habit, each once, and answers how many were new to it.
/// The note's own words are the source's, with its secrets masked: they are
/// no operator's, so nothing reads them as such.
fn attach_notes(
    transaction: &Transaction<'_>,
    item_id: &str,
    revision: u64,
    notes: &[HabitNote],
) -> Result<usize, MemoryError> {
    let mut added = 0;
    for note in notes {
        let held: usize = transaction.query_row(
            "SELECT count(*) FROM memory_sources WHERE item_id=?1",
            [item_id],
            |row| row.get(0),
        )?;
        if held >= crate::CARD_SOURCE_LIMIT {
            break;
        }
        added += transaction.execute(
            "INSERT OR IGNORE INTO memory_sources(item_id,revision,provider,session_id,event_offset,content_hash,available,human,at_ms,words,quote) VALUES(?1,?2,?3,?4,0,?5,1,0,?6,NULL,?7)",
            params![
                item_id,
                revision,
                note.provider,
                note.session_id,
                note.digest(),
                note.at_unix_ms,
                redact(&note.text).text
            ],
        )?;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::super::upkeep::tests::{id_of, store};
    use super::*;

    const P: &str = "p";
    /// The searches of these tests happen from here on, inside the days a
    /// store made now is read in.
    fn now() -> u64 {
        now_ms()
    }

    fn note(session: &str, at_unix_ms: u64, text: &str) -> HabitNote {
        HabitNote {
            provider: "claude".into(),
            session_id: session.into(),
            at_unix_ms,
            text: text.into(),
        }
    }

    /// One habit seen in three sessions a day apart, the last at `at`.
    fn found(rule: &str, at: u64) -> FoundHabits {
        FoundHabits {
            new: vec![NewHabit {
                title: rule.into(),
                rule: rule.into(),
                notes: ["a", "b", "c"]
                    .iter()
                    .enumerate()
                    .map(|(index, session)| {
                        note(
                            session,
                            at - (2 - index as u64) * DAY_MS,
                            "ssh waited for input",
                        )
                    })
                    .collect(),
            }],
            ..FoundHabits::default()
        }
    }

    fn keep(store: &mut MemoryStore, found: &FoundHabits, at: u64) -> HabitSummary {
        store.keep_habits(P, "claude", found, at).unwrap()
    }

    fn start(store: &MemoryStore) -> Vec<InjectedItem> {
        store
            .retrieve(&RetrievalQuery::session_start(P))
            .unwrap()
            .items
    }

    fn told(store: &mut MemoryStore, session: &str, number: u64, at: u64) {
        store
            .record_index_receipt(P, "claude", session, "1", &format!("m{number}@1"), at)
            .unwrap();
    }

    #[test]
    fn a_session_starts_with_what_agents_kept_getting_wrong_and_says_in_how_many_sessions() {
        let (_temp, mut store) = store();
        let summary = keep(
            &mut store,
            &found("Close standard input for ssh", now()),
            now(),
        );
        assert_eq!(summary.created.len(), 1);
        let lines = start(&store);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].habit, Some(3));
        let text = Injection {
            outcome: InjectionOutcome::Provided,
            kind: InjectionKind::Index,
            items: lines,
            token_count: 0,
        }
        .context()
        .unwrap();
        assert!(
            text.contains("Close standard input for ssh (a mistake in 3 sessions)"),
            "{text}"
        );
        // Hide's own folders start with neither what was asked nor this.
        let own = store
            .retrieve(&RetrievalQuery {
                asked: false,
                ..RetrievalQuery::session_start(P)
            })
            .unwrap();
        assert!(own.items.is_empty());
        // Nothing asks the repository about it, or offers it a document.
        assert_eq!(store.due_checks(Some(P), now(), 8).unwrap(), 0);
        assert!(store.promotion_suggestions(P, now(), 8).unwrap().is_empty());
        assert!(matches!(
            store.recheck(P, summary.created[0], Requester::Operator, now()),
            Err(MemoryError::Refused("recheck_habit"))
        ));
    }

    #[test]
    fn a_start_carries_the_five_seen_most_and_leaves_the_operators_lines_their_place() {
        let (_temp, mut store) = store();
        let mut all = FoundHabits::default();
        for index in 0..7 {
            let mut one = found(&format!("Rule {index}"), now()).new.remove(0);
            for extra in 0..index {
                one.notes.push(note(&format!("x{extra}"), now(), "again"));
            }
            all.new.push(one);
        }
        keep(&mut store, &all, now());
        let lines = start(&store)
            .into_iter()
            .map(|item| item.text)
            .collect::<Vec<_>>();
        assert_eq!(lines, ["Rule 6", "Rule 5", "Rule 4", "Rule 3", "Rule 2"]);
    }

    #[test]
    fn a_note_is_settled_by_its_habit_even_a_forgotten_one_and_by_being_passed_over() {
        let (_temp, mut store) = store();
        let habit = found("Close standard input", now());
        let passed = note("d", now(), "read the wrong file");
        let fresh = note("e", now(), "ssh waited for input");
        let number = keep(
            &mut store,
            &FoundHabits {
                passed: vec![passed.clone()],
                ..habit.clone()
            },
            now(),
        )
        .created[0];
        let mut all = habit.new[0].notes.clone();
        all.extend([passed, fresh.clone()]);
        assert_eq!(
            store.unsettled_notes(P, all.clone()).unwrap(),
            [fresh.clone()]
        );
        // The operator forgot it: no session is told, and the same mistake
        // still lands on it instead of being found as new.
        let id = id_of(&store, number);
        store.forget(P, &id).unwrap();
        assert!(start(&store).is_empty());
        assert_eq!(store.unsettled_notes(P, all).unwrap(), [fresh.clone()]);
        let known = store.known_habits(P).unwrap();
        assert!(known[0].forgotten && known[0].item_id == id);
        let again = FoundHabits {
            again: vec![(id, vec![fresh.clone(), fresh])],
            ..FoundHabits::default()
        };
        assert_eq!(keep(&mut store, &again, now() + 1).again, 1, "once");
        assert!(start(&store).is_empty());
        assert!(store.habit_states(P, now()).unwrap().is_empty());
    }

    #[test]
    fn a_habit_is_quiet_once_told_for_longer_than_it_used_to_take_and_not_if_it_came_back() {
        let (_temp, mut store) = store();
        let at = now();
        // Seen three times over two days: two days would have shown it three
        // times more, and three days is the least.
        let number = keep(&mut store, &found("Close standard input", at), at).created[0];
        let state = |store: &MemoryStore, days: u64| {
            store.habit_states(P, at + days * DAY_MS).unwrap()[&number]
        };
        assert_eq!(state(&store, 30).quiet, false, "no session was told");
        for session in ["d", "e", "f"] {
            told(&mut store, session, number, at + 1);
        }
        assert!(!state(&store, 2).quiet);
        assert_eq!(
            state(&store, 3),
            HabitState {
                sessions: 3,
                repeated: 0,
                quiet: true
            }
        );
        // A session that was never told says nothing about telling.
        let id = id_of(&store, number);
        let seen = |session: &str| FoundHabits {
            again: vec![(id.clone(), vec![note(session, at + DAY_MS, "again")])],
            ..FoundHabits::default()
        };
        keep(&mut store, &seen("untold"), at + 1);
        assert_eq!(state(&store, 3).repeated, 0);
        keep(&mut store, &seen("d"), at + 2);
        assert_eq!(
            state(&store, 30),
            HabitState {
                sessions: 5,
                repeated: 1,
                quiet: false
            }
        );
    }

    #[test]
    fn a_search_is_remembered_and_only_the_last_one_that_found_nothing_is_kept() {
        let (_temp, mut store) = store();
        assert_eq!(store.habits_sought_at(P).unwrap(), None);
        let at = now();
        keep(&mut store, &found("Close standard input", at), at);
        keep(&mut store, &FoundHabits::default(), at + 1);
        keep(&mut store, &FoundHabits::default(), at + 2);
        assert_eq!(store.habits_sought_at(P).unwrap(), Some(at + 2));
        let kept: u64 = store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM analysis_batches WHERE provider='habits'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, 2, "the one a card came from, and the last");
        store.set_enabled(P, false, false).unwrap();
        assert!(matches!(
            store.keep_habits(P, "claude", &FoundHabits::default(), at + 3),
            Err(MemoryError::Disabled)
        ));
    }

    #[test]
    fn a_habit_holding_a_secret_is_left_out() {
        let (_temp, mut store) = store();
        let rule = format!("Use the token ghp_{}", "a".repeat(36));
        let summary = keep(&mut store, &found(&rule, now()), now());
        assert_eq!((summary.created.len(), summary.refused), (0, 1));
    }
}
