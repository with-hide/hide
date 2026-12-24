//! A local node, started the way hided starts it
//! (`hide_node::terminal::holder::Holders::start_local`), driven over its
//! standard input by the pane holder's restart lane
//! (`scripts/holder-restart-check.py`) and its measurements
//! (`scripts/holder-perf.py`); docs/TESTING.md, The holder restart lane, and
//! docs/PERFORMANCE_TESTING.md, The pane holder's path.
//!
//! It is not a product program: it is built by those lanes only
//! (`test = false` in `Cargo.toml`), and it must be copied beside the built
//! `hide-holder`, where the node finds its holder as hided does, and on
//! Windows beside the pinned ConPTY runtime's `holder-conpty` folder
//! (`scripts/fetch-conpty.py --out`).
//!
//! ```text
//! holder_node node --home <dir> --state <dir>
//! holder_node echo <log>
//! ```
//!
//! `node` reads one JSON request a line and writes one JSON answer a line,
//! `{"ok": true, ...}` or `{"ok": false, "error": "..."}`, in order; `prompt`
//! types a prompt as the core's engine types one (`hide_node_link::prompt`).
//! `echo` is
//! a pane program for the
//! measurements: on a raw terminal it writes each byte it reads to `<log>`
//! and draws it on the first row (`echo.rs`). `rules` gives a pane an agent
//! definition's built-in screen rules and `facts` and `wait_screen` read
//! what its holder reported (`facts.rs`). `bot_start`, `bot_over`,
//! `bot_reply` and `bot_end` keep a Hide Bot at work beside the panes
//! (`bot.rs`).

#![allow(
    clippy::disallowed_macros,
    reason = "an example's job is printing to a terminal"
)]

mod bot;
mod echo;
mod facts;
mod perf;
mod screens;

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hide_holder_protocol::record;
use hide_holder_protocol::{Answer, Appearance, Rgb, Size, Theme};
use hide_kit::layout;
use hide_kit::panes::{StartRequest, Started};
use hide_node::terminal::engine_panes::{LocalPanes, PaneShell};
use hide_node::terminal::holder::{HolderFolders, Holders, LocalTerminals};
use hide_node::terminal::{OutputSink, ReportSink};
use hide_node_link::holders::{HolderKey, PaneHolders, PaneInput};
use hide_node_link::prompt::{PROMPT_SUBMIT_DELAY, prompt_text};
use hide_node_link::terminal::{GridSize, KeyTarget, ScreenInput, TerminalControl, TerminalNode};
use serde_json::{Value, json};

use crate::screens::{Reports, Screens};

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let code = match args.first().and_then(|word| word.to_str()) {
        Some("node") => match Options::parse(&args[1..]).and_then(|options| node(&options)) {
            Ok(()) => 0,
            Err(why) => {
                eprintln!("holder_node: {why}");
                1
            }
        },
        Some("echo") => match args.get(1) {
            Some(log) => echo::run(Path::new(log)),
            None => usage(),
        },
        _ => usage(),
    };
    std::process::exit(code);
}

fn usage() -> i32 {
    eprintln!("usage: holder_node node --home <dir> --state <dir>\n       holder_node echo <log>");
    2
}

struct Options {
    home: PathBuf,
    state: PathBuf,
}

impl Options {
    fn parse(args: &[OsString]) -> Result<Self, String> {
        let (mut home, mut state) = (None, None);
        let mut words = args.iter();
        while let Some(word) = words.next() {
            let value = words
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{} takes a value", word.to_string_lossy()))?;
            match word.to_str() {
                Some("--home") => home = Some(value),
                Some("--state") => state = Some(value),
                _ => return Err(format!("unknown option {}", word.to_string_lossy())),
            }
        }
        Ok(Self {
            home: home.ok_or("--home is required")?,
            state: state.ok_or("--state is required")?,
        })
    }
}

