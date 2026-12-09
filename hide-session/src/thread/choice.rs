//! The model and the effort a session runs with, as its records name them
//! and its replies prove them (docs/adr/0026-session-threads.md, What a
//! reply ran with).
//!
//! An agent's converter says only what one record names
//! ([`super::build::Thread::named_model`], `named_effort`), and the builder
//! says where the agent replied (its words, a thought or a call); the rule
//! that makes a name evidence is this module's, the same for every agent: a
//! name is proven by a reply that follows it, the name of another model
//! after it is not proven until a reply follows that one too, and the same
//! name again keeps its proof. A page says what its own records showed
//! ([`ThreadPage::choice`] and [`ThreadPage::replied`]); a reader that
//! follows a session forward keeps one [`SessionChoice`] and takes each page
//! into it, so a reply read on a later page than its name still proves it.

use hide_agent_adapter::usage::Support;
use hide_agent_adapter::{LaunchChoice, ThreadPart};
use serde::{Deserialize, Serialize};

use super::ThreadPage;
use crate::Agent;

/// The longest model or effort name kept; a longer one is no name.
const LIMIT_CHARS: usize = 128;

/// The page's count of names a record wrote that are no name, by field.
const INVALID: [(Field, &str); 2] = [
    (Field::Model, "model_invalid"),
    (Field::Effort, "effort_invalid"),
];

/// The page's count of a file kept beside the records (Grok's session
/// summary) that could not be read.
pub(super) const BESIDE_UNREADABLE: &str = "choice_unreadable";

/// A model or effort name as an agent wrote it, kept only when it is one: a
/// non-empty word of at most [`LIMIT_CHARS`] with no line break.
fn value(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty() && value.chars().count() <= LIMIT_CHARS && !value.contains(['\n', '\r']))
        .then(|| value.to_owned())
}

/// One of the two things a session runs with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Model,
    Effort,
}

impl Field {
    pub const ALL: [Self; 2] = [Self::Model, Self::Effort];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Effort => "effort",
        }
    }

    /// The thread part an agent's declaration says its records show or not.
    const fn part(self) -> ThreadPart {
        match self {
            Self::Model => ThreadPart::Model,
            Self::Effort => ThreadPart::Effort,
        }
    }

    pub fn of(self, choice: &LaunchChoice) -> Option<&String> {
        match self {
            Self::Model => choice.model.as_ref(),
            Self::Effort => choice.effort.as_ref(),
        }
    }

    fn of_mut(self, choice: &mut LaunchChoice) -> &mut Option<String> {
        match self {
            Self::Model => &mut choice.model,
            Self::Effort => &mut choice.effort,
        }
    }

    /// Whether `agent`'s records name this field, as its adapter declares:
    /// a field it declares absent is never looked for.
    pub fn named_by(self, agent: Agent) -> bool {
        match agent.format().adapter().thread {
            Support::Supported(reading) => reading.shows(self.part()),
            Support::Unsupported(_) => false,
        }
    }
}

/// Where a page's replies stand to one field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replied {
    /// A reply followed the record on the page that last named the field,
    /// so it ran with that name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub after: bool,
    /// A reply came before any record on the page named the field, so it ran
    /// with what an earlier page named.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before: bool,
}

impl Replied {
    fn is_none(&self) -> bool {
        !self.after && !self.before
    }
}

/// Where a page's replies stand to its model and its effort.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replies {
    #[serde(default, skip_serializing_if = "Replied::is_none")]
    pub model: Replied,
    #[serde(default, skip_serializing_if = "Replied::is_none")]
    pub effort: Replied,
}

impl Replies {
    pub fn is_none(&self) -> bool {
        self.model.is_none() && self.effort.is_none()
    }

    pub fn of(&self, field: Field) -> Replied {
        match field {
            Field::Model => self.model,
            Field::Effort => self.effort,
        }
    }

    fn of_mut(&mut self, field: Field) -> &mut Replied {
        match field {
            Field::Model => &mut self.model,
            Field::Effort => &mut self.effort,
        }
    }
}

/// What the records read so far on one page named and where its replies
/// fell, kept by the builder as it reads them.
#[derive(Clone, Debug, Default)]
pub(super) struct Naming {
    pub choice: LaunchChoice,
    pub replies: Replies,
}

impl Naming {
    /// The record read now says the session runs `field` as `name`; false
    /// for a name that is no name, which names nothing.
    pub fn name(&mut self, field: Field, name: &str) -> bool {
        let Some(name) = value(name) else {
            return false;
        };
        let slot = field.of_mut(&mut self.choice);
        if slot.as_deref() != Some(name.as_str()) {
            *slot = Some(name);
            self.replies.of_mut(field).after = false;
        }
        true
    }

    /// The agent replied here: with each field as last named on the page, or
    /// as an earlier page named it where this one has not yet.
    pub fn replied(&mut self) {
        for field in Field::ALL {
            let named = field.of(&self.choice).is_some();
            let replied = self.replies.of_mut(field);
            if named {
                replied.after = true;
            } else {
                replied.before = true;
            }
        }
    }
}

