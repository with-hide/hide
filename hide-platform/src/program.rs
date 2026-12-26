// Partly derived from Herdr v0.9.5 (https://github.com/herdrdev/herdr, commit
// 2ecf19a), src/detect/mod.rs: `script_arg_agent_name`, `flag_matches`,
// `option_takes_value`, `is_python_runtime` and `path_basename`.
// Copyright 2025 herdr contributors. Licensed under the Apache License,
// Version 2.0; see NOTICE at the repository root.
// Changed by Hide: a runtime's script is named by its file name without its
// extension instead of being matched against Herdr's agent table, deno's
// `run` is passed over, and the shell, cmd and PowerShell forms are not taken.

//! What a program is known by, from the name the system gives it and its
//! arguments: what an agent definition's `executables` and `packages`
//! recognize it by, for the pane holder and for the proof of a pane alike.

/// The name a program is recognized by: its first argument's file name, or
/// the system's name for it when it has none, without `.exe`; for a runtime
/// that runs a script, the script's file name without its extension.
pub fn name(system_name: &str, argv: &[String]) -> String {
    let name = executable_name(system_name, argv);
    match runtime_script(system_name, argv) {
        Some(script) => without_extension(path_basename(script)).to_owned(),
        None => name.to_owned(),
    }
}

/// The installed package of the script a runtime runs, where the system's
/// package manager names one (`crate::process::package_of_script`).
pub fn package(system_name: &str, argv: &[String]) -> Option<String> {
    runtime_script(system_name, argv).and_then(crate::process::package_of_script)
}

/// Whether the program is a Python that runs `module`: by `-m`, or by code
/// handed to `-c` that names it, as an installer's launcher does.
pub fn runs_module(system_name: &str, argv: &[String], module: &str) -> bool {
    if !is_python_runtime(&executable_name(system_name, argv).to_lowercase()) {
        return false;
    }
    let mut args = argv.iter().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-m" => return args.next().is_some_and(|run| run == module),
            "-c" => return args.next().is_some_and(|code| names_module(code, module)),
            option if option_takes_value(option) => {
                args.next();
            }
            option if option.starts_with('-') => {}
            _ => return false,
        }
    }
    false
}

/// `module` as a whole name in `code`, no part of a longer one.
fn names_module(code: &str, module: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.');
    code.match_indices(module)
        .any(|(at, _)| !code[..at].ends_with(part) && !code[at + module.len()..].starts_with(part))
}

fn executable_name<'a>(system_name: &'a str, argv: &'a [String]) -> &'a str {
    let program = argv
        .first()
        .map(String::as_str)
        .filter(|first| !first.is_empty())
        .unwrap_or(system_name);
    without_exe(path_basename(program))
}

fn runtime_script<'a>(system_name: &str, argv: &'a [String]) -> Option<&'a str> {
    let runtime = executable_name(system_name, argv).to_lowercase();
    match runtime.as_str() {
        "node" | "bun" => script_arg(argv, &["-e", "--eval", "-p", "--print"], &[], false),
        "deno" => script_arg(argv, &["-e", "--eval"], &[], true),
        runtime if is_python_runtime(runtime) => script_arg(argv, &["-c"], &["-m"], false),
        _ => None,
    }
}

/// The script a runtime's arguments name: the first that is not an option
/// (or the one after `--`), none when the runtime runs code given inline
/// or a module. `subcommand` passes over a leading `run`, as deno takes it.
fn script_arg<'a>(
    argv: &'a [String],
    eval_flags: &[&str],
    module_flags: &[&str],
    subcommand: bool,
) -> Option<&'a str> {
    let mut args = argv.iter().skip(1);
    let mut first = true;
    while let Some(arg) = args.next() {
        if arg == "--" {
            return args
                .next()
                .map(String::as_str)
                .filter(|arg| !arg.is_empty());
        }
        if flag_matches(arg, eval_flags) || flag_matches(arg, module_flags) {
            return None;
        }
        if arg.starts_with('-') {
            if option_takes_value(arg) {
                let _ = args.next();
            }
            continue;
        }
        if subcommand && first && arg == "run" {
            first = false;
            continue;
        }
        let token = arg.trim_matches(|c| matches!(c, '"' | '\''));
        return (!token.is_empty()).then_some(token);
    }
    None
}

