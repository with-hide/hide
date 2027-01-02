//! The `hide todo` commands (`docs/ui-behavior/task-board.md`, The command
//! line) and the first words an agent a to-do is handed to starts with. The
//! runtime half, which also follows each run, is `runtime/todos.rs`.

use serde::{Deserialize, Serialize};

use crate::local_issues::{Criterion, LocalIssue};

/// The longest id a command names a to-do by.
const ID_LIMIT: usize = 4 * 1024;

/// One `hide todo` command. A to-do is named as `hide todo list` prints it;
/// the three that leave it out mean the one the calling agent was handed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "verb", rename_all = "snake_case", deny_unknown_fields)]
pub enum TodoCommand {
    List {
        #[serde(default)]
        place: Option<TodoPlace>,
    },
    Show {
        #[serde(default)]
        id: Option<String>,
    },
    Add {
        title: String,
        #[serde(default)]
        place: Option<TodoPlace>,
        #[serde(default)]
        parts: TodoParts,
    },
    Edit {
        id: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        place: Option<TodoPlace>,
        #[serde(default)]
        parts: TodoParts,
    },
    /// The agent's own line for a criterion the operator left blank.
    Criterion {
        line: String,
    },
    Done {
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        because: Option<String>,
    },
    Reopen {
        id: String,
    },
    /// Takes an open to-do from its agent, or out of the line of starts.
    Stop {
        id: String,
    },
    Start {
        id: String,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        profile: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        effort: Option<String>,
        /// The words for this time only.
        #[serde(default)]
        brief: Option<String>,
        /// A new working folder, or the project's own folder as it is.
        worktree: bool,
    },
    /// Tells its agent at once that the to-do changed.
    Tell {
        id: String,
    },
}

/// Where a to-do is: a project, by a folder in it, or none (`내 일`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TodoPlace {
    Repo(String),
    Own,
}

/// The written parts of a to-do a command names; one left out stays.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TodoParts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo: Option<String>,
    /// `confirm`, `merge` or a sentence; a blank one takes it away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub criterion: Option<String>,
}

impl TodoParts {
    pub(crate) fn criterion(&self) -> Option<Criterion> {
        self.criterion.as_deref().map(criterion_of)
    }
}

/// The criterion a word on the command line names.
fn criterion_of(text: &str) -> Criterion {
    match text.trim() {
        "confirm" => Criterion::Confirm,
        "merge" => Criterion::Merge,
        said => Criterion::Said {
            text: said.to_owned(),
        },
    }
}

impl TodoCommand {
    /// Whether the command may reach the core: no id is empty, over the limit
    /// or has a control character. What a part holds is the store's to judge.
    pub fn valid(&self) -> bool {
        let id = match self {
            Self::List { .. } | Self::Add { .. } | Self::Criterion { .. } => return true,
            Self::Show { id } | Self::Done { id, .. } => match id {
                None => return true,
                Some(id) => id,
            },
            Self::Edit { id, .. }
            | Self::Reopen { id }
            | Self::Stop { id }
            | Self::Start { id, .. }
            | Self::Tell { id } => id,
        };
        !id.trim().is_empty() && id.len() <= ID_LIMIT && !id.chars().any(char::is_control)
    }

    /// Whether it changes nothing, so a lost answer is asked for again.
    pub fn reads(&self) -> bool {
        matches!(self, Self::List { .. })
    }
}

/// What the caller of a refused command does next.
pub fn next_action(code: &str) -> &'static str {
    match code {
        "todo_board_off" => {
            "The task board is off and nothing was changed: ask the operator to turn on Task board (태스크 보드) in Settings > Labs (실험실)"
        }
        "todo_none_yours" => {
            "No to-do was handed to this session; name one as hide todo list prints it"
        }
        "todo_unknown" => "Run hide todo list and name the to-do as it prints it",
        "todo_ambiguous" => {
            "More than one to-do has that number; name it as hide todo list prints it, such as shop:L-3"
        }
        "todo_project_unknown" => {
            "Name a folder of a project Hide lists with --repo, or --no-repo for none"
        }
        "todo_project_needed" => "Give it a project first: hide todo edit <id> --repo <path>",
        "todo_operators_words" => {
            "What the operator wrote in the to-do you work on is theirs to change; say in your answer what you would change"
        }
        "todo_criterion_written" => "Its criterion is written already; hide todo show prints it",
        "todo_criterion_needed" => {
            "Write when it is done first, in one line: hide todo criterion \"<one line>\""
        }
        "todo_because_needed" => "Say why it is done: --because \"<what you saw>\"",
        "todo_spec_changed" => {
            "The to-do changed since you read it: run hide todo show, go by it, then say done again"
        }
        "todo_waits_for_merge" => {
            "It ends by itself once its pull request merges; open the pull request and say so in your answer"
        }
        "todo_operators_to_end" => "Only the operator ends this one; tell them what to look at",
        "todo_ended" => "It ended already; hide todo reopen <id> brings it back",
        "todo_open" => {
            "It is open already; hide todo stop <id> takes it from the agent that works on it"
        }
        "todo_yours" => {
            "You were handed it, and only the operator takes it from you; say in your answer why you would leave it"
        }
        "todo_kind_needed" => "Name the agent with --kind, such as --kind claude",
        "todo_kind_unknown" => "hide agent catalog lists the kinds Hide starts",
        "todo_at_work" => {
            "An agent works on it already; hide todo show <id> names it, and hide todo stop <id> takes it back"
        }
        "todo_no_agent" => "No agent works on it now; hide todo start <id> hands it over",
        "todo_no_change" => "Its agent has read it as it is now",
        "todo_store_unreadable" => {
            "Hide could not read its to-do file; the reason is in Hide's diagnostic log"
        }
        "todo_title_empty" => "Give a title",
        "todo_title_multiline" | "todo_title_too_long" => {
            "Give a title of one line of at most 256 characters"
        }
        "todo_body_too_long" => "Keep each part under 64 KiB",
        "todo_criterion_invalid" => "Give the criterion as one line of at most 256 characters",
        "todo_words_too_long" => "Keep the words under 8 KiB",
        "todo_issues_full" => {
            "The project holds 2,000 to-dos; end is not enough, remove some in the Overview"
        }
        "todo_projects_full" => "Hide keeps to-dos for at most 500 projects",
        "todo_unavailable" => "Retry; the reason is in Hide's diagnostic log",
        "todo_line_full" => {
            "Too many starts wait already and nothing was made; run the same command again in a few seconds"
        }
        // A start's own refusal, which its code names.
        _ => {
            "The start was refused for the reason in the code, and nothing was made; hide agent catalog lists the kinds, profiles, models and efforts to start with"
        }
    }
}