/// Names `field` as `name` on a page already read, as a record after its
/// last one would: the file an agent keeps beside its records (Grok's
/// session summary) says what the session runs with now.
pub(super) fn name_after(page: &mut ThreadPage, field: Field, name: &str) {
    let mut naming = Naming {
        choice: std::mem::take(&mut page.choice),
        replies: page.replied,
    };
    if !naming.name(field, name) {
        *page.skipped.entry(invalid_reason(field).to_owned()).or_default() += 1;
    }
    page.choice = naming.choice;
    page.replied = naming.replies;
}

/// The page's count for a name of `field` that is no name.
pub(super) fn invalid_reason(field: Field) -> &'static str {
    INVALID
        .iter()
        .find(|(of, _)| *of == field)
        .map_or("choice_invalid", |(_, reason)| reason)
}

/// One field of what a session runs with: the name its records gave last,
/// and whether a reply the agent wrote ran with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub name: String,
    pub replied: bool,
}

/// Why a field the agent's records should name is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unread {
    /// The agent replied in a session read from its first record, and no
    /// record before the reply named the field: the records no longer name
    /// it where the reader looks.
    ReplyWithoutName,
    /// A record named the field with a value that is no name.
    NameInvalid,
    /// The file the agent keeps it in beside its records could not be read.
    BesideUnreadable,
}

impl Unread {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReplyWithoutName => "reply_without_name",
            Self::NameInvalid => "name_invalid",
            Self::BesideUnreadable => "beside_unreadable",
        }
    }
}

/// What a page says of the session's model and effort: the part of a
/// [`ThreadPage`] a [`SessionChoice`] takes, small enough to keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageChoice {
    choice: LaunchChoice,
    replies: Replies,
    /// The page begins at the session's first record.
    starts: bool,
    invalid: Vec<Field>,
    beside_unreadable: bool,
}

impl PageChoice {
    /// What a newest or forward page says; an older page says nothing of
    /// now (its `choice` and `replied` are empty).
    pub fn of(page: &ThreadPage) -> Self {
        let counted = |reason: &str| page.skipped.get(reason).is_some_and(|count| *count > 0);
        Self {
            choice: page.choice.clone(),
            replies: page.replied,
            starts: page.start.at_start(),
            invalid: INVALID
                .iter()
                .filter(|(_, reason)| counted(reason))
                .map(|(field, _)| *field)
                .collect(),
            beside_unreadable: counted(BESIDE_UNREADABLE),
        }
    }
}

/// What a session runs with as its records said it, kept across the pages a
/// reader reads forward from the newest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionChoice {
    model: Option<Ran>,
    effort: Option<Ran>,
    /// The pages taken run from the session's first record, so a reply with
    /// no name before it is the records' fault, not the page's start.
    from_start: bool,
}

/// What taking a page did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// The model or the effort, or whether a reply proved one, changed.
    pub moved: bool,
    /// Each field the agent's records should name that this page left
    /// unread, with why.
    pub unread: Vec<(Field, Unread)>,
}

impl SessionChoice {
    pub fn get(&self, field: Field) -> Option<&Ran> {
        match field {
            Field::Model => self.model.as_ref(),
            Field::Effort => self.effort.as_ref(),
        }
    }

    fn get_mut(&mut self, field: Field) -> &mut Option<Ran> {
        match field {
            Field::Model => &mut self.model,
            Field::Effort => &mut self.effort,
        }
    }

    /// The names alone, proven or not: what a switch line that names the
    /// session's model is made from.
    pub fn names(&self) -> LaunchChoice {
        LaunchChoice {
            model: self.model.as_ref().map(|ran| ran.name.clone()),
            effort: self.effort.as_ref().map(|ran| ran.name.clone()),
        }
    }

    /// Takes what `agent`'s next page says, read forward from the last.
    pub fn take(&mut self, agent: Agent, page: &PageChoice) -> Taken {
        let before = (self.model.clone(), self.effort.clone());
        self.from_start |= page.starts;
        let mut unread = Vec::new();
        for field in Field::ALL {
            let replied = page.replies.of(field);
            let slot = self.get_mut(field);
            if replied.before
                && let Some(ran) = slot.as_mut()
            {
                ran.replied = true;
            }
            if let Some(name) = field.of(&page.choice) {
                match slot {
                    Some(ran) if ran.name == *name => ran.replied |= replied.after,
                    _ => {
                        *slot = Some(Ran {
                            name: name.clone(),
                            replied: replied.after,
                        })
                    }
                }
            }
            if !field.named_by(agent) {
                continue;
            }
            if page.invalid.contains(&field) {
                unread.push((field, Unread::NameInvalid));
            }
            if page.beside_unreadable {
                unread.push((field, Unread::BesideUnreadable));
            }
            if self.from_start && replied.before && self.get(field).is_none() {
                unread.push((field, Unread::ReplyWithoutName));
            }
        }
        Taken {
            moved: (self.model.clone(), self.effort.clone()) != before,
            unread,
        }
    }

