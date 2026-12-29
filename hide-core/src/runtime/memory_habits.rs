//! Once a day, what agents of a Project keep getting wrong (`hide_memory`'s
//! `store::habits`). The end of a turn already named where its agent lost
//! time and the suggestion area keeps those notes for its own runs; the pass
//! reads them there, sorts them by the mistake behind them, and keeps the
//! ones worth telling every new session as cards.
//!
//! Only what an agent can avoid by knowing it comes here. A tool or script
//! that fails whatever the agent does needs its code changed, which is what
//! 제안 is for.

use std::path::Path;

use hide_ai::{AiError, AiRequest, AiRouter, CancelToken, OutputLanguage};
use hide_memory::{
    FoundHabits, HABIT_CHECKS_PER_SEARCH, HABIT_WINDOW_MS, HabitNote, MemoryStore, NumberedNotes,
    RetrievalQuery, Sorted, VerifyError, check_request, find_request, parse_check, parse_found,
};
use serde_json::{Value, json};

use super::memory::digest;
use super::memory_analysis::{AnalysisFailure, FailureScope, admit_call};
use crate::suggestions::policy::DAY_MS;
use crate::suggestions::store::improvement_notes;

/// What the day's search did, for the pass.
#[derive(Debug, Default)]
pub(super) struct Sought {
    /// A habit was found, or a known one seen again.
    pub(super) changed: bool,
    pub(super) answered: bool,
    pub(super) error: Option<AiError>,
    /// The agent that answered last.
    provider: String,
}

/// Who answers a search, and in which language.
pub(super) struct Asker<'a> {
    pub(super) router: &'a AiRouter,
    pub(super) language: OutputLanguage,
    pub(super) cancel: &'a CancelToken,
}

/// Looks for habits in the Project's notes since `since_unix_ms`, unless it
/// was looked at within the day. A search the provider failed is not the
/// day's and is made again once the Project's wait is over; an answer that
/// cannot be used is, so it is not asked at every pass.
pub(super) fn seek(
    asker: &Asker<'_>,
    store: &mut MemoryStore,
    suggestions: &Path,
    project_id: &str,
    since_unix_ms: u64,
    now_unix_ms: u64,
) -> Sought {
    let mut sought = Sought::default();
    match search(
        asker,
        store,
        suggestions,
        project_id,
        since_unix_ms,
        now_unix_ms,
        &mut sought,
    ) {
        Ok(())
        | Err(
            AnalysisFailure::Cancelled | AnalysisFailure::Disabled | AnalysisFailure::Deferred(_),
        ) => {}
        Err(AnalysisFailure::Provider(error)) => sought.error = Some(error),
        Err(AnalysisFailure::Local(message)) => crate::diagnostic!(json!({
            "component": "memory", "kind": "habits.failed",
            "project_id": project_id, "message": message,
        })),
    }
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
    let last = store.habits_sought_at(project_id).map_err(local)?;
    if last.is_some_and(|last| now_unix_ms.saturating_sub(last) < DAY_MS) {
        return Ok(());
    }
    let since = since_unix_ms
        .max(store.project_began(project_id).map_err(local)?)
        .max(now_unix_ms.saturating_sub(HABIT_WINDOW_MS));
    let notes = improvement_notes(suggestions, project_id, since)
        .map_err(local)?
        .into_iter()
        .map(|note| HabitNote {
            provider: note.session.agent,
            session_id: note.session.id,
            at_unix_ms: note.at_unix_ms,
            text: note.text,
        })
        .collect();
    let notes = NumberedNotes::fitting(store.unsettled_notes(project_id, notes).map_err(local)?);
    let known = store.known_habits(project_id).map_err(local)?;
    let id = |step: &str| digest(&[project_id, step, &now_unix_ms.to_string()]);
    // With nothing said since the last search, or too little for a habit and
    // none known to be seen again, the day is looked at without a question.
    let ask = notes.newest_unix_ms() > last && (notes.enough() || !known.is_empty());
    let sorted = if ask {
        let request = find_request(id("find"), project_id, &known, &notes, asker.language);
        asker.ask(store, request, sought, |value| {
            parse_found(value, &known, &notes)
        })?
    } else {
        None
    };
    let Sorted { again, groups } = sorted.unwrap_or_default();
    let mut found = FoundHabits {
        again,
        ..FoundHabits::default()
    };
    let mut given = store
        .retrieve(&RetrievalQuery::session_start(project_id))
        .map_err(local)?
        .items
        .into_iter()
        .map(|item| item.text)
        .collect::<Vec<_>>();
    let asked = groups.len().min(HABIT_CHECKS_PER_SEARCH);
    let mut stopped = None;
    for (index, group) in groups.into_iter().take(asked).enumerate() {
        let request = check_request(
            id(&format!("check:{index}")),
            project_id,
            &group,
            &given,
            asker.language,
        );
        match asker.ask(store, request, sought, |value| parse_check(value, &group)) {
            Ok(Some(Some(habit))) => {
                given.push(habit.rule.clone());
                found.new.push(habit);
            }
            Ok(Some(None)) => found.passed.extend(group.into_notes()),
            // An answer nobody can use settles nothing: the notes wait.
            Ok(None) => {}
            Err(failure) => {
                stopped = Some(failure);
                break;
            }
        }
    }
    // What was found before a stop is kept, and the notes no question
    // settled wait for the next day's search.
    if matches!(stopped, Some(AnalysisFailure::Cancelled)) {
        return Err(AnalysisFailure::Cancelled);
    }
    let kept = store
        .keep_habits(project_id, &sought.provider, &found, now_unix_ms)
        .map_err(|error| match error {
            hide_memory::MemoryError::Disabled => AnalysisFailure::Disabled,
            error => local(error),
        })?;
    sought.changed = !kept.created.is_empty() || kept.again > 0;
    if ask {
        crate::diagnostic!(json!({
            "component": "memory", "kind": "habits.sought",
            "project_id": project_id, "groups": asked, "created": kept.created,
            "again": kept.again, "refused": kept.refused, "passed": found.passed.len(),
            "stopped": stopped.is_some(),
        }));
    }
    match stopped {
        Some(failure) => Err(failure),
        None => Ok(()),
    }
}

