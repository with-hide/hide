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
//! `src/plugin/helper.rs`), and it tells the helper its version, so a script
//! the helper cannot answer does nothing (B13).
//!
//! It goes into the default agent folders, the ones the agents read their
//! extensions from, and into each Hide profile's account
//! (`docs/agent-hooks/installing.md`, Profile accounts); an omp profile or a
//! `PI_CODING_AGENT_DIR` folder no Hide profile names gets none (PRD non-goal).

use hide_agent_adapter::AgentId;

use crate::plugin::{Language, Plugin, PluginFile};

/// The extension's version: the marker's, and the one the extension tells the
/// helper. Raise both when the text or the helper protocol changes.
pub const VERSION: u32 = 20;
const VERSION_TEXT: &str = "20";

/// The oldest extension the helper still answers. An agent runs the one it
/// loaded until it is started again, so an update of Hide finds older ones at
/// work. Raise this only when a request such a script sends, or an answer it
/// reads, means something else now; a word added beside them does not, since a
/// script that does not send it is taken as not saying it.
/// `tests/it/kept_open.rs` runs the released bytes of this version against the
/// helper. 15 (Hide 1.2.0) is the first released one that runs in a pane of
/// Hide's own.
pub const OLDEST_ANSWERED: u32 = 15;

/// The first extension that hands on the files of an omp `edit` of several, by
/// its list or its patch (`PluginFile::names_every_file`).
const NAMES_EVERY_FILE: u32 = 20;

/// The marker's name, one for both files: they differ only in the agent's name.
pub const SOURCE_NAME: &str = "hide-extension";

const TEMPLATE: &str = include_str!("pi_extension/extension.js");

pub const PI: PluginFile = PluginFile {
    agent: "Pi",
    noun: "extension",
    language: Language::JavaScript,
    own_folder: None,
    source_name: SOURCE_NAME,
    version: VERSION,
    oldest_answered: OLDEST_ANSWERED,
    names_every_file: NAMES_EVERY_FILE,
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
    noun: "extension",
    language: Language::JavaScript,
    own_folder: None,
    source_name: SOURCE_NAME,
    version: VERSION,
    oldest_answered: OLDEST_ANSWERED,
    names_every_file: NAMES_EVERY_FILE,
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
