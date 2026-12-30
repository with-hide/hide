//! The authority for agent state on every surface.
//! Axes and facts enter here; shells draw the resulting values.

pub(crate) mod agent_turn;
pub(crate) mod axes;
pub mod escalation;
pub mod header;
pub mod sessions;
pub(crate) mod tally;
pub(crate) mod to_read;
pub(crate) mod turn;
pub mod work;

pub(crate) use axes::*;
pub(crate) use tally::*;
pub(crate) use to_read::{StopVerdict, StoppedTurn};
pub(crate) use turn::*;

pub use tally::RowMark;
pub use tally::phone;
pub mod notice_table;
pub mod notices;
pub use notices::Notices;
pub mod push;
pub use turn::{AgentGroup, RowState, TabState, Tone};

pub(crate) use tally::scope::Cache as ScopeCache;
pub use tally::scope::Scope;
