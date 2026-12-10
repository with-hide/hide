//! The model and the effort a session runs with, as its records name them
//! and its replies prove them (docs/adr/0026-session-threads.md, What a
//! reply ran with).
//!
//! An agent's converter says only what one record names
//! ([`super::build::Thread::named_model`], `named_effort`), or that a record
//! that should name it names none (`model_unnamed`, `effort_unnamed`), and
//! the builder says where the agent replied (its words, a thought, a call, a
//! plan); the rule that makes a name evidence is this module's, the same for
//! every agent: a name is proven by a reply that follows it, the name of
//! another model after it is not proven until a reply follows that one too,
//! the same name again keeps its proof unless another name or none came
//! between, and a record that names none leaves the field unknown. A page
//! says what its own records showed ([`ThreadPage::choice`] and
//! [`ThreadPage::replied`]); a reader that follows a session forward keeps
//! one [`SessionChoice`] and takes each page into it, so a reply read on a
//! later page than its name still proves it, and a page boundary never
//! changes what the same records prove.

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

/// The page's count of records that should name a field and name none.
const MISSING: [(Field, &str); 2] = [
    (Field::Model, "model_missing"),
    (Field::Effort, "effort_missing"),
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
    /// A reply came before any record on the page named the field or said
    /// it names none, so it ran with what an earlier page named.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before: bool,
    /// Another name, or a record that names none, came on the page before
    /// its last name: an earlier page's proof of that name does not carry
    /// past them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved: bool,
    /// The page's last word on the field is a record that should name it
    /// and names none, or a name that is no name: the field is unknown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
}

impl Replied {
    fn is_none(&self) -> bool {
        !self.after && !self.before && !self.moved && !self.lost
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
    /// for a name that is no name, which leaves the field unknown.
    pub fn name(&mut self, field: Field, name: &str) -> bool {
        let Some(name) = value(name) else {
            self.lose(field);
            return false;
        };
        let slot = field.of_mut(&mut self.choice);
        let replied = self.replies.of_mut(field);
        if slot.as_deref() != Some(name.as_str()) {
            if slot.is_some() || replied.lost {
                replied.moved = true;
            }
            *slot = Some(name);
            replied.after = false;
        }
        replied.lost = false;
        true
    }

    /// The record read now should name `field` and names none: what the
    /// session runs it as is unknown until a record names it again.
    pub fn lose(&mut self, field: Field) {
        *field.of_mut(&mut self.choice) = None;
        let replied = self.replies.of_mut(field);
        replied.after = false;
        replied.lost = true;
    }

    /// The agent replied here: with each field as last named on the page, or
    /// as an earlier page named it where this one has said nothing of it; a
    /// reply after a record that named none proves no name.
    pub fn replied(&mut self) {
        for field in Field::ALL {
            let named = field.of(&self.choice).is_some();
            let replied = self.replies.of_mut(field);
            if named {
                replied.after = true;
            } else if !replied.lost {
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
        *page
            .skipped
            .entry(reason(&INVALID, field).to_owned())
            .or_default() += 1;
    }
    page.choice = naming.choice;
    page.replied = naming.replies;
}

/// The page's count for a name of `field` that is no name.
pub(super) fn invalid_reason(field: Field) -> &'static str {
    reason(&INVALID, field)
}

/// The page's count for a record that should name `field` and names none.
pub(super) fn missing_reason(field: Field) -> &'static str {
    reason(&MISSING, field)
}

fn reason(reasons: &[(Field, &'static str); 2], field: Field) -> &'static str {
    reasons
        .iter()
        .find(|(of, _)| *of == field)
        .map_or("choice_unread", |(_, reason)| reason)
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
    /// A record that should name the field named none.
    NameMissing,
    /// A record named the field with a value that is no name.
    NameInvalid,
    /// The file the agent keeps it in beside its records could not be read.
    BesideUnreadable,
}

impl Unread {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReplyWithoutName => "reply_without_name",
            Self::NameMissing => "name_missing",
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
    /// Each field the page left unread, with why, from its counts.
    unread: Vec<(Field, Unread)>,
    beside_unreadable: bool,
}

impl PageChoice {
    /// What a newest or forward page says; an older page says nothing of
    /// now (its `choice` and `replied` are empty).
    pub fn of(page: &ThreadPage) -> Self {
        let counted = |reason: &str| page.skipped.get(reason).is_some_and(|count| *count > 0);
        let unread = |reasons: &[(Field, &str); 2], why: Unread| {
            reasons
                .iter()
                .filter(|(_, reason)| counted(reason))
                .map(move |(field, _)| (*field, why))
                .collect::<Vec<_>>()
        };
        Self {
            choice: page.choice.clone(),
            replies: page.replied,
            starts: page.start.at_start(),
            unread: [
                unread(&MISSING, Unread::NameMissing),
                unread(&INVALID, Unread::NameInvalid),
            ]
            .concat(),
            beside_unreadable: counted(BESIDE_UNREADABLE),
        }
    }
}

/// What a session runs with as its records said it, kept across the pages a
/// reader reads forward from the newest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionChoice {
    model: Slot,
    effort: Slot,
    /// The pages taken run from the session's first record, so a reply with
    /// no name before it is the records' fault, not the page's start.
    from_start: bool,
}

/// One field of a [`SessionChoice`] as the pages taken left it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Slot {
    /// No record has said anything of it yet.
    #[default]
    Unseen,
    /// A record said it is unknown: the agent's own, which it does not name,
    /// or a record that should have named it and did not (logged once).
    Unknown,
    Ran(Ran),
}

impl Slot {
    fn ran(&self) -> Option<&Ran> {
        match self {
            Self::Ran(ran) => Some(ran),
            Self::Unseen | Self::Unknown => None,
        }
    }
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
            Field::Model => self.model.ran(),
            Field::Effort => self.effort.ran(),
        }
    }

