//! The questions of its session a message of the operator answers by name.
//!
//! `답하기` types the question before the words that answer it (`sessionAnswers`
//! in `web/src/deskQuote.ts`), one question after another, so the agent reads
//! which of its questions each answers and Hide closes those alone: on the row
//! at once (`runtime/plans.rs`) and in the record as the turn is recorded
//! (`links/ledger_store.rs`). `contracts/fixtures/session-answer.json` holds
//! this reader and the web's writer equal. The word in the brackets is in the
//! sender's language, so nothing is decided by it.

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
/// are read past.
pub(crate) fn named_questions(message: &str) -> Vec<String> {
    let lines: Vec<&str> = hide_shell::quote::after_typed_paths(message)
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
            for answer in &case.answers {
                if let Some(question) = &answer.question {
                    assert_eq!(question_line(question), answer.line, "{}", case.case);
                }
            }
        }
    }
}
