//! Generates each built-in agent definition's identity, and how Hide starts
//! the agent and reads its sessions, as constants from `agents/*.toml`, so
//! `AgentAdapter` and every caller read the TOML's values with no second copy
//! in Rust. Each file goes through the same
//! check of its fields as the operator's files (`src/definition/file.rs`),
//! so a built-in file that fails one fails the build; only the file's name
//! is checked here, since only the build maps a file to a constant. The
//! whole text is also included, for the loader that compiles the screen
//! rules (`src/definition.rs`).

use std::fmt::Write as _;
use std::path::Path;

#[path = "src/definition/file.rs"]
#[allow(dead_code)]
mod file;

fn main() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("agents");
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| {
            entry
                .expect("agents folder entry")
                .file_name()
                .into_string()
                .expect("UTF-8 name")
        })
        .filter(|name| name.ends_with(".toml"))
        .collect();
    names.sort();
    let mut out = String::new();
    let mut all = Vec::new();
    for name in &names {
        let path = folder.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        let fail = |what: String| -> ! { panic!("built-in agent definition {what}") };
        let parsed = file::read(name, &text, file::Origin::Builtin).unwrap_or_else(|e| fail(e));
        if format!("{}.toml", parsed.id) != *name {
            fail(format!("{name}: the file is named after its id"));
        }
        let display = file::required(name, "name", parsed.name).unwrap_or_else(|e| fail(e));
        let executables =
            file::required(name, "executables", parsed.executables).unwrap_or_else(|e| fail(e));
        let hooks = file::required(name, "hooks", parsed.hooks).unwrap_or_else(|e| fail(e));
        let constant = parsed.id.to_uppercase().replace('-', "_");
        writeln!(
            out,
            "pub(crate) const {constant}: Builtin = Builtin {{ id: {id:?}, name: {display:?}, executables: &{executables:?}, aliases: &{aliases:?}, home: {home}, hooks: Hooks::{hooks:?}, title_command: {title:?}, price_provider: {price:?}, model_efforts: &{model_efforts:?}, launch: {launch}, find: {find}, input: {input}, session: {session}, shared: {shared}, start_args: &{start:?}, resume_session: {resume}, resume_last: {last}, text: include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/agents/{name}\")) }};",
            id = parsed.id,
            aliases = parsed.aliases.unwrap_or_default(),
            home = option(parsed.home),
            title = parsed.title_command,
            price = parsed.price_provider,
            model_efforts = if parsed.effort_in_model {
                parsed.efforts.as_slice()
            } else {
                &[]
            },
            launch = launch(name, parsed.launch, &parsed.efforts, parsed.resume_session.as_deref())
                .unwrap_or_else(|e| fail(e)),
            find = find(parsed.find),
            input = input(parsed.input),
            session = session(parsed.session),
            shared = shared(parsed.shared),
            start = parsed.start_args.unwrap_or_default(),
            resume = option(parsed.resume_session),
            last = option(parsed.resume_last),
        )
        .unwrap();
        all.push(constant);
    }
    writeln!(
        out,
        "pub(crate) const ALL: &[Builtin] = &[{}];",
        all.join(", ")
    )
    .unwrap();
    let target = Path::new(&std::env::var("OUT_DIR").unwrap()).join("builtin.rs");
    std::fs::write(&target, out).unwrap_or_else(|error| panic!("{}: {error}", target.display()));
}

/// A file's `[launch]` as the constant `crate::Launch`, with what the rest
/// of the file says of a start: the efforts its option takes and the words
/// that resume a conversation, which every agent Hide starts has.
fn launch(
    name: &str,
    launch: Option<file::LaunchFile>,
    efforts: &[String],
    resume: Option<&[String]>,
) -> Result<String, String> {
    let Some(launch) = launch else {
        return Ok("None".to_owned());
    };
    let resume = match resume {
        Some([flag, session]) if session == "{session}" => [flag, session],
        _ => {
            return Err(format!(
                "{name}: an agent with [launch] resumes with `<flag> {{session}}`"
            ));
        }
    };
    let full_access = match launch.full_access.into_value() {
        Some(options) => {
            let options: Vec<String> = options.iter().map(|words| format!("&{words:?}")).collect();
            format!("FullAccess::Options(&[{}])", options.join(", "))
        }
        None => "FullAccess::NotAsked".to_owned(),
    };
    let quit = match launch.quit.into_value() {
        Some(quit) => format!(
            "Some(Quit {{ key: {:?}, again: {:?} }})",
            quit.key, quit.again
        ),
        None => "None".to_owned(),
    };
    Ok(format!(
        "Some(Launch {{ model: &{:?}, effort: &{:?}, efforts: &{:?}, full_access: {full_access}, prompt: &{:?}, prompt_file: {:?}, resume: &{resume:?}, fork: &{:?}, fork_typed: &{:?}, quit: {quit}, sleeps_without_session: {}, resume_reports_session: {}, brief_after_session: {}, turn_takes_brief: {}, prompt_hook_records: {}, one_paste: Systems::{:?} }})",
        launch.model,
        launch.effort,
        if launch.effort.is_empty() {
            &[]
        } else {
            efforts
        },
        launch.prompt,
        launch.prompt_file,
        launch.fork,
        launch.fork_typed,
        launch.sleeps_without_session,
        launch.resume_reports_session,
        launch.brief_after_session,
        launch.turn_takes_brief,
        launch.prompt_hook_records,
        launch.one_paste,
    ))
}

fn input(input: file::Input) -> String {
    let arrow = match input.arrow_after {
        Some(systems) => format!("Some(Systems::{systems:?})"),
        None => "None".to_owned(),
    };
    format!(
        "Input {{ focus_report: {}, arrow_after: {arrow} }}",
        input.focus_report
    )
}

fn find(find: Option<file::FindFile>) -> String {
    let Some(find) = find else {
        return "None".to_owned();
    };
    let view = match find.already_open {
        Some(view) => format!(
            "Some(AlreadyOpen {{ footer: {:?}, keys: &{:?} }})",
            view.footer, view.keys
        ),
        None => "None".to_owned(),
    };
    format!(
        "Some(Find {{ open: &{:?}, already_open: {view} }})",
        find.open
    )
}

fn session(session: Option<file::Session>) -> String {
    let Some(file::Session {
        jsonl,
        turns,
        tool_failures,
        native_proof,
        proof_reference,
        reports_path,
        waits_while_working,
        goal_command,
        wake_devices,
        background_ends,
        background_known,
        carries,
    }) = session
    else {
        return "None".to_owned();
    };
    let carries = carries.map_or_else(
        || "None".to_owned(),
        |carries| format!("Some(Carries::{carries:?})"),
    );
    format!(
        "Some(Session {{ jsonl: {jsonl}, turns: {turns}, tool_failures: {tool_failures}, native_proof: {native_proof}, proof_reference: ProofReference::{proof_reference:?}, reports_path: {reports_path}, waits_while_working: {waits_while_working}, goal_command: {goal_command}, wake_devices: {wake_devices}, background_ends: {background_ends}, background_known: {background_known}, carries: {carries} }})"
    )
}

fn shared(shared: Option<file::SharedFile>) -> String {
    match shared {
        Some(file::SharedFile { module }) => {
            format!("Some(Shared {{ module: {module:?} }})")
        }
        None => "None".to_owned(),
    }
}

fn option(words: Option<Vec<String>>) -> String {
    match words {
        Some(words) => format!("Some(&{words:?})"),
        None => "None".to_owned(),
    }
}