/// The node and what it handed its screen and its core.
pub struct Node {
    pub terminals: LocalTerminals,
    /// The holders as the core's engine reaches them, as hided's node hands
    /// them to its core (`LocalPanes::for_account`).
    panes: LocalPanes,
    pub screens: Arc<Screens>,
    pub reports: Arc<Reports>,
    pub facts: Arc<facts::Facts>,
    pub state: PathBuf,
    owner: hide_kit::panes::Owner,
    bots: bot::Bots,
}

impl Node {
    fn owner(&self) -> Result<&hide_kit::panes::Owner, String> {
        Ok(&self.owner)
    }
    fn holders(&self) -> Result<&Holders, String> {
        Ok(&self.terminals.holders)
    }
}

fn node(options: &Options) -> Result<(), String> {
    let screens = Arc::new(Screens::default());
    let reports = Arc::new(Reports::default());
    let terminals = Holders::start_local(
        HolderFolders {
            home: &options.home,
            state_dir: &options.state,
        },
        Arc::clone(&screens) as Arc<dyn OutputSink>,
        Arc::clone(&reports) as Arc<dyn ReportSink>,
    )?;
    let facts = facts::Facts::new();
    let holders = &terminals.holders;
    let owner = holders.acquire(Duration::from_secs(5))?;
    let recovered = holders.recover(&owner, &terminals.service);
    if !recovered.complete {
        return Err("the node could not complete its pane record scan".to_owned());
    }
    holders.prune_folders();
    let told = Arc::clone(&facts);
    holders.watch_facts(Arc::new(move |pane: &str, pane_facts: &_| {
        told.told(pane, pane_facts);
    }));
    let panes = LocalPanes::new(
        Arc::clone(&terminals.holders),
        Arc::clone(&terminals.service),
        PaneShell::Fixed(Vec::new()),
    );
    let node = Node {
        terminals,
        panes,
        screens,
        reports,
        facts,
        state: options.state.clone(),
        owner,
        bots: bot::Bots::open(options)?,
    };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    writeln!(
        stdout,
        "{}",
        json!({"ok": true, "ready": std::process::id()})
    )
    .map_err(|error| error.to_string())?;
    stdout.flush().map_err(|error| error.to_string())?;
    for line in stdin.lock().lines() {
        let line = line.map_err(|error| error.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(request) => match answer(&node, &request) {
                Ok(Some(mut value)) => {
                    value["ok"] = json!(true);
                    value
                }
                Ok(None) => break,
                Err(why) => json!({"ok": false, "error": why}),
            },
            Err(error) => json!({"ok": false, "error": format!("not JSON: {error}")}),
        };
        writeln!(stdout, "{answer}").map_err(|error| error.to_string())?;
        stdout.flush().map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn text(request: &Value, key: &str) -> Result<String, String> {
    request[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("`{key}` is required"))
}

pub fn number(request: &Value, key: &str, fallback: u64) -> u64 {
    request[key].as_u64().unwrap_or(fallback)
}

pub fn wait_limit(request: &Value) -> Duration {
    Duration::from_millis(number(request, "timeout_ms", 30_000))
}

/// The colors the node draws its panes with; the measurements and the lane
/// use one theme so the panes' color answers are alike on both paths.
pub fn theme() -> Theme {
    Theme {
        foreground: Some(Rgb {
            r: 0xd0,
            g: 0xd0,
            b: 0xd0,
        }),
        background: Some(Rgb {
            r: 0x10,
            g: 0x10,
            b: 0x10,
        }),
        cursor: None,
        palette: Vec::new(),
        appearance: Appearance::Dark,
    }
}

/// The answer to one request; `None` ends the node.
fn answer(node: &Node, request: &Value) -> Result<Option<Value>, String> {
    let op = text(request, "op")?;
    let value = match op.as_str() {
        "quit" => return Ok(None),
        "start" => start(node, request)?,
        "key" => {
            let pane = text(request, "pane")?;
            let bytes = unhex(&text(request, "hex")?)?;
            node.terminals
                .service
                .type_into(KeyTarget::Pane(pane), ScreenInput::Keys(bytes), 0);
            json!({})
        }
        "prompt" => {
            // As the core's engine types a prompt (`Engine::prompt_agent`):
            // the text as one paste, which the holder brackets where the
            // program asked for bracketed paste, with what goes with it for
            // the agent's `kind`, then Enter once the prompt's gap has
            // passed, one submission whose gap the holder keeps.
            let pane = text(request, "pane")?;
            let body = PaneInput::Paste(text(request, "text")?.into_bytes());
            node.panes
                .letter(
                    &pane,
                    prompt_text(&text(request, "kind")?, cfg!(windows), body),
                    PaneInput::Keys(vec![HolderKey::Enter]),
                    PROMPT_SUBMIT_DELAY,
                )
                .map_err(|error| format!("the prompt was refused: {error}"))?;
            json!({})
        }
        "release" => {
            let pane = text(request, "pane")?;
            node.terminals.service.control(TerminalControl::Release {
                pane,
                message: "released by the measurement".to_owned(),
            });
            json!({})
        }
        "attach" => {
            let pane = text(request, "pane")?;
            // With its size: an attach without one waits for a resize.
            node.terminals.service.control(TerminalControl::Attach {
                pane,
                size: Some(grid(request)),
                manual: true,
            });
            json!({})
        }
        "read" => {
            let pane = text(request, "pane")?;
            let lines = u16::try_from(number(request, "lines", 200)).unwrap_or(u16::MAX);
            match node.holders()?.read(&pane, lines) {
                Ok(Answer::Text { text, truncated }) => {
                    json!({"text": text, "truncated": truncated})
                }
                Ok(other) => return Err(format!("a read answered {other:?}")),
                Err(error) => return Err(format!("the read failed: {error}")),
            }
        }
        "wait_text" => wait_text(node, request)?,
        "record" => {
            let pane = text(request, "pane")?;
            let found = record::read(&layout::pane_record(&node.state, &pane))
                .map_err(|why| why.to_string())?
                .ok_or_else(|| format!("pane {pane} has no record"))?;
            json!({"record": found})
        }
        "tree" => tree(node, request)?,
        "frames" => {
            let pane = text(request, "pane")?;
            node.screens.summary(&pane)
        }
        "wait_full" => {
            let pane = text(request, "pane")?;
            let since = usize::try_from(number(request, "since", 0)).unwrap_or(usize::MAX);
            let (index, bytes) = node
                .screens
                .wait_full(&pane, since, wait_limit(request))
                .ok_or_else(|| format!("pane {pane} drew no full frame from frame {since} on"))?;
            json!({"index": index, "hex": hex(&bytes), "count": node.screens.count(&pane)})
        }
        "wait_more" => {
            let pane = text(request, "pane")?;
            let count = usize::try_from(number(request, "count", 0)).unwrap_or(usize::MAX);
            json!({"count": node.screens.wait_more(&pane, count, wait_limit(request))})
        }
        "wait_quiet" => {
            let pane = text(request, "pane")?;
            let quiet = Duration::from_millis(number(request, "quiet_ms", 500));
            json!({"quiet": node.screens.wait_quiet(&pane, quiet, wait_limit(request))})
        }
        "redraw" => {
            let pane = text(request, "pane")?;
            node.terminals.service.redraw(&pane);
            json!({})
        }
        "states" => {
            let pane = text(request, "pane")?;
            json!({"states": node.reports.states(&pane)})
        }
        "rules" => {
            let pane = text(request, "pane")?;
            let rules = facts::rules(&text(request, "agent")?)?;
            node.holders()?
                .set_rules(&pane, Some(rules))
                .map_err(|why| format!("the rules were not given: {why}"))?;
            json!({})
        }
        "facts" => node.facts.summary(&text(request, "pane")?),
        "wait_screen" => {
            let pane = text(request, "pane")?;
            let state = text(request, "state")?;
            json!({"read": node.facts.wait_screen(&pane, &state, wait_limit(request))})
        }
        "terminate" => {
            let pane = text(request, "pane")?;
            let ended = node
                .holders()?
                .terminate(node.owner()?, &node.terminals.service, &pane)
                .map_err(|why| format!("{why:?}"))?;
            json!({"record": ended})
        }
        bot if bot.starts_with("bot_") => node.bots.answer(bot, request)?,
        _ => perf::answer(node, &op, request)?,
    };
    Ok(Some(value))
}

fn start(node: &Node, request: &Value) -> Result<Value, String> {
    let pane = text(request, "pane")?;
    let program: Vec<OsString> = request["program"]
        .as_array()
        .ok_or("`program` is required")?
        .iter()
        .map(|word| {
            word.as_str()
                .map(OsString::from)
                .ok_or("`program` takes strings")
        })
        .collect::<Result<_, _>>()?;
    let env: Vec<(OsString, OsString)> = request["env"]
        .as_object()
        .map(|vars| {
            vars.iter()
                .filter_map(|(key, value)| {
                    value
                        .as_str()
                        .map(|value| (OsString::from(key), OsString::from(value)))
                })
                .collect()
        })
        .unwrap_or_default();
    let size = Size {
        rows: u16::try_from(number(request, "rows", 40)).map_err(|_| "rows is too large")?,
        cols: u16::try_from(number(request, "cols", 120)).map_err(|_| "cols is too large")?,
    };
    let start = StartRequest {
        pane: pane.clone(),
        program,
        cwd: PathBuf::from(text(request, "cwd")?),
        env,
        size,
        theme: theme(),
    };
    let started = node
        .holders()?
        .start(node.owner()?, &node.terminals.service, &start)
        .map_err(|refused| format!("{pane} did not start: {refused}"))?;
    let (kind, found) = match started {
        Started::Started(found) => ("started", found),
        Started::Existing(found) => ("existing", found),
    };
    Ok(json!({"started": kind, "record": found}))
}

/// Polls the pane's read, a connection of its own, until its text holds
/// `text`. A poll only looks.
fn wait_text(node: &Node, request: &Value) -> Result<Value, String> {
    let pane = text(request, "pane")?;
    let wanted = text(request, "text")?;
    let absent = request["absent"].as_str().map(str::to_owned);
    let lines = u16::try_from(number(request, "lines", 200)).unwrap_or(u16::MAX);
    let every = Duration::from_millis(number(request, "every_ms", 100));
    let deadline = Instant::now() + wait_limit(request);
    let mut last = String::new();
    loop {
        if let Ok(Answer::Text { text, .. }) = node.holders()?.read(&pane, lines) {
            let found = text.lines().any(|line| {
                line.contains(&wanted)
                    && absent.as_ref().is_none_or(|absent| !line.contains(absent))
            });
            if found {
                return Ok(json!({"text": text}));
            }
            last = text;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "pane {pane} never showed {wanted:?}; it shows:\n{last}"
            ));
        }
        std::thread::park_timeout(every);
    }
}

