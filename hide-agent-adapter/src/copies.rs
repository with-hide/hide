//! The operator's copies of built-in agents (`based_on`) as this process
//! knows them: the one place that answers which runtime a kind speaks. A kind
//! string stays the copy's own id everywhere; [`runtime_kind`] is what
//! [`crate::adapter`], and through it every session reader, resolves it by.
//!
//! The table is the catalog of the machine this process is on: the core
//! replaces it whole each time it has read the definition folder, so an edited
//! or removed copy takes effect and nothing of an earlier read stays. A
//! process that reads no definitions has an empty table.

use std::sync::{Arc, PoisonError, RwLock};

use crate::definition::{Definition, builtin};

#[derive(Debug)]
struct Copied {
    /// The id or an alias of the copy.
    spelling: String,
    /// The copied built-in agent's id.
    runtime: &'static str,
    name: String,
}

/// The copies one read of the definitions holds, each under every spelling
/// of it (its id and aliases). A lookup allocates nothing, as every adapter
/// lookup goes through one.
#[derive(Debug, Default)]
pub struct Copies(Vec<Copied>);

impl Copies {
    pub fn of(definitions: &[Definition]) -> Self {
        Self(
            definitions
                .iter()
                // A `based_on` the loader let through names a built-in agent.
                .filter_map(|definition| {
                    Some((definition, builtin(definition.based_on.as_deref()?)?))
                })
                .flat_map(|(definition, base)| {
                    std::iter::once(&definition.id)
                        .chain(&definition.aliases)
                        .map(|spelling| Copied {
                            spelling: spelling.clone(),
                            runtime: &base.id,
                            name: definition.name.clone(),
                        })
                })
                .collect(),
        )
    }

    fn get(&self, kind: &str) -> Option<&Copied> {
        let kind = kind.trim();
        self.0
            .iter()
            .find(|copied| copied.spelling.eq_ignore_ascii_case(kind))
    }

    /// The runtime `kind` speaks: a copy's base id, any other kind itself.
    pub fn runtime<'a>(&self, kind: &'a str) -> &'a str {
        self.get(kind).map_or(kind, |copied| copied.runtime)
    }

    /// The name a copy's definition gives it; none for any other kind.
    pub fn name(&self, kind: &str) -> Option<&str> {
        self.get(kind).map(|copied| copied.name.as_str())
    }
}

/// `None` until a read of the definitions has been handed in.
static COPIES: RwLock<Option<Arc<Copies>>> = RwLock::new(None);

fn held() -> Option<Arc<Copies>> {
    COPIES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Replaces this process's copies with the ones `definitions` holds.
pub fn replace_copies(definitions: &[Definition]) {
    let copies = Arc::new(Copies::of(definitions));
    *COPIES.write().unwrap_or_else(PoisonError::into_inner) = Some(copies);
}

/// [`Copies::runtime`] of this process's copies.
pub fn runtime_kind(kind: &str) -> &str {
    held().map_or(kind, |copies| copies.runtime(kind))
}

/// [`Copies::name`] of this process's copies.
pub fn copy_name(kind: &str) -> Option<String> {
    held()?.name(kind).map(str::to_owned)
}
