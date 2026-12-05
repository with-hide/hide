//! The operator's copies of built-in agents (`based_on`) as this process
//! knows them: the one place that answers which runtime a kind speaks. A kind
//! string stays the copy's own id everywhere; [`runtime_kind`] is what
//! [`crate::adapter`], and through it every session reader, resolves it by.
//!
//! The table is the catalog of the machine this process is on: the core
//! replaces it whole each time it has read the definition folder, so an edited
//! or removed copy takes effect and nothing of an earlier read stays. A
//! process that reads no definitions has an empty table.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use crate::definition::Definition;

#[derive(Clone, Debug)]
struct Copied {
    runtime: String,
    name: String,
}

/// The copies one read of the definitions holds, by every spelling of each
/// (its id and aliases, lowercased).
#[derive(Debug, Default)]
pub struct Copies(BTreeMap<String, Copied>);

impl Copies {
    pub fn of(definitions: &[Definition]) -> Self {
        Self(
            definitions
                .iter()
                .filter(|definition| definition.based_on.is_some())
                .flat_map(|definition| {
                    let copied = Copied {
                        runtime: definition.runtime_id().to_owned(),
                        name: definition.name.clone(),
                    };
                    std::iter::once(&definition.id)
                        .chain(&definition.aliases)
                        .map(move |spelling| (spelling.to_ascii_lowercase(), copied.clone()))
                })
                .collect(),
        )
    }

    fn get(&self, kind: &str) -> Option<&Copied> {
        // Built-in kinds are the common ask: no copy, no allocation.
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&kind.trim().to_ascii_lowercase())
    }

    /// The runtime `kind` speaks: a copy's base id, any other kind itself.
    pub fn runtime<'a>(&self, kind: &'a str) -> Cow<'a, str> {
        self.get(kind)
            .map_or(Cow::Borrowed(kind), |copied| copied.runtime.clone().into())
    }

    /// The name a copy's definition gives it; none for any other kind.
    pub fn name(&self, kind: &str) -> Option<&str> {
        self.get(kind).map(|copied| copied.name.as_str())
    }
}

static COPIES: LazyLock<RwLock<Arc<Copies>>> = LazyLock::new(RwLock::default);

fn held() -> Arc<Copies> {
    Arc::clone(&COPIES.read().unwrap_or_else(PoisonError::into_inner))
}

/// Replaces this process's copies with the ones `definitions` holds.
pub fn replace_copies(definitions: &[Definition]) {
    let copies = Arc::new(Copies::of(definitions));
    *COPIES.write().unwrap_or_else(PoisonError::into_inner) = copies;
}

/// [`Copies::runtime`] of this process's copies.
pub fn runtime_kind(kind: &str) -> Cow<'_, str> {
    held().runtime(kind)
}

/// [`Copies::name`] of this process's copies.
pub fn copy_name(kind: &str) -> Option<String> {
    held().name(kind).map(str::to_owned)
}
