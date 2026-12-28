//! Hide's plugin for Hermes Agent: a folder of its own in Hermes's plugin
//! folder (`$HERMES_HOME/plugins/hide/`), a manifest and one Python module that
//! needs nothing Hermes does not ship, which Hermes loads because its settings name
//! it under `plugins.enabled`.
//!
//! Hermes runs every conversation of an account in one background gateway
//! and the plugin with it, so the plugin belongs to no pane. It asks the
//! helper (`hide-agent-hooks hermes <operation>`, `src/plugin/helper.rs`)
//! with the conversation it asks for, and Hide finds the pane that shows it
//! (`crate::pane::HIDE_SESSION`, ADR 0009). A pane shows the conversation
//! that the plugin in the pane's own chat last told Hide of. It tells the helper its
//! version, so a script the helper cannot answer does nothing.

use hide_agent_adapter::{AgentId, PluginDialect};

use crate::plugin::{Language, Listing, Plugin, PluginFile};
use crate::yaml_list::ListAt;

/// The plugin's version: the markers', the manifest's and the one the module
/// tells the helper. Raise it when a text or the helper protocol changes.
pub const VERSION: u32 = 5;
const VERSION_TEXT: &str = "5";

/// The oldest plugin the helper still answers, by the rule of
/// [`crate::pi_extension::OLDEST_ANSWERED`]: Hermes's background process keeps
/// the one it loaded, whichever panes come and go. 1 was never released.
pub const OLDEST_ANSWERED: u32 = 2;

/// The marker's name, one for both files.
pub const SOURCE_NAME: &str = "hide-hermes-plugin";

const MODULE: PluginFile = PluginFile {
    agent: "Hermes",
    noun: PluginDialect::Hermes.noun(),
    language: Language::Python,
    own_folder: Some("hide"),
    source_name: SOURCE_NAME,
    version: VERSION,
    oldest_answered: OLDEST_ANSWERED,
    config: AgentId::Hermes,
    file_name: "__init__.py",
    template: include_str!("hermes_plugin/plugin.py"),
    constants: &[("__HIDE_VERSION__", VERSION_TEXT)],
};

const MANIFEST: PluginFile = PluginFile {
    language: Language::Yaml,
    file_name: "plugin.yaml",
    template: include_str!("hermes_plugin/plugin.yaml"),
    ..MODULE
};

pub const PLUGIN: Plugin = Plugin {
    files: &[MODULE, MANIFEST],
    listing: Some(Listing {
        file: "config.yaml",
        on: ListAt {
            section: "plugins",
            list: "enabled",
        },
        off: ListAt {
            section: "plugins",
            list: "disabled",
        },
    }),
    replaces: None,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_files_carry_the_one_version_and_the_installations_name() {
        assert_eq!(VERSION_TEXT.parse::<u32>(), Ok(VERSION));
        let helper = std::path::Path::new("/kit/hide-agent-hooks");
        let module = MODULE.text(helper);
        // The module as this version writes it. Another text is another version:
        // raise `VERSION` with it, or a copy this one wrote reads as edited.
        let pinned = "7f8f8dd088d6c8dae9f3ef24f88149b621f23f02445839c2c4b9a6ad09feaa3c";
        assert_eq!(
            module.lines().next(),
            Some(format!("# {SOURCE_NAME}@{VERSION} sha256={pinned}").as_str())
        );
        assert!(module.contains(&format!("\nVERSION = {VERSION}\n")));
        let state = std::env::temp_dir();
        let device = crate::route::HookTarget::new(helper, &state)
            .unwrap()
            .of_install("root:/device")
            .unwrap();
        let mark = crate::route::mark("root:/device").unwrap();
        for (text, name) in [
            (MANIFEST.text(helper), "hide".to_owned()),
            (MANIFEST.text(device), format!("hide-{mark}")),
        ] {
            assert!(
                text.contains(&format!("\nname: {name}\nversion: {VERSION}\n")),
                "{text}"
            );
        }
    }
}
