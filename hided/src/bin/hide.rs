#![allow(clippy::disallowed_macros)] // the terminal is this command's output: it prints to the operator's own terminal and holds no lock

fn main() {
    // `hide ... | head` closes our stdout early; end quietly, not with a panic.
    hide_platform::stdio::exit_quietly_when_stdout_closes();
    let raw: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // The command a Windows kit puts in the account's command folder hands
    // the call, as given, to the installation's own `hide` before anything
    // here reads where this program sits (`command_shim`).
    if let Some(code) = hided::command_shim::run(&raw) {
        std::process::exit(code);
    }
    // A pane's start of an agent with a profile runs the agent in this
    // process's place, so nothing else runs first (`agent_exec`).
    if let Some(code) = hided::agent_exec::run(&raw) {
        std::process::exit(code);
    }
    // Started by ssh as its askpass while Hide connects a device, `hide`
    // hands ssh's question to the device row and prints the answer (PRD
    // system-ssh-device-link D-05); the prompt may be any bytes.
    if let Some(code) = hide_node::ssh::askpass::client(&raw) {
        std::process::exit(code);
    }
    if let Some(code) = hided::pane_install::hand_off(&raw) {
        std::process::exit(code);
    }
    let args: Vec<String> = std::env::args().collect();
    // Every answer leaves through the command line's edge, which spells it
    // for the command this line runs (`cli_answer`).
    hided::cli_answer::begin(&args);
    let parsed = hided::cli::parse_args(&args);
    if let Err(error) = &parsed
        && hided::cli::refuses_as_json(&args)
    {
        hided::cli_answer::print(&serde_json::json!({
            "ok": false,
            "reason": "invalid_arguments",
            "next_action": error,
        }));
        std::process::exit(2);
    }
    match parsed.and_then(hided::cli::run) {
        Ok(()) => {}
        Err(error) => {
            eprintln!("{}", hided::cli_answer::text(&error));
            std::process::exit(2);
        }
    }
}
