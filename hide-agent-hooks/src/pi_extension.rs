//! Hide's extension for Pi and omp: one source (`pi_extension/extension.js`),
//! written as `~/.pi/agent/extensions/hide.ts` and
//! `~/.omp/agent/extensions/hide.ts`, the two differing only in the agent's
//! name (PRD pi-omp-extension D-01). omp is a fork of Pi with the same
//! extension shape; what only one host has (omp's subagents and `ask`) is
//! used where the host reports it.
//!
//! The file is plain JavaScript that is also valid TypeScript, in a `.ts`
//! file, so both hosts load it
//! from their user extension folder without a build step. Each prompt and
//! shell call asks the helper (`hide-agent-hooks pi|omp <operation>`,
//! `src/plugin/helper.rs`), and it tells the helper its version, so a file
//! another build wrote does nothing (B13).
//!
//! It goes into the default agent folders, the ones the agents read their
//! extensions from, and into each Hide profile's account
//! (`docs/agent-hooks/installing.md`, Profile accounts); an omp profile or a
//! `PI_CODING_AGENT_DIR` folder no Hide profile names gets none (PRD non-goal).

use hide_agent_adapter::{AgentId, PluginDialect};

use crate::plugin::{Language, Plugin, PluginFile};

/// The extension's version: the marker's, and the one the extension tells the
/// helper. Raise both when the text or the helper protocol changes.
pub const VERSION: u32 = 20;
const VERSION_TEXT: &str = "20";

/// The marker's name, one for both files: they differ only in the agent's name.
pub const SOURCE_NAME: &str = "hide-extension";

const TEMPLATE: &str = include_str!("pi_extension/extension.js");

pub const PI: PluginFile = PluginFile {
    agent: "Pi",
    noun: PluginDialect::Pi.noun(),
    language: Language::JavaScript,
    own_folder: None,
    source_name: SOURCE_NAME,
    version: VERSION,
    config: AgentId::Pi,
    file_name: "hide.ts",
    template: TEMPLATE,
    constants: &[
        ("__HIDE_AGENT__", "\"pi\""),
        ("__HIDE_VERSION__", VERSION_TEXT),
    ],
};

pub const OMP: PluginFile = PluginFile {
    agent: "omp",
    noun: PluginDialect::Omp.noun(),
    language: Language::JavaScript,
    own_folder: None,
    source_name: SOURCE_NAME,
    version: VERSION,
    config: AgentId::Omp,
    file_name: "hide.ts",
    template: TEMPLATE,
    constants: &[
        ("__HIDE_AGENT__", "\"omp\""),
        ("__HIDE_VERSION__", VERSION_TEXT),
    ],
};

pub const PI_PLUGIN: Plugin = Plugin {
    files: &[PI],
    listing: None,
};

pub const OMP_PLUGIN: Plugin = Plugin {
    files: &[OMP],
    listing: None,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_the_extension_tells_the_helper_is_its_markers() {
        assert_eq!(VERSION_TEXT.parse::<u32>(), Ok(VERSION));
        for file in [&PI, &OMP] {
            let text = file.text(std::path::Path::new("/kit/hide-agent-hooks"));
            assert!(text.starts_with(&format!("// {}@{VERSION} ", file.source_name)));
            assert!(text.contains(&format!("const VERSION = {VERSION};")));
        }
    }
}