    fn slot(&mut self, field: Field) -> &mut Slot {
        match field {
            Field::Model => &mut self.model,
            Field::Effort => &mut self.effort,
        }
    }

    /// The names alone, proven or not: what a switch line that names the
    /// session's model is made from.
    pub fn names(&self) -> LaunchChoice {
        LaunchChoice {
            model: self.model.ran().map(|ran| ran.name.clone()),
            effort: self.effort.ran().map(|ran| ran.name.clone()),
        }
    }

    /// Takes what `agent`'s next page says, read forward from the last.
    pub fn take(&mut self, agent: Agent, page: &PageChoice) -> Taken {
        let before = (self.model.clone(), self.effort.clone());
        self.from_start |= page.starts;
        let from_start = self.from_start;
        let mut unread = Vec::new();
        for field in Field::ALL {
            let replied = page.replies.of(field);
            let slot = self.slot(field);
            // A reply before anything on the page said a word of the field
            // ran with what the pages before said; where none ever did, the
            // records outgrew the reader, if they were read from the start.
            let nameless = from_start && replied.before && *slot == Slot::Unseen;
            if replied.before
                && let Slot::Ran(ran) = slot
            {
                ran.replied = true;
            }
            match field.of(&page.choice) {
                Some(name) => match slot {
                    Slot::Ran(ran) if ran.name == *name && !replied.moved => {
                        ran.replied |= replied.after
                    }
                    _ => {
                        *slot = Slot::Ran(Ran {
                            name: name.clone(),
                            replied: replied.after,
                        })
                    }
                },
                None if replied.lost => *slot = Slot::Unknown,
                None => {}
            }
            if !field.named_by(agent) {
                continue;
            }
            unread.extend(page.unread.iter().filter(|(of, _)| *of == field));
            if page.beside_unreadable {
                unread.push((field, Unread::BesideUnreadable));
            }
            if nameless {
                unread.push((field, Unread::ReplyWithoutName));
            }
        }
        Taken {
            moved: (self.model.ran(), self.effort.ran()) != (before.0.ran(), before.1.ran()),
            unread,
        }
    }

