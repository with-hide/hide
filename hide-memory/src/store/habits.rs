//! What agents keep getting wrong in a Project, as cards of their own kind
//! ([`CandidateKind::Habit`]). A turn's end names the points where its agent
//! lost time ([`HabitNote`]); once the same mistake is seen in
//! [`HABIT_SESSIONS`] sessions, one card says what to do instead, every new
//! session starts with it, and each later time an agent makes it again is one
//! more source of the card.
//!
//! A habit is a card and not a list beside them, so it is searched, shown,
//! forgotten, brought back and archived as every card is, and the receipt of
//! a session's start says which sessions had been told. It differs in what it
//! rests on: what agents did, never a document. So no document is checked for
//! it, it is never offered for one, it is not rechecked, and in the analysis
//! of a conversation only the operator's words correct it, into a card of
//! theirs, and nothing folds it into another.

use super::*;
use std::collections::HashMap;

/// The fewest sessions the same mistake is seen in before it is a habit.
pub const HABIT_SESSIONS: usize = 3;
/// How far back the notes a habit is found in go.
pub const HABIT_WINDOW_MS: u64 = 14 * DAY_MS;
/// The habits a search for new ones is told of, the last seen first; a
/// mistake of an older one is found again as a new habit.
const KNOWN_HABIT_LIMIT: usize = 30;
/// The provider a habit's batch is kept under: no session's.
const BATCH_PROVIDER: &str = "habits";
/// A habit nobody repeated is said to have stopped once this many sessions
/// were told of it, and it would have been seen this many times more at the
/// pace it was seen before.
const QUIET_TIMES: u64 = 3;
/// ...and never sooner than this, whatever that pace was.
const QUIET_FLOOR_MS: u64 = 3 * DAY_MS;

/// Schema 28: when each Project was last searched, and the notes a search
/// looked at and left out for good. A note is kept only as long as it could
/// be handed to a search again.
pub(super) const TABLES: &str = "
CREATE TABLE IF NOT EXISTS habit_searches(project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,sought_at_ms INTEGER NOT NULL,seen_through_ms INTEGER,waiting INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS habit_notes_passed(project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,provider TEXT NOT NULL,session_id TEXT NOT NULL,digest TEXT NOT NULL,at_ms INTEGER NOT NULL,PRIMARY KEY(project_id,provider,session_id,digest));
";

/// Schema 28 from 27, unless another opener made it while this one waited
/// for the write lock.
pub(super) fn migrate_version_twenty_seven(connection: &Connection) -> Result<(), MemoryError> {
    connection.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| -> Result<(), MemoryError> {
        let actual: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match actual {
            27 => Ok(connection.execute_batch(&format!("{TABLES} PRAGMA user_version=28;"))?),
            SCHEMA_VERSION => Ok(()),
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

/// A habit found before, whatever became of its card: a forgotten one still
/// takes its notes, so the mistake is not found as new the next day.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KnownHabit {
    pub item_id: String,
    pub rule: String,
}

/// A Project's last search that reached its end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HabitSearch {
    pub sought_at_unix_ms: u64,
    /// The newest note a search was handed: how far agents' mistakes are
    /// known to have been noted.
    pub seen_through_unix_ms: Option<u64>,
    /// It left a group unasked or unanswered, for the next one.
    pub waiting: bool,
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
    /// The search as it ended; absent for one cut short, which leaves the
    /// day unsearched and its notes waiting.
    pub search: Option<HabitSearch>,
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
    /// Every new session starts with it now.
    pub given: bool,
    /// Sessions that began with it and made it all the same.
    pub repeated: u64,
    /// Told, and not seen again while agents' mistakes went on being noted,
    /// for as long as it took to see it [`QUIET_TIMES`] times before.
    pub quiet: bool,
}

/// A session that began with a habit and made it all the same.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToldRepeat {
    /// The habit's card.
    pub number: u64,
    pub provider: String,
    pub session_id: String,
    pub checkout: String,
    pub at_unix_ms: u64,
}

/// A card that is or was a habit: a correction the operator asked for can
/// make it another kind.
const WAS_HABIT: &str =
    "EXISTS(SELECT 1 FROM memory_revisions h WHERE h.item_id=i.id AND h.kind='habit')";

/// Whether the session `s` or `ir` names began after the card was made and
/// its start listed the card, so it knew before it did anything. A card a
/// later prompt or `hide memory show` gave says nothing of what came before.
fn began_told(of: &str, session: &str) -> String {
    format!(
        "EXISTS(SELECT 1 FROM injection_receipt_items g JOIN injection_receipts ir ON ir.id=g.receipt_id \
         JOIN session_sources ss ON ss.project_id=i.project_id AND ss.provider=ir.runtime AND ss.id=ir.session_id AND ss.started_at_ms>=i.created_at_ms \
         WHERE g.item_id=i.id AND ir.kind='index' AND ir.runtime={of} AND ir.session_id={session})"
    )
}

/// Whether the card is a habit now.
pub(super) fn is_habit(connection: &Connection, item_id: &str) -> Result<bool, MemoryError> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision WHERE i.id=?1 AND r.kind='habit')",
        [item_id],
        |row| row.get(0),
    )?)
}

