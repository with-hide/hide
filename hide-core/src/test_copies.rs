//! The copies this crate's unit tests resolve kinds by. The table is one per
//! process (`hide_agent_adapter::replace_copies`), so a test installs only
//! through [`install`]: one fixed set, once, which no test replaces or clears.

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