    /// The session's choice once a switch line typed: a field the line moved
    /// is the line's, unproven until the agent replies with it; a field it
    /// left keeps its proof.
    pub fn switched(&mut self, runs: &LaunchChoice) {
        for field in Field::ALL {
            let slot = self.get_mut(field);
            match field.of(runs) {
                None => *slot = None,
                Some(name) if slot.as_ref().is_some_and(|ran| ran.name == *name) => {}
                Some(name) => {
                    *slot = Some(Ran {
                        name: name.clone(),
                        replied: false,
                    })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(model: &str) -> LaunchChoice {
        LaunchChoice {
            model: Some(model.to_owned()),
            effort: None,
        }
    }

    fn page(choice: LaunchChoice, model: Replied, starts: bool) -> PageChoice {
        PageChoice {
            choice,
            replies: Replies {
                model,
                effort: Replied::default(),
            },
            starts,
            ..PageChoice::default()
        }
    }

    const AFTER: Replied = Replied {
        after: true,
        before: false,
    };
    const BEFORE: Replied = Replied {
        after: false,
        before: true,
    };
    const NONE: Replied = Replied {
        after: false,
        before: false,
    };

    fn model(choice: &SessionChoice) -> Option<(&str, bool)> {
        choice
            .get(Field::Model)
            .map(|ran| (ran.name.as_str(), ran.replied))
    }

    #[test]
    fn a_reply_on_a_later_page_proves_the_name_an_earlier_page_gave() {
        let mut choice = SessionChoice::default();
        choice.take(Agent::Codex, &page(named("gpt-6.1-sol"), NONE, true));
        assert_eq!(model(&choice), Some(("gpt-6.1-sol", false)));
        let taken = choice.take(Agent::Codex, &page(LaunchChoice::default(), BEFORE, false));
        assert!(taken.moved);
        assert_eq!(model(&choice), Some(("gpt-6.1-sol", true)));
    }

    #[test]
    fn another_model_named_after_a_proven_one_waits_for_its_own_reply() {
        let mut choice = SessionChoice::default();
        choice.take(Agent::Codex, &page(named("gpt-6.1-sol"), AFTER, true));
        choice.take(Agent::Codex, &page(named("gpt-6.2-sol"), NONE, false));
        assert_eq!(model(&choice), Some(("gpt-6.2-sol", false)));
        // The same model named again keeps the proof its first reply gave.
        choice.take(Agent::Codex, &page(named("gpt-6.2-sol"), AFTER, false));
        choice.take(Agent::Codex, &page(named("gpt-6.2-sol"), NONE, false));
        assert_eq!(model(&choice), Some(("gpt-6.2-sol", true)));
    }

    #[test]
    fn a_reply_with_no_name_before_it_is_unread_only_when_read_from_the_start() {
        let mut midway = SessionChoice::default();
        let taken = midway.take(Agent::Codex, &page(LaunchChoice::default(), BEFORE, false));
        assert_eq!(taken.unread, []);
        let mut whole = SessionChoice::default();
        let taken = whole.take(Agent::Codex, &page(LaunchChoice::default(), BEFORE, true));
        assert_eq!(taken.unread, [(Field::Model, Unread::ReplyWithoutName)]);
        assert_eq!(model(&whole), None);
    }

    #[test]
    fn a_field_the_agent_declares_absent_is_never_reported_unread() {
        // agy's records name no effort apart from its model.
        let mut choice = SessionChoice::default();
        let mut said = page(named("gemini-4-neon-medium"), AFTER, true);
        said.replies.effort = BEFORE;
        let taken = choice.take(Agent::Antigravity, &said);
        assert_eq!(taken.unread, []);
    }

    #[test]
    fn a_summary_beside_the_records_that_cannot_be_read_is_reported_for_what_it_holds() {
        // Grok's summary holds both, and its records name only the model.
        let mut choice = SessionChoice::default();
        let said = PageChoice {
            beside_unreadable: true,
            ..PageChoice::default()
        };
        let taken = choice.take(Agent::Grok, &said);
        assert_eq!(taken.unread, [(Field::Model, Unread::BesideUnreadable)]);
        assert!(!taken.moved);
    }

    #[test]
    fn a_switch_moves_only_the_fields_its_line_changed() {
        let mut choice = SessionChoice::default();
        let mut said = page(
            LaunchChoice {
                model: Some("opus".into()),
                effort: Some("high".into()),
            },
            AFTER,
            true,
        );
        said.replies.effort = AFTER;
        choice.take(Agent::Claude, &said);
        choice.switched(&LaunchChoice {
            model: Some("sonnet".into()),
            effort: Some("high".into()),
        });
        assert_eq!(model(&choice), Some(("sonnet", false)));
        assert!(choice.get(Field::Effort).is_some_and(|ran| ran.replied));
    }

    #[test]
    fn a_name_is_one_word_of_at_most_its_limit() {
        let mut naming = Naming::default();
        assert!(!naming.name(Field::Model, "  "));
        assert!(!naming.name(Field::Model, "a\nb"));
        assert!(!naming.name(Field::Model, &"m".repeat(LIMIT_CHARS + 1)));
        assert!(naming.name(Field::Model, " claude-opus-5-5 "));
        assert_eq!(naming.choice.model.as_deref(), Some("claude-opus-5-5"));
    }
}
