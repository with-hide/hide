//! `hided node`: this program in its node role on a registered device,
//! started by the core over the stdin and stdout of an SSH exec channel
//! (PRD core-host-node D-02) or of the `wsl.exe` that runs it in a WSL
//! distribution (PRD wsl-device D-07). `serve` answers the node contract
//! until its input closes, its panes' credentials and commands and its
//! terminals included.

#![allow(clippy::disallowed_macros)] // the terminal is this command's output: it prints to the operator's own terminal and holds no lock

use std::ffi::OsString;
use std::io;

/// What a device answers to `hided node --version`: the role, the build and
/// the node protocol it speaks.
pub fn version_line() -> String {
    format!(
        "hided-node {} protocol {}",
        env!("CARGO_PKG_VERSION"),
        hide_host::protocol::PROTOCOL_VERSION
    )
}

const USAGE: &str = "usage: hided node serve [--guest <folder>]|--version";

/// Runs the node subcommand named by `args`, the words after `node`.
pub fn run(args: &[OsString]) -> Result<(), String> {
    let words: Vec<&str> = args
        .iter()
        .map(|arg| arg.to_str().ok_or_else(|| USAGE.to_owned()))
        .collect::<Result<_, _>>()?;
    match words.as_slice() {
        ["serve"] => {
            // The link that started this node is where its records are read:
            // a device's own stderr reaches no log.
            hide_platform::diagnostic::install(hide_node::terminal::device::forward_diagnostic);
            ask_for_the_helpers_folder();
            // The node's terminals ride the same link (PRD
            // core-host-node-terminal D-18).
            let program = std::env::current_exe().map_err(|error| {
                format!("The helper could not tell where it runs from: {error}")
            })?;
            let terminals = helper_terminals(&program);
            // The process is the link (`LinkEnd::Process`): nothing ends
            // its standard input and output under a thread but its exit.
            crate::node_streams::serve(
                io::stdin(),
                io::stdout(),
                || {},
                None,
                |input, output| hide_host::serve::serve_with_terminals(input, output, &terminals),
            )
            .map_err(|error| error.to_string())
        }
        // A guest's node, started and supervised by this machine's hided
        // (PRD device-connect-iroh D-77).
        ["serve", "--guest", dir] => crate::guest_node::run(dir),
        // A word after `serve` this build does not know is a host of
        // another build asking for what this one cannot do: it says so by
        // its exit code, before any file is touched.
        ["serve", ..] => {
            eprintln!("{USAGE}");
            std::process::exit(hide_peer::protocol::launch::EXIT_UNKNOWN_WORD)
        }
        ["--version"] => {
            println!("{}", version_line());
            Ok(())
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// The installation a device's helper running `program` is: the helper
/// root its build sits in (`KitPlace::installed`), whose hook entries its
/// kit writes and judges and whose name its panes carry; a copy outside a
/// build folder installs nothing and names none.
fn helper_installation(program: &std::path::Path) -> hide_host::kit::Installation {
    hide_host::kit::Installation::of(hide_host::serve::KitPlace::installed(program), program, &[])
}

/// The terminals of a device's helper running `program`, which are its
/// installation (`hide_host::serve::Terminals::installation`): its panes
/// name it and its link judges its hooks by it.
fn helper_terminals(program: &std::path::Path) -> hide_node::terminal::device::NodeTerminals {
    hide_node::terminal::device::NodeTerminals::new(helper_installation(program))
}

/// Asks this account's own Hide, once as the node starts, for the folder
/// a switch handed to the machine that switched this one to a server
/// (D-49), when that machine is no longer paired here: removing it and
/// adding this machine again over SSH is the way back, and its node there
/// would otherwise keep the terminals' ownership while their shells run.
/// A folder no machine took, or an account whose Hide does not run (whose
/// guests' nodes then do not run either), asks nothing; a Hide that still
/// pairs that machine keeps it, and so does one that does not know the
/// ask. Either way the node goes on, and what the Hide answered is in its
/// log.
fn ask_for_the_helpers_folder() {
    let Ok(env) = crate::env::load() else {
        return;
    };
    let node = hide_kit::layout::device_node_state(&env.home);
    if hide_kit::layout::HelperGuest::read(&node).is_none() {
        return;
    }
    let answer =
        crate::workspace_cli::pairing_ask(&env, serde_json::json!({"verb": "release_helper"}));
    hide_node::diagnostics::emit(serde_json::json!({
        "component": "device_node",
        "kind": "device_node.helper_folder_asked",
        "answer": match &answer {
            Ok(answer) if answer["ok"] == true => answer["helper"].clone(),
            Ok(answer) => answer["reason"].clone(),
            Err(error) => serde_json::json!(error),
        },
        "by": answer.as_ref().ok().map(|answer| answer["by"].clone()),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device's helper names its panes by the installation its kit writes
    /// and judges the hooks of: the helper root its build sits in, and none
    /// for a copy outside a build folder, which installs nothing.
    #[test]
    fn a_helpers_panes_name_the_installation_its_kit_writes_the_hooks_of() {
        let home = std::path::PathBuf::from("/home/example");
        let root = home.join(".hide/host-helper");
        for (program, named) in [
            (
                root.join("0123456789abcdef").join("hided"),
                Some(format!("root:{}", root.display())),
            ),
            (
                std::path::PathBuf::from("/work/hide/target/debug/hided"),
                None,
            ),
        ] {
            // What its panes are handed and what its link's kit writes, both
            // read from the terminals the helper serves with.
            let terminals = helper_terminals(&program);
            let written = hide_host::kit::kit_target(
                &hide_host::serve::Terminals::installation(&terminals).kit,
                &home,
                Default::default(),
            )
            .ok()
            .map(|target| target.install);
            assert_eq!(
                terminals.pane_install().map(|pane| pane.id.clone()),
                named,
                "{}",
                program.display()
            );
            assert_eq!(written, named, "{}", program.display());
        }
    }
}