/// The most of a spec the first words carry: past it the agent reads it with
/// the command, since a start carries one argument of at most 64 KiB.
const BRIEF_LIMIT: usize = 48 * 1024;

/// The spec as the first words of a run say it, the operator's words as they
/// wrote them, with the words for this time; how to end it is added where the
/// agent starts ([`with_end`]).
pub(crate) fn brief(todo: &LocalIssue, words: &str) -> String {
    let said = |parts: &[(&str, &str)]| {
        parts
            .iter()
            .filter(|(_, text)| !text.trim().is_empty())
            .fold(todo.title.clone(), |said, (name, text)| {
                format!("{said}\n\n{name}:\n{text}")
            })
    };
    let words = ("For this time only", words);
    let whole = said(&[("What to do", &todo.work), ("Notes", &todo.body), words]);
    if whole.len() <= BRIEF_LIMIT {
        return whole;
    }
    let rest = "its words are too long for a first message; read them with `hide todo show` before you start";
    said(&[("What to do", rest), words])
}

/// `prompt` with how the to-do ends, for the agent that starts on it.
pub(crate) fn with_end(prompt: &str, todo: &LocalIssue) -> String {
    let done = "`hide todo done --because \"<what you saw>\"`";
    let end = match &todo.criterion {
        None => format!(
            "The operator left open when it is done: before you start, write it in one line with `hide todo criterion \"<one line>\"`. Once you have seen it hold, run {done}."
        ),
        Some(Criterion::Said { text }) => format!(
            "It is done when: {text}\nOnce you have seen that hold, run {done}."
        ),
        Some(Criterion::Confirm) => format!(
            "It is done once the operator has looked at it, and only they end it. When it is ready for them, run {done} with what to look at."
        ),
        Some(Criterion::Merge) => "It is done when its pull request merges, and Hide ends it by itself then: open the pull request, and do not merge it unless asked.".to_owned(),
    };
    format!(
        "{prompt}\n\n---\nThe operator handed you this to-do in Hide. {end}\nWrite such a line in the to-do's own language. `hide todo show` prints the to-do as it is now."
    )
}

/// What `show` says to the agent when the to-do is not the one it read last.
pub(crate) const READ_AGAIN: &str = "The operator changed this to-do after you read it last, in the parts `changed` names. Go by all of it as it is now, above what you were given first; where its parts disagree, ask the operator before you end it.";

/// What `지금 알리기` tells the agent.
pub(crate) const CHANGED: &str = "The to-do you work on changed. Read it again now with `hide todo show`, and go on by what it says.";

#[cfg(test)]
mod tests {
    use super::*;

    fn todo(criterion: Option<Criterion>) -> LocalIssue {
        LocalIssue {
            number: 3,
            title: "첫 화면 사진 바꾸기".into(),
            work: "겨울 사진 세 장 고르기\n휴대폰에서 안 잘리는지 보기".into(),
            body: "너무 어두운 사진은 빼기.".into(),
            criterion,
            open: true,
            ..LocalIssue::default()
        }
    }

    /// R4: the first words hold every word the operator wrote, the words for
    /// this time, and how this one ends.
    #[test]
    fn the_first_words_hold_the_spec_the_words_for_this_time_and_how_it_ends() {
        let said = Criterion::Said {
            text: "세 장이 다 들어가면".into(),
        };
        let words = with_end(
            &brief(&todo(Some(said.clone())), "오늘은 한 장만"),
            &todo(Some(said)),
        );
        for text in [
            "첫 화면 사진 바꾸기",
            "겨울 사진 세 장 고르기\n휴대폰에서 안 잘리는지 보기",
            "너무 어두운 사진은 빼기.",
            "오늘은 한 장만",
            "It is done when: 세 장이 다 들어가면",
            "hide todo done --because",
        ] {
            assert!(words.contains(text), "{text}: {words}");
        }
        let ends = |criterion| with_end("", &todo(criterion));
        assert!(ends(None).contains("hide todo criterion"));
        assert!(ends(Some(Criterion::Confirm)).contains("only they end it"));
        let merge = ends(Some(Criterion::Merge));
        assert!(merge.contains("pull request merges") && !merge.contains("hide todo done"));
    }

    /// A spec too long for one start argument is read with the command.
    #[test]
    fn a_spec_too_long_for_a_first_message_is_left_to_the_command() {
        let long = LocalIssue {
            work: "가".repeat(20 * 1024),
            ..todo(None)
        };
        let words = with_end(&brief(&long, ""), &long);
        assert!(words.len() < 2 * 1024, "{}", words.len());
        assert!(words.contains("첫 화면 사진 바꾸기") && words.contains("hide todo show"));
        assert!(crate::start_prompt::prompt_argument(&words).is_ok());
    }
}
