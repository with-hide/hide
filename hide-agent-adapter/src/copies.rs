//! The operator's copies of built-in agents (`based_on`) as this process
//! knows them: the one place that answers which runtime a kind speaks. A kind
//! string stays the copy's own id everywhere; [`runtime_kind`] is what
//! [`crate::adapter`], and through it every session reader, resolves it by.
//!
//! The table is the catalog of the machine this process is on: the core
//! replaces it whole each time it has read the definition folder, so an edited
//! or removed copy takes effect and nothing of an earlier read stays. A
//! process that reads no definitions has an empty table.
//!
//! A test's process is every other test's too, so a test that hands in a
//! read keeps a table of its own thread's while it runs ([`own_copies`]).

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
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

thread_local! {
    /// Whether this thread keeps a table of its own ([`own_copies`]). It is
    /// all a lookup reads of the thread, so a lookup still allocates nothing.
    static OWNS: Cell<bool> = const { Cell::new(false) };
    /// That table: `None` until a read is handed in, as the process's is.
    static OWN: RefCell<Option<Arc<Copies>>> = const { RefCell::new(None) };
}

fn held() -> Option<Arc<Copies>> {
    if OWNS.get() {
        return OWN.with_borrow(Clone::clone);
    }
    COPIES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Replaces this process's copies with the ones `definitions` holds, or
/// this thread's own while it keeps some ([`own_copies`]).
pub fn replace_copies(definitions: &[Definition]) {
    let copies = Some(Arc::new(Copies::of(definitions)));
    if OWNS.get() {
        OWN.set(copies);
    } else {
        *COPIES.write().unwrap_or_else(PoisonError::into_inner) = copies;
    }
}

/// Gives this thread copies of its own until the answer is dropped: from
/// here the thread replaces and resolves by that table, which is empty
/// until a read is handed in, as a process's is, and which no other thread
/// reads.
///
/// For a test that hands in a read of the definitions: `cargo test` runs a
/// binary's tests as threads of one process, so the process's table is
/// every other test's too, and one test's read was another's copies.
///
/// # Panics
///
/// When the thread already keeps copies of its own: the first to be dropped
/// would hand the thread back to the process's table under the other.
#[doc(hidden)]
pub fn own_copies() -> OwnCopies {
    assert!(
        !OWNS.replace(true),
        "this thread already keeps copies of its own"
    );
    OwnCopies(PhantomData)
}

/// A thread's own copies ([`own_copies`]), which end when this is dropped,
/// on the thread that took them.
#[doc(hidden)]
#[must_use = "the thread reads the process's copies again once this is dropped"]
pub struct OwnCopies(PhantomData<*const ()>);

impl Drop for OwnCopies {
    fn drop(&mut self) {
        OWN.set(None);
        OWNS.set(false);
    }
}

/// [`Copies::runtime`] of this process's copies.
pub fn runtime_kind(kind: &str) -> &str {
    held().map_or(kind, |copies| copies.runtime(kind))
}

/// [`Copies::name`] of this process's copies.
pub fn copy_name(kind: &str) -> Option<String> {
    held()?.name(kind).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::{Catalog, UserFile};

    fn copy(id: &str) -> Catalog {
        let catalog = Catalog::read(vec![UserFile::Text {
            name: format!("{id}.toml"),
            text: format!(
                "schema = 1\nid = \"{id}\"\nname = \"Mine\"\nbased_on = \"claude-code\"\nexecutables = [\"{id}\"]\n"
            ),
        }]);
        assert_eq!(catalog.rejected, []);
        catalog
    }

    /// A thread that keeps copies of its own hands a read to no other
    /// thread and takes none from another's, and reads the process's again
    /// once it lets go: with one table, a test that handed in a read under
    /// `cargo test` left it for every test after it in the process.
    #[test]
    fn a_threads_own_copies_are_no_other_threads_and_end_when_dropped() {
        // Names no other test of this binary hands in.
        let (mine, theirs) = ("own-copies-mine", "own-copies-theirs");
        let elsewhere = |kind: &'static str| {
            std::thread::spawn(move || runtime_kind(kind).to_owned())
                .join()
                .unwrap()
        };
        let own = own_copies();
        assert_eq!(runtime_kind(mine), mine, "empty until a read");
        replace_copies(&copy(mine).definitions);
        assert_eq!(runtime_kind(mine), "claude-code");
        assert_eq!(copy_name(mine).as_deref(), Some("Mine"));
        assert_eq!(elsewhere(mine), mine);

        // A read another thread hands in is not this thread's.
        std::thread::spawn(move || {
            let _own = own_copies();
            replace_copies(&copy(theirs).definitions);
            assert_eq!(runtime_kind(theirs), "claude-code");
        })
        .join()
        .unwrap();
        assert_eq!(runtime_kind(theirs), theirs);
        assert_eq!(runtime_kind(mine), "claude-code");

        drop(own);
        assert_eq!(runtime_kind(mine), mine);
        // And the next one on this thread starts empty.
        let _own = own_copies();
        assert_eq!(runtime_kind(mine), mine);
    }
}