impl Asker<'_> {
    /// One question, admitted against the day's calls: its answer, or `None`
    /// for one that cannot be used.
    fn ask<T>(
        &self,
        store: &MemoryStore,
        request: Result<AiRequest, VerifyError>,
        sought: &mut Sought,
        parse: impl FnOnce(Value) -> Result<T, VerifyError>,
    ) -> Result<Option<T>, AnalysisFailure> {
        let request = request.map_err(local)?;
        admit_call(store)?;
        let answer = self
            .router
            .execute(&request, self.cancel)
            .and_then(|answer| {
                sought.provider = answer.provider.as_str().to_owned();
                parse(answer.value).map_err(|error| AiError::InvalidOutput(error.to_string()))
            });
        match answer {
            Ok(answer) => {
                sought.answered = true;
                Ok(Some(answer))
            }
            Err(AiError::Cancelled) => Err(AnalysisFailure::Cancelled),
            Err(error) if FailureScope::of(&error) == FailureScope::Input => Ok(None),
            Err(error) => Err(AnalysisFailure::Provider(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::suggestions::ledger::{ImprovementKind, Observation, SessionRef, Signal};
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
            seek(&asker, &mut self.store(), &self.suggestions, P, since, now)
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
        assert!(first.changed && first.answered && first.error.is_none());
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
    fn a_failed_search_is_made_again_and_an_unusable_answer_is_the_days() {
        let fixture = Fixture::new();
        let failed = fixture.seek(0, NOW, vec![]);
        assert!(matches!(failed.error, Some(AiError::Timeout)));
        fixture.asked();
        let unusable = fixture.seek(0, NOW + 1, vec![json!({"nothing": "asked for"})]);
        assert!(unusable.error.is_none() && !unusable.changed);
        assert_eq!(fixture.asked().len(), 1);
        fixture.seek(0, NOW + 2, vec![one_group(), kept()]);
        assert!(fixture.asked().is_empty());
    }

    #[test]
    fn what_was_found_before_a_failure_is_kept() {
        let fixture = Fixture::new();
        for session in ["d", "e", "f"] {
            fixture.slipped(session, NOW - DAY_MS);
        }
        let two = json!({"known": [], "new": [
            {"rule": "one", "notes": [1, 2, 3]}, {"rule": "two", "notes": [4, 5, 6]}]});
        let sought = fixture.seek(0, NOW, vec![two, kept()]);
        assert!(sought.changed && sought.error.is_some());
        assert_eq!(fixture.lines().len(), 1);
        let store = fixture.store();
        let notes = improvement_notes(&fixture.suggestions, P, 0).unwrap();
        let notes = notes
            .into_iter()
            .map(|note| HabitNote {
                provider: note.session.agent,
                session_id: note.session.id,
                at_unix_ms: note.at_unix_ms,
                text: note.text,
            })
            .collect();
        assert_eq!(store.unsettled_notes(P, notes).unwrap().len(), 3);
    }

    #[test]
    fn notes_from_before_memory_was_on_are_never_sent() {
        let fixture = Fixture::new();
        fixture.seek(NOW - DAY_MS, NOW, vec![one_group(), kept()]);
        assert!(fixture.asked().is_empty());
        assert!(fixture.lines().is_empty());
    }
}