    /// The session's choice once a switch line typed: a field the line moved
    /// is the line's, unproven until the agent replies with it; a field it
    /// left keeps its proof, and one it put back to the agent's own is
    /// unknown.
    pub fn switched(&mut self, runs: &LaunchChoice) {
        for field in Field::ALL {
            let slot = self.slot(field);
            match field.of(runs) {
                None => *slot = Slot::Unknown,
                Some(name) if slot.ran().is_some_and(|ran| ran.name == *name) => {}
                Some(name) => {
                    *slot = Slot::Ran(Ran {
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

    const NONE: Replied = Replied {
        after: false,
        before: false,
        moved: false,
        lost: false,
    };
    const AFTER: Replied = Replied {
        after: true,
        ..NONE
    };
    const BEFORE: Replied = Replied {
        before: true,
        ..NONE
    };

    /// The page a run of records makes, as the builder names and replies.
    fn read(records: &[Option<Option<&str>>]) -> PageChoice {
        let mut naming = Naming::default();
        for record in records {
            match record {
                // A record naming the model, or one that should and names none.
                Some(Some(name)) => {
                    naming.name(Field::Model, name);
                }
                Some(None) => naming.lose(Field::Model),
                // A reply.
                None => naming.replied(),
            }
        }
        PageChoice {
            choice: naming.choice,
            replies: naming.replies,
            ..PageChoice::default()
        }
    }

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
    fn a_page_boundary_never_changes_what_the_same_records_prove() {
        // A proven, then B named and A named again with no reply after it.
        let records = [Some(Some("a")), None, Some(Some("b")), Some(Some("a"))];
        let mut whole = SessionChoice::default();
        whole.take(Agent::Codex, &read(&records));
        let mut split = SessionChoice::default();
        split.take(Agent::Codex, &read(&records[..2]));
        split.take(Agent::Codex, &read(&records[2..]));
        assert_eq!(model(&whole), Some(("a", false)));
        assert_eq!(model(&split), model(&whole));
    }

    #[test]
    fn an_effort_the_agent_leaves_to_its_model_raises_nothing_however_the_pages_fall() {
        // A Codex turn context naming its model and no effort, then the reply.
        let turn = |naming: &mut Naming| {
            naming.name(Field::Model, "gpt-6.2-sol");
            naming.lose(Field::Effort);
        };
        let page = |naming: Naming, starts: bool| PageChoice {
            choice: naming.choice,
            replies: naming.replies,
            starts,
            ..PageChoice::default()
        };
        let mut whole = Naming::default();
        turn(&mut whole);
        whole.replied();
        let mut one = SessionChoice::default();
        let taken = one.take(Agent::Codex, &page(whole, true));
        assert_eq!(taken.unread, []);
        let (mut first, mut second) = (Naming::default(), Naming::default());
        turn(&mut first);
        second.replied();
        let mut split = SessionChoice::default();
        let first = split.take(Agent::Codex, &page(first, true));
        let second = split.take(Agent::Codex, &page(second, false));
        assert_eq!((first.unread, second.unread), (vec![], vec![]));
        assert_eq!(split, one);
        assert_eq!(model(&split), Some(("gpt-6.2-sol", true)));
        assert!(split.get(Field::Effort).is_none());
    }

    #[test]
    fn a_record_that_should_name_the_model_and_names_none_leaves_it_unknown() {
        let mut choice = SessionChoice::default();
        choice.take(Agent::Claude, &read(&[Some(Some("a")), None]));
        assert_eq!(model(&choice), Some(("a", true)));
        // A later reply's record lost its model: the reply proves nothing,
        // and the bar falls back to the default rather than keep `a`.
        let mut lost = read(&[Some(None), None]);
        lost.unread = vec![(Field::Model, Unread::NameMissing)];
        let taken = choice.take(Agent::Claude, &lost);
        assert_eq!(model(&choice), None);
        assert_eq!(taken.unread, [(Field::Model, Unread::NameMissing)]);
        // Named again and replied, it is proven again.
        choice.take(Agent::Claude, &read(&[Some(Some("a")), None]));
        assert_eq!(model(&choice), Some(("a", true)));
    }

    #[test]
    fn a_first_reply_no_record_named_is_reported_though_a_name_follows_it() {
        let mut choice = SessionChoice::default();
        let mut said = read(&[None, Some(Some("a"))]);
        said.starts = true;
        let taken = choice.take(Agent::Codex, &said);
        // Nothing named the effort either, which Codex's records name too.
        assert_eq!(
            taken.unread,
            [
                (Field::Model, Unread::ReplyWithoutName),
                (Field::Effort, Unread::ReplyWithoutName)
            ]
        );
        assert_eq!(model(&choice), Some(("a", false)));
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
        assert!(
            naming.replies.model.lost,
            "a name that is no name leaves the model unknown"
        );
        assert!(naming.name(Field::Model, " claude-opus-5-5 "));
        assert_eq!(naming.choice.model.as_deref(), Some("claude-opus-5-5"));
        assert!(!naming.replies.model.lost);
    }
}