/// The pane's program and every process under it, each with its start
/// time and name, from one look at the process table.
fn tree(node: &Node, request: &Value) -> Result<Value, String> {
    let pane = text(request, "pane")?;
    let found = record::read(&layout::pane_record(&node.state, &pane))
        .map_err(|why| why.to_string())?
        .ok_or_else(|| format!("pane {pane} has no record"))?;
    let program = found.program.ok_or("the pane's program has not started")?;
    let mut members = vec![program.pid];
    members.extend(
        hide_platform::process::descendants(program.pid).map_err(|error| error.to_string())?,
    );
    let processes: Vec<Value> = members
        .into_iter()
        .filter_map(|pid| {
            let started = hide_platform::process::start_time(pid).ok()?;
            let name = hide_platform::process::name_of(pid).unwrap_or_default();
            let parent = hide_platform::process::parent_of(pid).ok();
            Some(json!({"pid": pid, "started": started, "name": name, "parent": parent}))
        })
        .collect();
    Ok(json!({"holder": found.holder, "program": program, "processes": processes}))
}

pub fn grid(request: &Value) -> GridSize {
    GridSize {
        rows: u16::try_from(number(request, "rows", 40)).unwrap_or(40),
        cols: u16::try_from(number(request, "cols", 120)).unwrap_or(120),
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err("hex of odd length".to_owned());
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).map_err(|error| error.to_string()))
        .collect()
}
