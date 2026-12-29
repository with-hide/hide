//! Once a day, what agents of a Project keep getting wrong (`hide_memory`'s
//! `store::habits`). The end of a turn already named where its agent lost
//! time and the suggestion area keeps those notes for its own runs; the pass
//! reads them there, sorts them by the mistake behind them, and keeps the
//! ones worth telling every new session as cards.
//!
//! Only what an agent can avoid by knowing it comes here. A tool or script
//! that fails whatever the agent does needs its code changed, which is what
//! 제안 is for.
//!
//! A search is the last thing a pass does and its failure is its own: it
//! waits longer each time, up to a day, and takes nothing from the
//! conversations' analysis.

use std::collections::HashMap;
use std::path::Path;

use hide_ai::{AiError, AiRequest, AiRouter, CancelToken, OutputLanguage};
use hide_memory::{
    FoundHabits, HABIT_CHECKS_PER_SEARCH, HABIT_WINDOW_MS, HabitNote, HabitSearch, Judged,
    MemoryStore, NumberedNotes, RetrievalQuery, VerifyError, check_request, find_request,
    parse_check, parse_found,
};
use serde_json::{Value, json};

use super::memory::digest;
use super::memory_analysis::{AnalysisFailure, FailureScope, admit_call};
use crate::suggestions::ledger::{Observation, SessionRef, Signal};
use crate::suggestions::policy::DAY_MS;
use crate::suggestions::store::improvement_notes;

/// How long a Project whose search failed waits for the next; twice as long
/// after each further failure, and never longer than a day.
const RETRY_AFTER_MS: u64 = 60 * 60 * 1_000;

/// The Projects whose search failed, as the runtime keeps them between
/// passes.
pub(super) type HabitWaits = HashMap<String, HabitWait>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct HabitWait {
    since_unix_ms: u64,
    for_ms: u64,
}

impl HabitWait {
    /// The wait is over, or was begun by a clock that ran ahead.
    fn over(self, now_unix_ms: u64) -> bool {
        now_unix_ms
            .checked_sub(self.since_unix_ms)
            .is_none_or(|passed| passed >= self.for_ms)
    }
}

/// What one Project's search did, for the pass.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Sought {
    /// A question was asked, so the pass asks for no other Project.
    pub(super) asked: bool,
    /// A habit was found, or a known one seen again.
    pub(super) changed: bool,
    /// The habits sessions made although they began with them, as 제안
    /// counts a memory that was not followed.
    pub(super) repeated: Vec<Observation>,
}

/// Who answers a search, and in which language.
pub(super) struct Asker<'a> {
    pub(super) router: &'a AiRouter,
    pub(super) language: OutputLanguage,
    pub(super) cancel: &'a CancelToken,
}

/// Looks for habits in the Project's notes since `since_unix_ms`, unless it
/// was looked at within the day or waits after a failure.
pub(super) fn seek(
    asker: &Asker<'_>,
    store: &mut MemoryStore,
    suggestions: &Path,
    project_id: &str,
    since_unix_ms: u64,
    now_unix_ms: u64,
    waits: &mut HabitWaits,
) -> Sought {
    let mut sought = Sought::default();
    let waited = waits.get(project_id).copied();
    if waited.is_some_and(|wait| !wait.over(now_unix_ms)) {
        return sought;
    }
    let searched = search(
        asker,
        store,
        suggestions,
        project_id,
        since_unix_ms,
        now_unix_ms,
        &mut sought,
    );
    let Err(failure) = searched else {
        waits.remove(project_id);
        return sought;
    };
    let (reason, message) = match &failure {
        // The next pass asks again, or never: Memory was turned off.
        AnalysisFailure::Cancelled | AnalysisFailure::Disabled => return sought,
        AnalysisFailure::Deferred(reason) => (*reason, None),
        AnalysisFailure::Provider(error) => (error.class(), None),
        AnalysisFailure::Local(message) => ("local", Some(message)),
    };
    let wait = HabitWait {
        since_unix_ms: now_unix_ms,
        for_ms: waited.map_or(RETRY_AFTER_MS, |wait| (wait.for_ms * 2).min(DAY_MS)),
    };
    waits.insert(project_id.to_owned(), wait);
    crate::diagnostic!(json!({
        "component": "memory", "kind": "habits.failed",
        "project_id": project_id, "reason": reason, "message": message,
    }));
    sought
}

