//! The questions of its session a message of the operator answers by name.
//!
//! `답하기` types the question before the words that answer it (`sessionAnswers`
//! in `web/src/deskQuote.ts`), one question after another, so the agent reads
//! which of its questions each answers and Hide closes those alone: on the row
//! at once (`runtime/plans.rs`) and in the record as the turn is recorded
//! (`links/ledger_store.rs`). `contracts/fixtures/session-answer.json` holds
//! this reader and the web's writer equal. The word in the brackets is in the
//! sender's language, so nothing is decided by it.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// The longest question a line carries, in characters; longer, it ends in `…`.
const QUESTION_LINE_CHARS: usize = 200;

/// A question's words as the line that names it: on one line, no longer than
/// [`QUESTION_LINE_CHARS`].
pub(crate) fn question_line(question: &str) -> String {
    let line = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= QUESTION_LINE_CHARS {
        return line;
    }
    let cut: String = line.chars().take(QUESTION_LINE_CHARS - 1).collect();
    format!("{cut}…")
}

/// The questions `message` answers by name, each as its [`question_line`], in
/// their order; empty for a message that does not begin with one, which
/// answers every question before it. The files a composer put before the words
/// are read past, and so is the block Claude Code records a message of
/// several lines in, since Hide pastes it (`hide_session::pasted`).
pub(crate) fn named_questions(message: &str) -> Vec<String> {
    let message = hide_session::pasted::typed_text(message);
    let lines: Vec<&str> = hide_shell::quote::after_typed_paths(&message)
        .split('\n')
        .collect();
    let named = |at: usize| {
        let alone = (at == 0 || lines[at - 1].is_empty())
            && lines.get(at + 1).is_none_or(|next| next.is_empty());
        let (_, line) = lines[at].strip_prefix("> [")?.split_once(']')?;
        let line = line.strip_prefix(' ').filter(|line| !line.is_empty())?;
        alone.then(|| line.to_owned())
    };
    if named(0).is_none() {
        return Vec::new();
    }
    (0..lines.len()).filter_map(named).collect()
}

/// Whether a message that names `named` answers `question`: one that names
/// none answers every question asked before it.
pub(crate) fn settles(named: &[String], question: &str) -> bool {
    named.is_empty() || named.contains(&question_line(question))
}

/// What the operator's messages to a session answered, as its row reads it
/// until the record does: a later answer to one question leaves the ones
/// before it answered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Answered {
    /// When the newest message that named no question came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    every_unix_ms: Option<u64>,
    /// The questions the messages after it named, oldest first, at most as
    /// many as a session's record holds.
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    named: VecDeque<Named>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Named {
    line: String,
    at_unix_ms: u64,
}

impl Answered {
    /// Takes in one message of the operator; one read again changes nothing.
    pub(crate) fn note(&mut self, message: &str, at_unix_ms: u64) {
        let lines = named_questions(message);
        if lines.is_empty() {
            self.every_unix_ms = self.every_unix_ms.max(Some(at_unix_ms));
        }
        // A longer line is no question's, so it answers none.
        for line in lines
            .into_iter()
            .filter(|line| line.chars().count() <= QUESTION_LINE_CHARS)
        {
            let known = self.named.iter().position(|kept| kept.line == line);
            let at_unix_ms = known
                .and_then(|at| self.named.remove(at))
                .map_or(at_unix_ms, |kept| kept.at_unix_ms.max(at_unix_ms));
            self.named.push_back(Named { line, at_unix_ms });
        }
        let every = self.every_unix_ms;
        self.named.retain(|kept| Some(kept.at_unix_ms) > every);
        while self.named.len() > crate::links::ledger::MISSED_LIMIT {
            self.named.pop_front();
        }
    }

    /// Whether one of them answered `question`, asked at `asked_unix_ms`.
    pub(crate) fn settles(&self, question: &str, asked_unix_ms: u64) -> bool {
        self.every_unix_ms.is_some_and(|at| at >= asked_unix_ms)
            || self.named.iter().any(|kept| {
                kept.at_unix_ms >= asked_unix_ms
                    && settles(std::slice::from_ref(&kept.line), question)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Fixture {
        written: Vec<Case>,
        read: Vec<Case>,
    }

    #[derive(serde::Deserialize)]
    struct Case {
        case: String,
        text: String,
        answers: Vec<Answer>,
    }

    #[derive(serde::Deserialize)]
    struct Answer {
        question: Option<String>,
        line: String,
    }

    /// `web/src/deskQuote.test.ts` writes and reads the same cases.
    #[test]
    fn a_message_names_the_questions_the_web_typed_before_its_answers() {
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../contracts/fixtures/session-answer.json"))
                .unwrap();
        assert!(!fixture.written.is_empty() && !fixture.read.is_empty());
        for case in fixture.written.iter().chain(&fixture.read) {
            let lines: Vec<&str> = case.answers.iter().map(|one| one.line.as_str()).collect();
            assert_eq!(named_questions(&case.text), lines, "{}", case.case);
            // As Claude Code 2.1.358 records a paste of four lines or more.
            let pasted = format!(
                "\n\n<pasted_content id=\"9343\">\n{}\n</pasted_content id=\"9343\">\n",
                case.text
            );
            assert_eq!(named_questions(&pasted), lines, "{} pasted", case.case);
            for answer in &case.answers {
                if let Some(question) = &answer.question {
                    assert_eq!(question_line(question), answer.line, "{}", case.case);
                }
            }
        }
    }
}
