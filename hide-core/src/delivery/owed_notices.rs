//! What Hide still owes agents and judges from no other fact, kept in the
//! ledger until it is given (`Ledger::owed_notices`, with-hide/hide#4380): the
//! news cells posted and not seen yet (`runtime::status_cells`), and what a
//! heal owes, a line to go on and a parent's count of its children
//! (`runtime::heal_letters`). The core holds them in memory; without this a
//! second restart before the agent's next turn left it at its prompt with its
//! work cut off, and its parent waiting.
//!
//! A standing cell is not here, since its cause is judged again after a
//! restart, and neither is a cell for a pane with no registration, since
//! nobody can say after a restart that the pane holds the same agent.
//!
//! - Given once: the write that records what an agent saw takes the news it
//!   was given away (`Effect::StatusSeen`). A core that dies between handing
//!   the news over and that write gives it once more, never loses it.
//! - Cap: the memory's own, since this is its copy. At most
//!   `runtime::status_cells`' 1,024 posted cells of 700 bytes each, where a
//!   cell whose receiver ended goes first and a full set refuses a new one,
//!   whose producer keeps the fact; and one line and one count for each live
//!   registration, a line naming 32 children. The ledger's size counts it
//!   (`Ledger::size`), and a ledger at its limit makes room from its finished
//!   records (`coordination::room::for_size`), never from what is owed.
//! - An entry goes with its receiver: at every save, and when a core reads
//!   the file back, only what a live registration is owed stays, a count
//!   whose children's machine never connects again too.
//! - Saved when it moved (`Runtime::save_owed_notices`): a write the store
//!   could not make is asked for again when it next publishes a ledger. A build
//!   before this one keeps the entry unread until it next writes the ledger's
//!   row, so what is read back can be older than the last run.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwedNotices {
    /// The news not seen yet, by registration and subject.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub news: BTreeMap<String, BTreeMap<String, News>>,
    /// The lines a heal owes, one of each kind per live registration: the
    /// line to go on (`go-on:<id>`), and for a parent what became of its
    /// children (`children:<id>`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lines: BTreeMap<String, Owed>,
    /// The children each parent's count waits on, by the parent's
    /// registration id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counts: BTreeMap<String, Resumed>,
}

impl OwedNotices {
    pub fn is_empty(&self) -> bool {
        self.news.is_empty() && self.lines.is_empty() && self.counts.is_empty()
    }
}

/// A news cell's text and place (`runtime::status_cells::Cell`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct News {
    pub line: String,
    pub revision: u64,
    pub episode: u64,
}

/// A line a heal owes a registration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owed {
    /// The letter's key, the intent after `heal:`: the entry's key and,
    /// for a heal's own lines, the moment it was owed, so a second heal is
    /// a new letter and a retry is the same.
    pub letter: String,
    /// The registration the line goes to.
    pub to: String,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// Go on with the work that was cut. Its parent is told when the
    /// registration ends before the line goes.
    GoOn {
        parent: Option<String>,
        name: String,
    },
    /// What became of these children in the heal, oldest first; the ones past
    /// `heal_letters::CHILDREN_SAID` only counted. `batch` names this entry's
    /// letters apart from every earlier entry's to the same parent; `told` is
    /// how many of its children were said before.
    Children {
        batch: u64,
        told: usize,
        lost: Vec<(Lost, String)>,
        more: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lost {
    /// The child came back.
    Back,
    /// The child could not be brought back.
    NotWoken,
    /// The child came back but ended before it could be told to go on.
    NotTold,
}

/// A parent's count: its children the heal is bringing back, by id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resumed {
    pub children: BTreeMap<String, Child>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Child {
    pub name: String,
    pub machine: String,
    /// The pane by its machine's own id.
    pub pane: String,
    pub outcome: Outcome,
}

/// What is known of a child in its parent's count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Its resume is said; its engine has not named its pane healing yet.
    Said,
    /// A core before this one counted it, and this core has not read its
    /// engine yet: nothing is known of it until then.
    Carried,
    /// Its engine named its pane healing: once it names it no more (or the
    /// core gives the pane up), the engine is done with it.
    Named,
    /// It reported after its resume: it came back.
    Back,
    /// Its engine could not resume it.
    NotWoken,
    /// A mission's worker its engine could not resume: its Conductor hears
    /// it as `worker_ended`, so the count does not say it.
    Raised,
}
