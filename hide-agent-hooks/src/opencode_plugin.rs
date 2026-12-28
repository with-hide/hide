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
    constants: &[("__HIDE_VERSION__", VERSION_TEXT)],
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
        for (half, pinned) in [
            (
                SERVER,
                "ac4067fe66bf70befbf65a10ca4c3780c12a2681d5f24dbcfb0dc385b0cc4b28",
            ),
            (
                TERMINAL,
                "966ca832ffc52e7baba0168752b2ade6445a55139ff9b74188565976bdcc884c",
            ),
        ] {
            let text = half.text(helper);
            assert_eq!(
                text.lines().next(),
                Some(format!("// {SOURCE_NAME}@{VERSION} sha256={pinned}").as_str()),
                "{}",
                half.file_name
            );
        }
    }
}