fn local(error: impl ToString) -> AnalysisFailure {
    AnalysisFailure::Local(error.to_string())
}

fn search(
    asker: &Asker<'_>,
    store: &mut MemoryStore,
    suggestions: &Path,
    project_id: &str,
    since_unix_ms: u64,
    now_unix_ms: u64,
    sought: &mut Sought,
) -> Result<(), AnalysisFailure> {
    let last = store.habit_search(project_id).map_err(local)?;
    // One stamped later than now was made by a clock that ran ahead.
    if last.is_some_and(|last| {
        now_unix_ms
            .checked_sub(last.sought_at_unix_ms)
            .is_some_and(|passed| passed < DAY_MS)
    }) {
        return Ok(());
    }
    let since = since_unix_ms
        .max(store.project_began(project_id).map_err(local)?)
        .max(now_unix_ms.saturating_sub(HABIT_WINDOW_MS));
    let all = improvement_notes(suggestions, project_id, since)
        .map_err(local)?
        .into_iter()
        .map(|note| HabitNote {
            provider: note.session.agent,
            session_id: note.session.id,
            at_unix_ms: note.at_unix_ms,
            text: note.text,
        })
        .collect::<Vec<_>>();
    let seen_through = all.iter().map(|note| note.at_unix_ms).max();
    let notes = NumberedNotes::fitting(store.unsettled_notes(project_id, all).map_err(local)?);
    let known = store.known_habits(project_id).map_err(local)?;
    // With nothing said since the last search and nothing left by it, or too
    // little for a habit and none known to be seen again, the day is looked
    // at without a question.
    let news = notes.newest_unix_ms() > last.map(|last| last.sought_at_unix_ms)
        || last.is_some_and(|last| last.waiting);
    let mut run = Run {
        asker,
        project_id,
        now: now_unix_ms,
        sought,
        provider: String::new(),
    };
    let mut found = FoundHabits::default();
    let ended = if news && (notes.enough() || !known.is_empty()) {
        run.ask_about(store, &notes, &known, &mut found)
    } else {
        Ok(Ended::default())
    };
    // What a search found before it was cut short is kept, and the search is
    // made again for the rest.
    found.search = ended.as_ref().ok().map(|ended| HabitSearch {
        sought_at_unix_ms: now_unix_ms,
        // A note nobody sorted may be a known mistake again.
        seen_through_unix_ms: seen_through.filter(|_| !ended.unsorted),
        waiting: ended.waiting,
    });
    let provider = run.provider;
    let kept = store
        .keep_habits(project_id, &provider, &found, now_unix_ms)
        .map_err(|error| match error {
            hide_memory::MemoryError::Disabled => AnalysisFailure::Disabled,
            error => local(error),
        })?;
    sought.changed = !kept.created.is_empty() || kept.again > 0;
    if kept.again > 0 {
        // All of them each time: the ledger keeps a habit and a session once.
        sought.repeated = store
            .told_repeats(project_id)
            .map_err(local)?
            .into_iter()
            .map(repeated)
            .collect();
    }
    if sought.asked {
        crate::diagnostic!(json!({
            "component": "memory", "kind": "habits.sought",
            "project_id": project_id, "created": kept.created, "again": kept.again,
            "refused": kept.refused, "passed": found.passed.len(),
            "waiting": found.search.map(|search| search.waiting),
        }));
    }
    ended.map(|_| ())
}

