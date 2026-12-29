//! Hide's plugin for OpenCode 2: a folder of its own in OpenCode's plugins
//! folder (`$XDG_CONFIG_HOME/opencode/plugins/hide/`), which OpenCode loads
//! unasked, with the two halves OpenCode takes a plugin in by their names.
//!
//! OpenCode runs every conversation of an account in one background server and
//! the server half (`server.js`) with it, so that half belongs to no pane. It
//! asks the helper (`hide-agent-hooks opencode <operation>`,
//! `src/plugin/helper.rs`) with the conversation it asks for, and Hide finds
//! the pane that shows it (`crate::pane::HIDE_SESSION`, ADR 0009). The
//! terminal half (`tui.js`) runs in the pane's own program and tells Hide
//! which conversation the pane shows and what that conversation does. Each
//! tells the helper its version, so a script the helper cannot answer does
//! nothing.

use hide_agent_adapter::{AgentId, PluginDialect};

use crate::plugin::{Language, Plugin, PluginFile, RETIRED_OPENCODE};

/// The plugin's version: the markers' and the one both halves tell the
/// helper. Raise it when a text or the helper protocol changes.
pub const VERSION: u32 = 1;
const VERSION_TEXT: &str = "1";

/// The oldest plugin the helper still answers, by the rule of
/// [`crate::pi_extension::OLDEST_ANSWERED`]. OpenCode loads a changed file
/// again by itself, in open terminals too, so an older one is met only while
/// an update is being written.
pub const OLDEST_ANSWERED: u32 = 1;

/// What a start hands over by: the model and the effort chosen for it with
/// the file of its first prompt, and the conversation it forks, the words of
/// the definition file's `[launch]`.
const MODEL_VARIABLE: &str = "HIDE_OPENCODE_MODEL";
const EFFORT_VARIABLE: &str = "HIDE_OPENCODE_EFFORT";
const FORK_VARIABLE: &str = "HIDE_OPENCODE_FORK";
const PROMPT_FILE_VARIABLE: &str = "HIDE_OPENCODE_PROMPT_FILE";

/// The marker's name, one for both files, and none a build before 1.3.0 wrote
/// ([`RETIRED_OPENCODE`]).
pub const SOURCE_NAME: &str = "hide-opencode-2-plugin";

const SERVER: PluginFile = PluginFile {
    agent: "OpenCode",
    noun: PluginDialect::OpenCode.noun(),
    language: Language::JavaScript,
    own_folder: Some("hide"),
    source_name: SOURCE_NAME,
    version: VERSION,
    oldest_answered: OLDEST_ANSWERED,
    config: AgentId::OpenCode,
    file_name: "server.js",
    template: include_str!("opencode_plugin/server.js"),
    constants: &[
        ("__HIDE_VERSION__", VERSION_TEXT),
        ("__HIDE_MODEL_NAME__", MODEL_VARIABLE),
        ("__HIDE_EFFORT_NAME__", EFFORT_VARIABLE),
        ("__HIDE_FORK_NAME__", FORK_VARIABLE),
        ("__HIDE_PROMPT_FILE_NAME__", PROMPT_FILE_VARIABLE),
    ],
};

/// The terminal's half, which takes the helper and all it shares with the
/// server's from that file.
const TERMINAL: PluginFile = PluginFile {
    file_name: "tui.js",
    template: include_str!("opencode_plugin/tui.js"),
    constants: &[],
    ..SERVER
};

pub const PLUGIN: Plugin = Plugin {
    files: &[SERVER, TERMINAL],
    listing: None,
    replaces: Some(&RETIRED_OPENCODE),
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_reads_a_start_by_the_names_it_is_handed_over_by() {
        let start = AgentId::OpenCode.adapter().start.unwrap();
        let choice = hide_agent_adapter::LaunchChoice {
            model: Some("m".to_owned()),
            effort: Some("e".to_owned()),
        };
        let names = |fork| -> Vec<String> {
            let handed = start.start_variables(&choice, fork, &[]);
            handed.into_iter().map(|(name, _)| name).collect()
        };
        assert_eq!(names(None), [MODEL_VARIABLE, EFFORT_VARIABLE]);
        assert_eq!(names(Some("ses_1")), [FORK_VARIABLE]);
        assert_eq!(start.prompt_file, Some(PROMPT_FILE_VARIABLE));
    }

    #[test]
    fn the_halves_carry_the_one_version_and_the_installations_name() {
        assert_eq!(VERSION_TEXT.parse::<u32>(), Ok(VERSION));
        let helper = std::path::Path::new("/kit/hide-agent-hooks");
        let state = std::env::temp_dir();
        let device = crate::route::HookTarget::new(helper, &state)
            .unwrap()
            .of_install("root:/device")
            .unwrap();
        let mark = crate::route::mark("root:/device").unwrap();
        for (text, name) in [
            (SERVER.text(helper), "hide".to_owned()),
            (SERVER.text(device), format!("hide-{mark}")),
        ] {
            assert!(text.contains(&format!("\nconst VERSION = {VERSION};\n")));
            assert!(text.contains(&format!("\nexport const NAME = \"{name}\";\n")));
        }
        // The halves as this version writes them. Another text is another
        // version: raise `VERSION` with it, or a copy this one wrote reads as
        // edited.
        let written = [SERVER, TERMINAL].map(|half| {
            let text = half.text(helper);
            text.lines().next().unwrap_or_default().to_owned()
        });
        let pinned = [
            "b036155ad4e3b582f6d2961e86990b186f7acdd2310f0ba12e278496a515ed2b",
            "abbe4c034132cbb12e443ed27b7f921e46d20da5ff86be5b657ec42e0c3cc778",
        ]
        .map(|pinned| format!("// {SOURCE_NAME}@{VERSION} sha256={pinned}"));
        assert_eq!(written, pinned);
    }
}
