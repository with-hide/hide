//! The process's tables in this crate's unit tests: the copies of built-in
//! agents (`hide_agent_adapter::replace_copies`) and the agents definition
//! files add to Hide Bot's (`hide_desk::replace_added`). `cargo test` runs
//! the tests as threads of one process, so each table is every test's.
//!
//! No test replaces the process's: a test that resolves a copy installs the
//! one fixed set through [`install`], once, and a test that hands a read of
//! the definitions to a runtime keeps tables of its own thread's first
//! ([`own`]), which `settle_and_hand_off` holds it to ([`settling`]).

use std::cell::Cell;
use std::sync::{Arc, LazyLock};

use hide_agent_adapter::definition::{Catalog, UserFile};

/// `myclaude`, "My Claude", a copy of Claude Code.
static CATALOG: LazyLock<Arc<Catalog>> = LazyLock::new(|| {
    let catalog = Catalog::read(vec![UserFile::Text {
        name: "myclaude.toml".to_owned(),
        text: "schema = 1\nid = \"myclaude\"\nname = \"My Claude\"\nbased_on = \"claude-code\"\nexecutables = [\"myclaude\"]\n".to_owned(),
    }]);
    hide_agent_adapter::replace_copies(&catalog.definitions);
    Arc::new(catalog)
});

pub(crate) fn install() -> Arc<Catalog> {
    Arc::clone(&CATALOG)
}

thread_local! {
    static OWNS: Cell<bool> = const { Cell::new(false) };
}

/// Both tables as this test's own until the answer is dropped: empty of
/// copies and holding the built-in files' agents, as a process that read no
/// definitions has them. What the test's thread reads into a runtime and
/// resolves from here reaches no other test, and no other test's reaches
/// it. Only the thread that took them reads them, so a test whose runtime
/// resolves a kind on another thread cannot use this.
pub(crate) fn own() -> Own {
    let own = Own {
        _copies: hide_agent_adapter::own_copies(),
        _added: hide_desk::own_added(),
    };
    OWNS.set(true);
    own
}

/// A test's own tables ([`own`]).
#[must_use = "the test reads the process's tables again once this is dropped"]
pub(crate) struct Own {
    _copies: hide_agent_adapter::OwnCopies,
    _added: hide_desk::OwnAdded,
}

impl Drop for Own {
    fn drop(&mut self) {
        OWNS.set(false);
    }
}

/// Refuses a read of the definitions a test hands in on a thread that keeps
/// no tables of its own: it would replace the process's under every other
/// test, and stay after this one.
#[track_caller]
pub(crate) fn settling() {
    assert!(
        OWNS.get(),
        "a test that hands in a read of the definitions keeps tables of its own first: \
         `let _tables = crate::test_tables::own();`"
    );
}