fn repeated(repeat: hide_memory::ToldRepeat) -> Observation {
    Observation {
        signal: Signal::MemoryIgnored,
        tag: hide_memory::card_name(repeat.number),
        session: Some(SessionRef {
            agent: repeat.provider,
            id: repeat.session_id,
        }),
        pr: None,
        checkout: Some(repeat.checkout),
        at_unix_ms: repeat.at_unix_ms,
        always: false,
        head: None,
        improvement: None,
        // The operator said nothing here.
        said: None,
        item: None,
    }
}

/// How a search that reached its end left the notes.
#[derive(Default)]
struct Ended {
    /// A group is left for the next search: past the day's checks, or
    /// answered unusably.
    waiting: bool,
    /// The notes were not sorted at all.
    unsorted: bool,
}

/// One search's questions.
struct Run<'a> {
    asker: &'a Asker<'a>,
    project_id: &'a str,
    now: u64,
    sought: &'a mut Sought,
    /// The agent that answered last.
    provider: String,
}

impl Run<'_> {
    /// Asks both questions.
    fn ask_about(
        &mut self,
        store: &MemoryStore,
        notes: &NumberedNotes,
        known: &[hide_memory::KnownHabit],
        found: &mut FoundHabits,
    ) -> Result<Ended, AnalysisFailure> {
        let request = find_request(
            self.id("find"),
            self.project_id,
            known,
            notes,
            self.asker.language,
        );
        let Some(sorted) = self.ask(store, request, |value| parse_found(value, known, notes))?
        else {
            return Ok(Ended {
                waiting: true,
                unsorted: true,
            });
        };
        found.again = sorted.again;
        let mut waiting = sorted.groups.len() > HABIT_CHECKS_PER_SEARCH;
        let mut given = store
            .retrieve(&RetrievalQuery::session_start(self.project_id))
            .map_err(local)?
            .items
            .into_iter()
            .map(|item| item.text)
            .collect::<Vec<_>>();
        let groups = sorted.groups.into_iter().take(HABIT_CHECKS_PER_SEARCH);
        for (index, group) in groups.enumerate() {
            let request = check_request(
                self.id(&format!("check:{index}")),
                self.project_id,
                &group,
                &given,
                self.asker.language,
            );
            match self.ask(store, request, |value| parse_check(value, &group))? {
                Some(Judged::Habit(habit)) => {
                    given.push(habit.rule.clone());
                    found.new.push(habit);
                }
                Some(Judged::No) => found.passed.extend(group.into_notes()),
                Some(Judged::Unusable) | None => waiting = true,
            }
        }
        Ok(Ended {
            waiting,
            unsorted: false,
        })
    }

    fn id(&self, step: &str) -> String {
        digest(&[self.project_id, step, &self.now.to_string()])
    }

    /// One question, admitted against the day's calls: its answer, or `None`
    /// for one that cannot be used.
    fn ask<T>(
        &mut self,
        store: &MemoryStore,
        request: Result<AiRequest, VerifyError>,
        parse: impl FnOnce(Value) -> Result<T, VerifyError>,
    ) -> Result<Option<T>, AnalysisFailure> {
        let request = request.map_err(local)?;
        admit_call(store)?;
        self.sought.asked = true;
        let answer = self
            .asker
            .router
            .execute(&request, self.asker.cancel)
            .and_then(|answer| {
                self.provider = answer.provider.as_str().to_owned();
                parse(answer.value).map_err(|error| AiError::InvalidOutput(error.to_string()))
            });
        match answer {
            Ok(answer) => Ok(Some(answer)),
            Err(AiError::Cancelled) => Err(AnalysisFailure::Cancelled),
            Err(error) if FailureScope::of(&error) == FailureScope::Input => Ok(None),
            Err(error) => Err(AnalysisFailure::Provider(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::suggestions::ledger::ImprovementKind;
    use crate::suggestions::store::SuggestionStore;
    use hide_ai::{
        AiBackend, AiResponse, Availability, ModelCatalog, NoopLogSink, ProviderId, RouterConfig,
    };
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    /// Answers each question with the next scripted value, or fails when
    /// none is left, and keeps what each was asked.
    struct Scripted {
        answers: Mutex<Vec<Value>>,
        asked: Mutex<Vec<Value>>,
    }

    impl AiBackend for Scripted {
        fn id(&self) -> ProviderId {
            ProviderId::CLAUDE
        }
        fn availability(&self) -> Availability {
            Availability::Ready
        }
        fn models(&self) -> ModelCatalog {
            ModelCatalog::plain(["fixture"])
        }
        fn execute(&self, request: &AiRequest, _: &CancelToken) -> Result<AiResponse, AiError> {
            let asked = serde_json::from_str(&request.input).unwrap();
            self.asked.lock().unwrap().push(asked);
            let mut answers = self.answers.lock().unwrap();
            if answers.is_empty() {
                return Err(AiError::Timeout);
            }
            Ok(AiResponse {
                value: answers.remove(0),
                usage: Default::default(),
            })
        }
    }

    const P: &str = "p";
    const NOW: u64 = 1_000 * DAY_MS;

    struct Fixture {
        _temp: tempfile::TempDir,
        memory: PathBuf,
        suggestions: PathBuf,
        backend: Arc<Scripted>,
        waits: std::cell::RefCell<HabitWaits>,
    }

    impl Fixture {
        /// A Project with Memory on since long ago, and one note in each of
        /// three sessions two days before [`NOW`].
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let memory = hide_memory::database_path(temp.path());
            let store = MemoryStore::open(&memory).unwrap();
            store
                .ensure_project(P, Path::new("/p"), crate::node::TEST_NODE)
                .unwrap();
            store.set_enabled(P, true, true).unwrap();
            rusqlite::Connection::open(&memory)
                .unwrap()
                .execute("UPDATE projects SET created_at_ms=0", [])
                .unwrap();
            let fixture = Self {
                suggestions: crate::suggestions::store::path(temp.path()),
                _temp: temp,
                memory,
                backend: Arc::new(Scripted {
                    answers: Mutex::default(),
                    asked: Mutex::default(),
                }),
                waits: Default::default(),
            };
            for session in ["a", "b", "c"] {
                fixture.slipped(session, NOW - 2 * DAY_MS);
            }
            fixture
        }

        fn slipped(&self, session: &str, at_unix_ms: u64) {
            let (mut store, _) = SuggestionStore::open(&self.suggestions).unwrap();
            let fact = Observation {
                signal: Signal::Improvement,
                tag: format!("ssh in {session} waited for input"),
                session: Some(SessionRef {
                    agent: "claude".into(),
                    id: session.into(),
                }),
                pr: None,
                checkout: None,
                at_unix_ms,
                always: false,
                head: None,
                improvement: Some(ImprovementKind::ToolFriction),
                said: None,
                item: None,
            };
            store.record(P, vec![fact], at_unix_ms).unwrap();
        }

        fn store(&self) -> MemoryStore {
            MemoryStore::open(&self.memory).unwrap()
        }

        fn seek(&self, since: u64, now: u64, answers: Vec<Value>) -> Sought {
            *self.backend.answers.lock().unwrap() = answers;
            let router = AiRouter::new(
                vec![self.backend.clone() as Arc<dyn AiBackend>],
                RouterConfig {
                    priority: vec![ProviderId::CLAUDE.into()],
                    max_transient_attempts: 1,
                    max_invalid_output_attempts: 1,
                    ..RouterConfig::default()
                },
                Arc::new(NoopLogSink),
            );
            let asker = Asker {
                router: &router,
                language: OutputLanguage::English,
                cancel: &CancelToken::new(),
            };
            seek(
                &asker,
                &mut self.store(),
                &self.suggestions,
                P,
                since,
                now,
                &mut self.waits.borrow_mut(),
            )
        }

        fn asked(&self) -> Vec<Value> {
            std::mem::take(&mut self.backend.asked.lock().unwrap())
        }

        fn lines(&self) -> Vec<String> {
            self.store()
                .retrieve(&RetrievalQuery::session_start(P))
                .unwrap()
                .items
                .into_iter()
                .map(|item| item.text)
                .collect()
        }
    }

    fn one_group() -> Value {
        json!({"known": [], "new": [{"rule": "close stdin", "notes": [1, 2, 3]}]})
    }

    fn kept() -> Value {
        json!({"keep": true, "notes": [1, 2, 3], "title": "Close stdin",
            "rule": "Give ssh /dev/null as its input", "why_not": null})
    }

    #[test]
    fn a_mistake_of_three_sessions_becomes_a_line_and_the_next_one_lands_on_it() {
        let fixture = Fixture::new();
        let first = fixture.seek(0, NOW, vec![one_group(), kept()]);
        assert!(first.changed && first.asked);
        assert_eq!(fixture.lines(), ["Give ssh /dev/null as its input"]);
        assert_eq!(fixture.asked().len(), 2);

        // Not again within the day, whatever was said since.
        fixture.slipped("d", NOW + 1);
        fixture.seek(0, NOW + DAY_MS - 1, vec![]);
        assert!(fixture.asked().is_empty());

        // The next day only what is new goes out, beside the known habit.
        let again = json!({"known": [{"habit": 1, "notes": [1]}], "new": []});
        let second = fixture.seek(0, NOW + DAY_MS, vec![again]);
        assert!(second.changed);
        let asked = fixture.asked();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            asked[0]["known"][0]["rule"],
            "Give ssh /dev/null as its input"
        );
        assert_eq!(asked[0]["notes"].as_array().unwrap().len(), 1);
        let states = fixture.store().habit_states(P, NOW + DAY_MS).unwrap();
        assert_eq!(states.values().next().unwrap().sessions, 4);

        // Nothing said since: the day after asks nothing.
        fixture.seek(0, NOW + 2 * DAY_MS, vec![]);
        assert!(fixture.asked().is_empty());
    }

    /// Operator decision 2026-12-29: a session that began with a habit and
    /// made it all the same is named for 제안, once, and one that was not
    /// told is not.
    #[test]
    fn a_session_told_of_a_habit_that_repeats_it_is_named_for_a_suggestion() {
        let fixture = Fixture::new();
        fixture.seek(0, NOW, vec![one_group(), kept()]);
        let mut store = fixture.store();
        let number = *store.habit_states(P, NOW).unwrap().keys().next().unwrap();
        let began = NOW + 60_000;
        for session in ["told", "untold"] {
            store
                .upsert_session_source(&hide_memory::SessionSourceRecord {
                    id: session.into(),
                    project_id: P.into(),
                    provider: "claude".into(),
                    locator: "x".into(),
                    checkout_path: "/p/tree".into(),
                    started_at_unix_ms: Some(began),
                    updated_at_unix_ms: began,
                    unavailable_reason: None,
                })
                .unwrap();
            fixture.slipped(session, began + 1);
        }
        store
            .record_index_receipt(P, "claude", "told", "1", &format!("m{number}@1"), began)
            .unwrap();
        let again = json!({"known": [{"habit": 1, "notes": [1, 2]}], "new": []});
        let sought = fixture.seek(0, NOW + DAY_MS, vec![again]);
        let named = sought
            .repeated
            .iter()
            .map(|fact| {
                (
                    fact.signal,
                    fact.tag.as_str(),
                    fact.session.as_ref().unwrap().id.as_str(),
                    fact.checkout.as_deref(),
                )
            })
            .collect::<Vec<_>>();
        let card = format!("m{number}");
        assert_eq!(
            named,
            [(
                Signal::MemoryIgnored,
                card.as_str(),
                "told",
                Some("/p/tree")
            )]
        );
    }

    #[test]
    fn a_group_that_is_no_habit_is_passed_over_and_not_asked_about_again() {
        let fixture = Fixture::new();
        let refused = json!({"keep": false, "notes": [], "title": null, "rule": null, "why_not": "general advice"});
        let sought = fixture.seek(0, NOW, vec![one_group(), refused]);
        assert!(!sought.changed && fixture.lines().is_empty());
        for session in ["d", "e"] {
            fixture.slipped(session, NOW + 1);
        }
        fixture.asked();
        fixture.seek(0, NOW + DAY_MS, vec![]);
        assert!(fixture.asked().is_empty(), "two sessions are no habit yet");
    }

    #[test]
    fn a_failed_search_waits_longer_each_time_and_an_unusable_answer_a_day() {
        let fixture = Fixture::new();
        let mut at = NOW;
        for wait in [1, 2, 4, 8, 16, 24, 24] {
            assert!(fixture.seek(0, at, vec![]).asked);
            assert_eq!(fixture.asked().len(), 1);
            let next = at + wait * RETRY_AFTER_MS;
            fixture.seek(0, next - 1, vec![]);
            assert!(fixture.asked().is_empty(), "after {wait} h");
            at = next;
        }
        for session in ["d", "e", "f"] {
            fixture.slipped(session, at - 1);
        }
        let unusable = json!({"nothing": "asked for"});
        assert!(!fixture.seek(0, at, vec![unusable]).changed);
        assert_eq!(fixture.asked().len(), 1);
        let search = fixture.store().habit_search(P).unwrap().unwrap();
        assert_eq!((search.seen_through_unix_ms, search.waiting), (None, true));
        fixture.seek(0, at + 1, vec![one_group(), kept()]);
        assert!(fixture.asked().is_empty());
        // Nothing was said since, and what was left is asked about again.
        let next = fixture.seek(0, at + DAY_MS, vec![one_group(), kept()]);
        assert!(next.changed);
    }

    #[test]
    fn what_was_found_before_a_failure_is_kept_and_the_rest_asked_again() {
        let fixture = Fixture::new();
        for session in ["d", "e", "f"] {
            fixture.slipped(session, NOW - DAY_MS);
        }
        let two = json!({"known": [], "new": [
            {"rule": "one", "notes": [1, 2, 3]}, {"rule": "two", "notes": [4, 5, 6]}]});
        assert!(fixture.seek(0, NOW, vec![two, kept()]).changed);
        assert_eq!(fixture.lines().len(), 1);
        assert_eq!(fixture.asked().len(), 3);
        fixture.seek(0, NOW + RETRY_AFTER_MS, vec![one_group(), kept()]);
        let asked = fixture.asked();
        assert_eq!(asked[0]["notes"].as_array().unwrap().len(), 3);
        assert_eq!(fixture.lines().len(), 2);

        // The next day one new note is the known mistake again and the check
        // of an older group fails: the retry asks about that group, though
        // nothing was said since.
        for session in ["g", "h", "i"] {
            fixture.slipped(session, NOW - DAY_MS);
        }
        let day = NOW + RETRY_AFTER_MS + DAY_MS;
        fixture.slipped("j", day - 1);
        let sorted = json!({"known": [{"habit": 1, "notes": [1]}],
            "new": [{"rule": "three", "notes": [2, 3, 4]}]});
        assert!(fixture.seek(0, day, vec![sorted]).changed);
        fixture.asked();
        fixture.seek(0, day + RETRY_AFTER_MS, vec![one_group(), kept()]);
        assert_eq!(fixture.asked()[0]["notes"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn a_search_stamped_by_a_clock_that_ran_ahead_holds_nothing() {
        let fixture = Fixture::new();
        fixture.seek(0, NOW + 5 * DAY_MS, vec![one_group(), kept()]);
        fixture.asked();
        fixture.slipped("d", NOW + 6 * DAY_MS);
        let again = json!({"known": [{"habit": 1, "notes": [1]}], "new": []});
        assert!(fixture.seek(0, NOW, vec![again]).changed);
    }

    #[test]
    fn notes_from_before_memory_was_on_are_never_sent() {
        let fixture = Fixture::new();
        fixture.seek(NOW - DAY_MS, NOW, vec![one_group(), kept()]);
        assert!(fixture.asked().is_empty());
        assert!(fixture.lines().is_empty());
    }
}