fn flag_matches(arg: &str, flags: &[&str]) -> bool {
    flags
        .iter()
        .any(|flag| arg == *flag || short_flag_payload(arg, flag) || long_flag_value(arg, flag))
}

fn short_flag_payload(arg: &str, flag: &str) -> bool {
    flag.starts_with('-')
        && !flag.starts_with("--")
        && arg.starts_with(flag)
        && arg.len() > flag.len()
}

fn long_flag_value(arg: &str, flag: &str) -> bool {
    flag.starts_with("--")
        && arg
            .strip_prefix(flag)
            .is_some_and(|rest| rest.starts_with('='))
}

fn option_takes_value(arg: &str) -> bool {
    matches!(
        arg,
        "-r" | "--require"
            | "--loader"
            | "--import"
            | "--experimental-loader"
            | "--inspect-port"
            | "-W"
            | "-X"
            | "-S"
            | "-L"
            | "-o"
    )
}

fn is_python_runtime(name: &str) -> bool {
    matches!(name, "python" | "pythonw")
        || name.strip_prefix("python").is_some_and(|version| {
            !version.is_empty()
                && version
                    .split('.')
                    .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
        })
}

fn path_basename(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|component| !component.is_empty())
        .unwrap_or(path)
}

fn without_exe(name: &str) -> &str {
    match name.len().checked_sub(4) {
        Some(cut) if name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".exe") => {
            &name[..cut]
        }
        _ => name,
    }
}

fn without_extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(system: &str, argv: &[&str]) -> String {
        let argv: Vec<String> = argv.iter().map(|arg| (*arg).to_owned()).collect();
        name(system, &argv)
    }

    #[test]
    fn a_program_is_named_by_its_file_and_a_runtime_by_the_script_it_runs() {
        assert_eq!(named("claude", &["/Users/me/.local/bin/claude"]), "claude");
        assert_eq!(named("codex.exe", &[]), "codex");
        assert_eq!(named("CODEX.EXE", &["C:\\bin\\Codex.EXE"]), "Codex");
        assert_eq!(named("node", &["node", "/Users/me/.local/bin/pi"]), "pi");
        assert_eq!(
            named(
                "node",
                &["node", "--require", "x", "/opt/qwen/cli.js", "--tui"]
            ),
            "cli"
        );
        assert_eq!(named("bun", &["bun", "--", "./agent.ts"]), "agent");
        assert_eq!(named("deno", &["deno", "run", "-A", "/x/tool.ts"]), "tool");
        assert_eq!(
            named("python3.12", &["python3.12", "/srv/hermes.py"]),
            "hermes"
        );
        assert_eq!(named("python3", &["python3", "-m", "aider"]), "python3");
        assert_eq!(named("node", &["node", "-e", "console.log(1)"]), "node");
        assert_eq!(named("node", &["node"]), "node");
        assert_eq!(named("pythonx", &["pythonx", "script.py"]), "pythonx");
    }

    /// The arguments of Hermes Agent 1.1.1's client and gateway, as macOS
    /// gave them on 2026-12-26, the client's code cut.
    #[test]
    fn a_python_runs_the_module_its_arguments_name() {
        let runs = |argv: &[&str]| {
            let argv: Vec<String> = argv.iter().map(|arg| (*arg).to_owned()).collect();
            runs_module("python3.14", &argv, "hermes_cli.main")
        };
        let python = "/h/.hermes/tools/python-3.14.9/bin/python3";
        let code = "import sys\nfrom hermes_cli.main import main\nsys.exit(main())\n";
        assert!(runs(&[python, "-I", "-I", "-c", code]));
        assert!(runs(&[python, "-m", "hermes_cli.main", "gateway", "run"]));
        assert!(runs(&["C:\\h\\pythonw.exe", "-m", "hermes_cli.main"]));
        for other in [
            &[python, "-m", "hermes_cli.main_other"][..],
            &[python, "-c", "import my_hermes_cli.main"],
            &[python, "-c", "import hermes_cli.main2"],
            &[python, "script.py", "-m", "hermes_cli.main"],
            &["/usr/bin/claude", "-m", "hermes_cli.main"],
            &[python],
        ] {
            assert!(!runs(other), "{other:?}");
        }
    }
}