impl MemoryStore {
    pub fn habit_search(&self, project_id: &str) -> Result<Option<HabitSearch>, MemoryError> {
        Ok(self
            .connection
            .query_row(
                "SELECT sought_at_ms,seen_through_ms,waiting FROM habit_searches WHERE project_id=?1",
                [project_id],
                |row| {
                    Ok(HabitSearch {
                        sought_at_unix_ms: row.get(0)?,
                        seen_through_unix_ms: row.get(1)?,
                        waiting: row.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    /// The habits found so far, the last seen first.
    pub fn known_habits(&self, project_id: &str) -> Result<Vec<KnownHabit>, MemoryError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT i.id,r.body FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision \
             WHERE i.project_id=?1 AND {WAS_HABIT} \
             ORDER BY (SELECT MAX(s.at_ms) FROM memory_sources s WHERE s.item_id=i.id) DESC,i.number DESC LIMIT ?2",
        ))?;
        Ok(statement
            .query_map(params![project_id, KNOWN_HABIT_LIMIT as u64], |row| {
                Ok(KnownHabit {
                    item_id: row.get(0)?,
                    rule: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// The notes no search has settled: on no habit, whatever became of it,
    /// and not passed over.
    pub fn unsettled_notes(
        &self,
        project_id: &str,
        notes: Vec<HabitNote>,
    ) -> Result<Vec<HabitNote>, MemoryError> {
        let mut settled = self.connection.prepare(&format!(
            "SELECT EXISTS(SELECT 1 FROM memory_sources s JOIN memory_items i ON i.id=s.item_id \
               WHERE i.project_id=?1 AND s.provider=?2 AND s.session_id=?3 AND s.content_hash=?4 AND s.human=0 AND {WAS_HABIT}) \
             OR EXISTS(SELECT 1 FROM habit_notes_passed WHERE project_id=?1 AND provider=?2 AND session_id=?3 AND digest=?4)",
        ))?;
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

    /// Keeps what a search at `now_unix_ms` found. A Project whose Memory was
    /// turned off meanwhile refuses it.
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
        let mut summary = HabitSummary::default();
        for (item_id, notes) in &found.again {
            let habit: Option<(u64, String)> = transaction
                .query_row(
                    "SELECT i.current_revision,i.aging FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision WHERE i.id=?1 AND i.project_id=?2 AND r.kind='habit'",
                    params![item_id, project_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            // Corrected into another kind of card meanwhile: its sources are
            // the operator's now.
            let Some((revision, aging)) = habit else {
                pass(&transaction, project_id, notes)?;
                continue;
            };
            let added = attach_notes(&transaction, project_id, item_id, revision, notes)?;
            if added > 0 && aging == Aging::Archived.as_str() {
                upkeep::revive(
                    &transaction,
                    project_id,
                    item_id,
                    Aging::Archived,
                    "seen_again",
                    now_unix_ms,
                )?;
            }
            summary.again += added;
        }
        let made = now_unix_ms.to_string();
        let batch = AnalysisBatch {
            id: stable_id("habits", &[project_id, &made]),
            project_id: project_id.to_owned(),
            provider: BATCH_PROVIDER.to_owned(),
            analysis_provider: analysis_provider.to_owned(),
            session_id: made.clone(),
            content_hash: made,
            created_at_unix_ms: now_unix_ms,
        };
        for (index, habit) in found.new.iter().enumerate() {
            let rule = redact(habit.rule.trim());
            if rule.contains_secret_candidate
                || rule.text.is_empty()
                || count_live(&transaction, project_id)? >= ACTIVE_MEMORY_LIMIT
            {
                summary.refused += 1;
                pass(&transaction, project_id, &habit.notes)?;
                continue;
            }
            if summary.created.is_empty() {
                transaction.execute(
                    "INSERT OR IGNORE INTO analysis_batches(id,project_id,provider,analysis_provider,session_id,content_hash,created_at_ms) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        batch.id,
                        batch.project_id,
                        batch.provider,
                        batch.analysis_provider,
                        batch.session_id,
                        batch.content_hash,
                        batch.created_at_unix_ms
                    ],
                )?;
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
            // Nothing in the repository says whether a habit is one, so it is
            // given from the start.
            transaction.execute(
                "UPDATE memory_revisions SET verified_at_ms=?2,docs_compared=1 WHERE item_id=?1 AND revision=1",
                params![item_id, now_unix_ms],
            )?;
            attach_notes(&transaction, project_id, &item_id, 1, &habit.notes)?;
            summary.created.push(number);
        }
        pass(&transaction, project_id, &found.passed)?;
        transaction.execute(
            "DELETE FROM habit_notes_passed WHERE project_id=?1 AND at_ms<?2",
            params![project_id, now_unix_ms.saturating_sub(HABIT_WINDOW_MS)],
        )?;
        let Some(search) = found.search else {
            transaction.execute(
                "UPDATE habit_searches SET waiting=1 WHERE project_id=?1",
                [project_id],
            )?;
            transaction.commit()?;
            certify_projection(&self.connection)?;
            return Ok(summary);
        };
        transaction.execute(
                "INSERT INTO habit_searches(project_id,sought_at_ms,seen_through_ms,waiting) VALUES(?1,?2,?3,?4) \
                 ON CONFLICT(project_id) DO UPDATE SET sought_at_ms=excluded.sought_at_ms,waiting=excluded.waiting,seen_through_ms=MAX(COALESCE(seen_through_ms,0),COALESCE(excluded.seen_through_ms,0))",
                params![
                    project_id,
                    search.sought_at_unix_ms,
                    search.seen_through_unix_ms,
                    search.waiting
                ],
            )?;
        transaction.commit()?;
        certify_projection(&self.connection)?;
        Ok(summary)
    }

    /// The sessions told of a habit that made it all the same, each once a
    /// habit: knowing it did not stop it there.
    pub fn told_repeats(&self, project_id: &str) -> Result<Vec<ToldRepeat>, MemoryError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT i.number,s.provider,s.session_id,(SELECT ss.checkout_path FROM session_sources ss WHERE ss.project_id=i.project_id AND ss.provider=s.provider AND ss.id=s.session_id),MIN(COALESCE(s.at_ms,i.created_at_ms)) \
             FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision JOIN memory_sources s ON s.item_id=i.id AND s.human=0 \
             WHERE i.project_id=?1 AND i.lifecycle='active' AND r.kind='habit' AND {} \
             GROUP BY i.id,s.provider,s.session_id ORDER BY i.number,5",
            began_told("s.provider", "s.session_id")
        ))?;
        Ok(statement
            .query_map([project_id], |row| {
                Ok(ToldRepeat {
                    number: row.get(0)?,
                    provider: row.get(1)?,
                    session_id: row.get(2)?,
                    checkout: row.get(3)?,
                    at_unix_ms: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// What every new session of the Project starts with against agents'
    /// habits: each card's number and line.
    pub fn told_habits(
        &self,
        project_id: &str,
        now_unix_ms: u64,
    ) -> Result<Vec<(u64, String)>, MemoryError> {
        Ok(self
            .habit_lines(project_id, now_unix_ms, &|| false)?
            .unwrap_or_default()
            .into_iter()
            .map(|line| (line.number, line.text))
            .collect())
    }

    /// How each habit of the Project went, by card number.
    pub fn habit_states(
        &self,
        project_id: &str,
        now_unix_ms: u64,
    ) -> Result<HashMap<u64, HabitState>, MemoryError> {
        let given = self
            .habit_lines(project_id, now_unix_ms, &|| false)?
            .unwrap_or_default()
            .into_iter()
            .map(|line| line.id)
            .collect::<HashSet<_>>();
        let seen_through = self
            .habit_search(project_id)?
            .and_then(|search| search.seen_through_unix_ms);
        let mut told = self.connection.prepare(
            "SELECT i.number,(SELECT COUNT(DISTINCT ir.runtime||':'||ir.session_id) FROM injection_receipt_items g JOIN injection_receipts ir ON ir.id=g.receipt_id \
             JOIN session_sources ss ON ss.project_id=i.project_id AND ss.provider=ir.runtime AND ss.id=ir.session_id AND ss.started_at_ms>=i.created_at_ms \
             WHERE g.item_id=i.id AND ir.kind='index') FROM memory_items i WHERE i.id=?1",
        )?;
        seen(&self.connection, project_id)?
            .into_iter()
            .map(|(item_id, seen)| {
                let (number, told): (u64, u64) =
                    told.query_row([&item_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
                let state = seen.state(given.contains(&item_id), told, seen_through);
                Ok((number, state))
            })
            .collect()
    }
}

/// When one habit was seen.
#[derive(Default)]
struct Seen {
    told_since: u64,
    /// The first and last note of each session, and whether it began told.
    sessions: BTreeMap<String, (u64, u64, bool)>,
}

impl Seen {
    fn state(&self, given: bool, told: u64, seen_through: Option<u64>) -> HabitState {
        let repeated = self.sessions.values().filter(|(_, _, told)| *told).count() as u64;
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
        let quiet_for = pace.saturating_mul(QUIET_TIMES).max(QUIET_FLOOR_MS);
        // A session nobody told counts here: the mistake did come back.
        let came_back = self
            .sessions
            .values()
            .any(|(_, last, _)| *last > self.told_since);
        HabitState {
            sessions: self.sessions.len() as u64,
            given,
            repeated,
            quiet: !came_back
                && told >= QUIET_TIMES
                && seen_through
                    .is_some_and(|through| through.saturating_sub(self.told_since) >= quiet_for),
        }
    }
}

/// When each habit was seen, by card.
fn seen(connection: &Connection, project_id: &str) -> Result<HashMap<String, Seen>, MemoryError> {
    let mut statement = connection.prepare_cached(&format!(
        "SELECT s.item_id,i.created_at_ms,s.provider||':'||s.session_id,COALESCE(s.at_ms,i.created_at_ms),{} \
         FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision JOIN memory_sources s ON s.item_id=i.id AND s.human=0 \
         WHERE i.project_id=?1 AND i.lifecycle='active' AND r.kind='habit'",
        began_told("s.provider", "s.session_id")
    ))?;
    let mut rows = statement.query([project_id])?;
    let mut seen = HashMap::<String, Seen>::new();
    while let Some(row) = rows.next()? {
        let habit = seen.entry(row.get(0)?).or_default();
        habit.told_since = row.get(1)?;
        let at: u64 = row.get(3)?;
        let told: bool = row.get(4)?;
        habit
            .sessions
            .entry(row.get(2)?)
            .and_modify(|(first, last, _)| {
                *first = (*first).min(at);
                *last = (*last).max(at);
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
        "SELECT i.id,COUNT(DISTINCT s.provider||':'||s.session_id),MAX(s.at_ms) FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision JOIN memory_sources s ON s.item_id=i.id AND s.human=0 \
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

/// Leaves notes out of every later search.
fn pass(
    transaction: &Transaction<'_>,
    project_id: &str,
    notes: &[HabitNote],
) -> Result<(), MemoryError> {
    for note in notes {
        transaction.execute(
            "INSERT OR IGNORE INTO habit_notes_passed(project_id,provider,session_id,digest,at_ms) VALUES(?1,?2,?3,?4,?5)",
            params![
                project_id,
                note.provider,
                note.session_id,
                note.digest(),
                note.at_unix_ms
            ],
        )?;
    }
    Ok(())
}

/// Puts notes on a habit, each once, and answers how many were new to it.
/// The note's own words are the source's, with its secrets masked: they are
/// no operator's, so nothing reads them as such. A card with no room for
/// more passes the rest over.
fn attach_notes(
    transaction: &Transaction<'_>,
    project_id: &str,
    item_id: &str,
    revision: u64,
    notes: &[HabitNote],
) -> Result<usize, MemoryError> {
    let mut held: usize = transaction.query_row(
        "SELECT count(*) FROM memory_sources WHERE item_id=?1",
        [item_id],
        |row| row.get(0),
    )?;
    let mut added = 0;
    for note in notes {
        if held >= crate::CARD_SOURCE_LIMIT {
            pass(transaction, project_id, std::slice::from_ref(note))?;
            continue;
        }
        let new = transaction.execute(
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
        held += new;
        added += new;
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

    /// A session that began at `began` and whose receipt, of its start when
    /// `start`, lists the card.
    fn told(store: &mut MemoryStore, session: &str, number: u64, began: u64, start: bool) {
        store
            .connection
            .execute(
                "INSERT INTO session_sources(id,project_id,provider,locator,checkout_path,started_at_ms,updated_at_ms) VALUES(?1,?2,'claude','x','/repo',?3,?3)",
                params![session, P, began],
            )
            .unwrap();
        let key = format!("m{number}@1");
        if start {
            store
                .record_index_receipt(P, "claude", session, "1", &key, began)
                .unwrap();
        } else {
            store
                .record_receipt(P, "claude", session, "1", &key, began)
                .unwrap();
        }
    }

    fn searched(at: u64, seen_through: u64) -> Option<HabitSearch> {
        Some(HabitSearch {
            sought_at_unix_ms: at,
            seen_through_unix_ms: Some(seen_through),
            waiting: false,
        })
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
            std::slice::from_ref(&fresh)
        );
        // The operator forgot it: no session is told, and the same mistake
        // still lands on it instead of being found as new.
        let id = id_of(&store, number);
        store.forget(P, &id).unwrap();
        assert!(start(&store).is_empty());
        assert_eq!(
            store.unsettled_notes(P, all).unwrap(),
            std::slice::from_ref(&fresh)
        );
        assert_eq!(store.known_habits(P).unwrap()[0].item_id, id);
        let again = FoundHabits {
            again: vec![(id, vec![fresh.clone(), fresh])],
            ..FoundHabits::default()
        };
        assert_eq!(keep(&mut store, &again, now() + 1).again, 1, "once");
        assert!(start(&store).is_empty());
        assert!(store.habit_states(P, now()).unwrap().is_empty());
    }

    #[test]
    fn a_passed_note_is_let_go_once_no_search_could_be_handed_it() {
        let (_temp, mut store) = store();
        let passed = note("d", now(), "read the wrong file");
        let found = FoundHabits {
            passed: vec![passed.clone()],
            ..FoundHabits::default()
        };
        keep(&mut store, &found, now());
        assert!(
            store
                .unsettled_notes(P, vec![passed.clone()])
                .unwrap()
                .is_empty()
        );
        let later = now() + HABIT_WINDOW_MS + 1_000;
        keep(&mut store, &FoundHabits::default(), later);
        assert_eq!(store.unsettled_notes(P, vec![passed]).unwrap().len(), 1);
    }

    #[test]
    fn a_habit_is_quiet_once_told_while_other_mistakes_went_on_being_noted() {
        let (_temp, mut store) = store();
        let at = now();
        // Seen three times over two days: two days would have shown it three
        // times more, and three days is the least.
        let number = keep(&mut store, &found("Close standard input", at), at).created[0];
        let state = |store: &mut MemoryStore, days: u64| {
            let through = at + days * DAY_MS;
            let found = FoundHabits {
                search: searched(through, through),
                ..FoundHabits::default()
            };
            keep(store, &found, through);
            store.habit_states(P, through).unwrap()[&number]
        };
        assert!(!state(&mut store, 1).quiet, "no session was told");
        for session in ["d", "e", "f"] {
            told(&mut store, session, number, at + 1, true);
        }
        assert!(!store.habit_states(P, at + 90 * DAY_MS).unwrap()[&number].quiet);
        assert!(!state(&mut store, 2).quiet);
        assert_eq!(
            state(&mut store, 3),
            HabitState {
                sessions: 3,
                given: true,
                repeated: 0,
                quiet: true
            }
        );
    }

    #[test]
    fn only_a_session_that_began_with_a_habit_repeats_it_and_any_sighting_ends_the_quiet() {
        let (_temp, mut store) = store();
        let at = now();
        let number = keep(&mut store, &found("Close standard input", at), at).created[0];
        for session in ["d", "e", "f"] {
            told(&mut store, session, number, at + 1, true);
        }
        // Began before the card and was given it later, or was given it by a
        // prompt and not at its start.
        told(&mut store, "older", number, at - DAY_MS, true);
        told(&mut store, "prompted", number, at + 1, false);
        let through = at + 30 * DAY_MS;
        let id = id_of(&store, number);
        let mut seen = |session: &str| {
            let found = FoundHabits {
                again: vec![(id.clone(), vec![note(session, at + DAY_MS, "again")])],
                search: searched(through, through),
                ..FoundHabits::default()
            };
            keep(&mut store, &found, through);
            store.habit_states(P, through).unwrap()[&number]
        };
        for session in ["older", "prompted", "untold"] {
            let state = seen(session);
            assert_eq!((state.repeated, state.quiet), (0, false), "{session}");
        }
        assert_eq!(seen("d").repeated, 1);
        assert_eq!(seen("d").sessions, 7);
        // Its one session that knew is named once, with where it worked.
        assert_eq!(
            store.told_repeats(P).unwrap(),
            [ToldRepeat {
                number,
                provider: "claude".into(),
                session_id: "d".into(),
                checkout: "/repo".into(),
                at_unix_ms: at + DAY_MS,
            }]
        );
        assert_eq!(
            store.told_habits(P, through).unwrap(),
            [(number, "Close standard input".to_owned())]
        );
    }

    #[test]
    fn a_habit_seen_again_never_ages_and_an_archived_one_comes_back() {
        let (_temp, mut store) = store();
        let at = now();
        let number = keep(&mut store, &found("Close standard input", at), at).created[0];
        let id = id_of(&store, number);
        let seen = |session: &str, at: u64| FoundHabits {
            again: vec![(id.clone(), vec![note(session, at, "again")])],
            ..FoundHabits::default()
        };
        keep(&mut store, &seen("d", at + 50 * DAY_MS), at + 50 * DAY_MS);
        let report = store.age_cards(P, at + 70 * DAY_MS).unwrap();
        assert!(report.staled.is_empty() && report.archived.is_empty());
        let report = store.age_cards(P, at + 120 * DAY_MS).unwrap();
        assert_eq!(report.archived, [number]);
        assert!(start(&store).is_empty());
        keep(&mut store, &seen("e", at + 121 * DAY_MS), at + 121 * DAY_MS);
        assert_eq!(start(&store).len(), 1);
    }

    /// A conversation's answer about the habit `target`, from the operator's
    /// words or an agent's alone.
    fn told_of(relation: CandidateRelation, human: bool) -> Candidate {
        Candidate {
            text: "Leave standard input open".into(),
            title: String::new(),
            aliases: vec![],
            kind: CandidateKind::Rule,
            confidence: 0.9,
            salience: 0.9,
            source_offsets: vec![1, 2],
            human_offsets: if human { vec![1] } else { vec![] },
            source_times: [(1, now() + 1), (2, now() + 1)].into(),
            source_words: Default::default(),
            cited_paths: vec![],
            relation,
        }
    }

    fn conversation(store: &mut MemoryStore, session: &str, answer: Candidate) -> ApplySummary {
        store
            .apply_candidates(
                &AnalysisBatch {
                    id: session.into(),
                    project_id: P.into(),
                    provider: "claude".into(),
                    analysis_provider: "claude".into(),
                    session_id: session.into(),
                    content_hash: session.into(),
                    created_at_unix_ms: now() + 2,
                },
                &[answer],
            )
            .unwrap()
    }

    #[test]
    fn a_conversation_changes_a_habit_only_by_the_operators_words_and_is_no_sighting() {
        let (_temp, mut store) = store();
        let habit = found("Close standard input for ssh", now());
        let number = keep(&mut store, &habit, now()).created[0];
        let id = id_of(&store, number);
        assert_eq!(
            store
                .similar(P, "standard input for ssh", 30, 65_536)
                .unwrap()
                .len(),
            1
        );
        for (session, human) in [("agrees", false), ("asks", true)] {
            let same = CandidateRelation::Same {
                target_id: id.clone(),
            };
            conversation(&mut store, session, told_of(same, human));
            assert_eq!(start(&store)[0].habit, Some(3), "{session}");
        }
        let conflicts = CandidateRelation::Conflicts {
            target_id: id.clone(),
        };
        assert_eq!(
            conversation(&mut store, "agent", told_of(conflicts, false)).kept,
            1
        );
        assert_eq!(start(&store)[0].text, "Close standard input for ssh");
        let other = conversation(&mut store, "other", told_of(CandidateRelation::New, true));
        let CandidateOutcome::Created { number } = other.outcomes[0] else {
            panic!("a new card");
        };
        let merge = Merge {
            keep_id: id_of(&store, number),
            absorbed_ids: vec![id.clone()],
        };
        let transaction = store.connection.transaction().unwrap();
        let batch = AnalysisBatch {
            id: "merge".into(),
            project_id: P.into(),
            provider: "claude".into(),
            analysis_provider: "claude".into(),
            session_id: "merge".into(),
            content_hash: "merge".into(),
            created_at_unix_ms: now(),
        };
        assert_eq!(
            merges::apply(&transaction, &batch, &merge).unwrap(),
            Err("card_is_a_habit")
        );
        drop(transaction);
        // The operator takes it back: their words stand in its place, and its
        // notes stay settled.
        let supersedes = CandidateRelation::Supersedes { target_id: id };
        assert_eq!(
            conversation(&mut store, "said", told_of(supersedes, true)).superseded,
            1
        );
        assert!(start(&store).iter().all(|line| line.habit.is_none()));
        assert!(
            store
                .unsettled_notes(P, habit.new[0].notes.clone())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_card_is_found_by_its_own_name() {
        let (_temp, mut store) = store();
        keep(&mut store, &found("Close standard input", now()), now());
        assert_eq!(store.search(P, "m1", 10).unwrap()[0].number, 1);
        assert!(store.search(P, "m2", 10).unwrap().is_empty());
    }

    #[test]
    fn a_habit_corrected_into_another_card_keeps_its_notes_settled() {
        let (_temp, mut store) = store();
        let habit = found("Close standard input", now());
        let number = keep(&mut store, &habit, now()).created[0];
        let id = id_of(&store, number);
        store
            .apply_candidates(
                &AnalysisBatch {
                    id: "said".into(),
                    project_id: P.into(),
                    provider: "claude".into(),
                    analysis_provider: "claude".into(),
                    session_id: "said".into(),
                    content_hash: "said".into(),
                    created_at_unix_ms: now(),
                },
                &[Candidate {
                    text: "Leave standard input open".into(),
                    title: String::new(),
                    aliases: vec![],
                    kind: CandidateKind::Rule,
                    confidence: 0.9,
                    salience: 0.9,
                    source_offsets: vec![1],
                    human_offsets: vec![1],
                    source_times: [(1, now())].into(),
                    source_words: Default::default(),
                    cited_paths: vec![],
                    relation: CandidateRelation::Supersedes {
                        target_id: id.clone(),
                    },
                }],
            )
            .unwrap();
        assert!(start(&store).iter().all(|line| line.habit.is_none()));
        let mut notes = habit.new[0].notes.clone();
        assert!(store.unsettled_notes(P, notes.clone()).unwrap().is_empty());
        let later = note("d", now(), "again");
        let again = FoundHabits {
            again: vec![(id, vec![later.clone()])],
            ..FoundHabits::default()
        };
        assert_eq!(keep(&mut store, &again, now()).again, 0);
        notes.push(later);
        assert!(store.unsettled_notes(P, notes).unwrap().is_empty());
    }

    #[test]
    fn a_search_that_reached_its_end_is_remembered_and_one_cut_short_is_not() {
        let (_temp, mut store) = store();
        let at = now();
        keep(&mut store, &found("Close standard input", at), at);
        assert_eq!(store.habit_search(P).unwrap(), None);
        let search = |sought, through, waiting| FoundHabits {
            search: Some(HabitSearch {
                sought_at_unix_ms: sought,
                seen_through_unix_ms: through,
                waiting,
            }),
            ..FoundHabits::default()
        };
        keep(&mut store, &search(at, Some(at), true), at);
        // One cut short leaves its notes waiting and the day unsearched.
        keep(&mut store, &search(at, Some(at), false), at);
        keep(&mut store, &FoundHabits::default(), at + 1);
        assert_eq!(
            store.habit_search(P).unwrap(),
            Some(HabitSearch {
                sought_at_unix_ms: at,
                seen_through_unix_ms: Some(at),
                waiting: true
            })
        );
        // A later one with no note in its window forgets nothing it saw.
        keep(&mut store, &search(at + 1, None, false), at + 1);
        assert_eq!(
            store.habit_search(P).unwrap(),
            Some(HabitSearch {
                sought_at_unix_ms: at + 1,
                seen_through_unix_ms: Some(at),
                waiting: false
            })
        );
        store.set_enabled(P, false, false).unwrap();
        assert!(matches!(
            store.keep_habits(P, "claude", &FoundHabits::default(), at + 3),
            Err(MemoryError::Disabled)
        ));
    }

    #[test]
    fn a_store_of_the_schema_before_gets_the_tables() {
        let (temp, store) = store();
        store
            .connection
            .execute_batch(
                "DROP TABLE habit_searches; DROP TABLE habit_notes_passed; PRAGMA user_version=27;",
            )
            .unwrap();
        drop(store);
        let mut store = MemoryStore::open(&temp.path().join("memory.sqlite3")).unwrap();
        keep(&mut store, &found("Close standard input", now()), now());
        assert_eq!(start(&store).len(), 1);
    }

    #[test]
    fn a_habit_holding_a_secret_is_left_out() {
        let (_temp, mut store) = store();
        let rule = format!("Use the token ghp_{}", "a".repeat(36));
        let summary = keep(&mut store, &found(&rule, now()), now());
        assert_eq!((summary.created.len(), summary.refused), (0, 1));
    }
}
