//! Hide's extension for Pi, omp and Gajae-Code: one source (`pi_extension/extension.js`),
//! written as `~/.pi/agent/extensions/hide.ts` and
//! `~/.omp/agent/extensions/hide.ts`, the two differing only in the agent's
//! name (PRD pi-omp-extension D-01), and Gajae-Code's
//! `~/.gjc/agent/extensions/hide.ts` in what its host does otherwise. omp is a fork of Pi with the same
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

use hide_agent_adapter::{AgentId, PluginDialect};

use crate::plugin::{Language, Plugin, PluginFile};

/// The extension's version: the marker's, and the one the extension tells the
/// helper. Raise both when the text or the helper protocol changes.
pub const VERSION: u32 = 21;
const VERSION_TEXT: &str = "21";

/// The oldest extension the helper still answers. An agent runs the one it
/// loaded until it is started again, so an update of Hide finds older ones at
/// work. Raise this only when a request such a script sends, or an answer it
/// reads, means something else now; a word added beside them does not, since a
/// script that does not send it is taken as not saying it.
/// `tests/it/kept_open.rs` runs the released bytes of this version against the
/// helper. 15 (Hide 1.2.0) is the first released one that runs in a pane of
/// Hide's own.
pub const OLDEST_ANSWERED: u32 = 15;

/// The marker's name, one for both files: they differ only in the agent's name.
pub const SOURCE_NAME: &str = "hide-extension";

const TEMPLATE: &str = include_str!("pi_extension/extension.js");

/// What stands in the template where the three hosts differ. Pi's and omp's
/// two files are the ones already installed, byte for byte: what only
/// Gajae-Code needs is in `pi_extension/gjc_host.js` and in its own list.
const COUNTS: &str = "AGENT === \"omp\"";
const NO_COUNTS: &str = "AGENT !== \"omp\"";

macro_rules! constants {
    ($agent:literal) => {
        &[
            ("__HIDE_AGENT__", $agent),
            ("__HIDE_VERSION__", VERSION_TEXT),
            ("__HIDE_NESTED__", ""),
            ("__HIDE_NO_COUNTS__", NO_COUNTS),
            ("__HIDE_COUNTS_START__", COUNTS),
            ("__HIDE_COUNTS_REST__", COUNTS),
            ("__HIDE_COUNTS_CLOSE__", COUNTS),
            // omp has no event for a turn that settled, nor has gjc.
            ("__HIDE_ENDS_TURN__", COUNTS),
            ("__HIDE_MORE_EVENTS__", ""),
            ("__HIDE_EXPORT__", "export default "),
            ("__HIDE_HOST__", ""),
            ("__HIDE_SHARED_END__", ""),
            ("__HIDE_SHARED__", ""),
        ]
    };
}

pub const PI: PluginFile = PluginFile {
    agent: "Pi",
    noun: PluginDialect::Pi.noun(),
    language: Language::JavaScript,
    own_folder: None,
    source_name: SOURCE_NAME,
    version: VERSION,
    oldest_answered: OLDEST_ANSWERED,
    config: AgentId::Pi,
    file_name: "hide.ts",
    template: TEMPLATE,
    constants: constants!("\"pi\""),
};

pub const OMP: PluginFile = PluginFile {
    agent: "omp",
    noun: PluginDialect::Omp.noun(),
    language: Language::JavaScript,
    own_folder: None,
    source_name: SOURCE_NAME,
    version: VERSION,
    oldest_answered: OLDEST_ANSWERED,
    config: AgentId::Omp,
    file_name: "hide.ts",
    template: TEMPLATE,
    constants: constants!("\"omp\""),
};

/// The version of Gajae-Code's file, its own: the first is 1.
pub const GJC_VERSION: u32 = 1;
const GJC_VERSION_TEXT: &str = "1";

/// Gajae-Code's file: the same extension, with what its host does otherwise
/// (`pi_extension/gjc_host.js`) under it. gjc loads the module anew for each
/// subagent, so what the sessions of a process share is kept on the process.
pub const GJC: PluginFile = PluginFile {
    agent: "Gajae-Code",
    noun: PluginDialect::Gjc.noun(),
    language: Language::JavaScript,
    own_folder: None,
    source_name: SOURCE_NAME,
    version: GJC_VERSION,
    oldest_answered: GJC_VERSION,
    config: AgentId::Gjc,
    file_name: "hide.ts",
    template: TEMPLATE,
    constants: &[
        ("__HIDE_AGENT__", "\"gjc\""),
        ("__HIDE_VERSION__", GJC_VERSION_TEXT),
        (
            // A shell of gjc's, of Claude Code's or of Codex's.
            "__HIDE_NESTED__",
            "env.GJCCODE === \"1\" || env.CLAUDECODE === \"1\" || env.CODEX_THREAD_ID || ",
        ),
        ("__HIDE_NO_COUNTS__", "false"),
        ("__HIDE_COUNTS_START__", "true"),
        ("__HIDE_COUNTS_REST__", "true"),
        ("__HIDE_COUNTS_CLOSE__", "true"),
        ("__HIDE_ENDS_TURN__", "true"),
        (
            "__HIDE_MORE_EVENTS__",
            r#"
  // `/fork` in the pane goes on in a session of its own.
  on("session_branch", (_event, ctx) => onSessionStart(state, ctx));
  on("session_context_clear", (_event, ctx) => onCleared(state, ctx));
  // Before the prompt's own handler looks for the letters and the guidance of the file the session is in.
  for (const name of ["before_agent_start", "message_end", "agent_end"]) on(name, (_event, ctx) => onMaybeMoved(state, ctx));"#,
        ),
        ("__HIDE_EXPORT__", ""),
        ("__HIDE_HOST__", include_str!("pi_extension/gjc_host.js")),
        ("__HIDE_SHARED_END__", ")"),
        (
            "__HIDE_SHARED__",
            "(globalThis[Symbol.for(\"hide.extension\")] ??= ",
        ),
    ],
};

pub const PI_PLUGIN: Plugin = Plugin {
    files: &[PI],
    listing: None,
    replaces: None,
};

pub const GJC_PLUGIN: Plugin = Plugin {
    files: &[GJC],
    listing: None,
    replaces: None,
};

pub const OMP_PLUGIN: Plugin = Plugin {
    files: &[OMP],
    listing: None,
    replaces: None,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// A placeholder left in a file would be a word its host cannot read.
    #[test]
    fn no_file_keeps_a_placeholder() {
        for file in [&PI, &OMP, &GJC] {
            let text = file.text(std::path::Path::new("/kit/hide-agent-hooks"));
            assert_eq!(text.find("__HIDE_"), None, "{}", file.agent);
        }
    }

    #[test]
    fn the_version_the_extension_tells_the_helper_is_its_markers() {
        assert_eq!(VERSION_TEXT.parse::<u32>(), Ok(VERSION));
        for file in [&PI, &OMP] {
            let text = file.text(std::path::Path::new("/kit/hide-agent-hooks"));
            assert!(text.starts_with(&format!("// {}@{VERSION} ", file.source_name)));
            assert!(text.contains(&format!("const VERSION = {VERSION};")));
        }
        assert_eq!(GJC_VERSION_TEXT.parse::<u32>(), Ok(GJC_VERSION));
        let text = GJC.text(std::path::Path::new("/kit/hide-agent-hooks"));
        assert!(text.contains(&format!("const VERSION = {GJC_VERSION};")));
        assert_eq!(text.matches("export default").count(), 1);
    }
}
