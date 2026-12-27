//! The commands an agent uses instead of the engine's own (PRD engine-bundle-1
//! D-5, D-13): `hide pane read`, `hide agent read`, `hide pane send`,
//! `hide pane open --beside` and `hide checkout purpose`.
//!
//! The daemon admits the caller through its pane proof, the runtime resolves
//! the pane and the engine under its lock (`Runtime::prepare_pane_command`),
//! and [`Prepared::run`] makes the engine calls on the caller's task, off the
//! lock. They reach every pane of the machine they name, as the engine's commands
//! did; a bare pane id is a pane of the caller's own machine.
//!
//! A guest's pane on this machine (`guest:<device id>:pane:<id>`, PRD
//! device-connect-iroh D-77 (5)) is no pane of any engine the core has: a
//! send types its text and Enter into it through the guest's tap, as this
//! machine's screen does, and everything that would read the pane (a read,
//! a named key, a paste) is refused with its reason.

use std::thread;
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::delivery::composer;
use crate::engine::keys::PaneKey;
use crate::engine::{Engine, EngineError, PaneText, SharedEngine, Wait};
use crate::schema::answer_schema;

/// How many of a pane's last lines a read prints when it names none.
pub const DEFAULT_LINES: u32 = 120;
/// The most lines one read prints.
pub const LINES_LIMIT: u32 = 2_000;
/// The most text one `hide pane send` types: a letter's body limit.
pub const TEXT_LIMIT: usize = crate::delivery::BODY_LIMIT;
/// The most keys one `hide pane send` presses: enough to walk any menu an
/// agent draws, few enough that a wrong loop cannot flood a pane.
pub const KEYS_LIMIT: usize = 32;
/// The most characters a checkout's purpose takes.
pub const PURPOSE_CHARS: usize = 40;
/// The longest command `hide pane open` types: under the fewest bytes of an
/// unfinished line a supported terminal keeps before the shell reads it
/// (macOS's 1,024), so the line reaches the shell whole with its Enter.
pub const COMMAND_LIMIT: usize = 1_000;

/// How long one engine call of these commands waits.
const CALL_WAIT: Duration = Duration::from_secs(5);
/// How long the combined plain and styled read may wait. On expiry the
/// command asks for plain text alone, with the rest of its normal exchange.
const READ_WITH_SCREEN_WAIT: Duration = Duration::from_secs(1);
/// How long another machine's core has to answer a read asked of it.
const CORE_WAIT: Duration = Duration::from_secs(15);
/// How long a pane `hide pane open` made gets for its shell to take the
/// command: the shell alone holding the terminal, as an agent start waits.
const SHELL_WAIT: Duration = Duration::from_secs(10);
const SHELL_POLL: Duration = Duration::from_millis(100);

/// One command, as the CLI sends it to the daemon.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaneCommand {
    /// `hide pane read <pane> [--lines N]`.
    Read { pane: String, lines: u32 },
    /// `hide pane read <pane> --source visible --format ansi`: the whole
    /// visible screen, retaining its physical rows and styling.
    ReadScreen { pane: String },
    /// `hide agent read <agent> [--lines N]`: the agent by its name,
    /// registration id or pane, as a letter's target is named.
    AgentRead { agent: String, lines: u32 },
    /// `hide pane send <pane> [<text>] [--key <name>]... [--enter]
    /// [--paste]`: the text, then the keys in order, then Enter.
    Send {
        pane: String,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        keys: Vec<PaneKey>,
        enter: bool,
        /// The text goes in as one paste, line breaks and all, where the
        /// pane's agent is known to take one (`Runtime::prepare_pane_command`).
        #[serde(default)]
        paste: bool,
    },
    /// `hide pane open --beside [--focus] -- <command>`: the words after
    /// `--`, joined by spaces into the line the new pane's shell runs.
    Open { command: String, focus: bool },
    /// `hide checkout purpose <text>`: an empty text clears the purpose.
    Purpose {
        text: String,
        /// The root of the Git checkout the command ran in, spelled as its
        /// machine spells paths; none outside one, or from an older CLI,
        /// names the caller's own checkout.
        #[serde(default)]
        checkout: Option<String>,
    },
}

impl PaneCommand {
    /// The command's own limits (D-13), checked by the CLI before it asks
    /// the daemon and by the daemon again: the refusal's code.
    pub fn check(&self) -> Result<(), &'static str> {
        let key = |value: &str| crate::delivery::valid_key(value) && !value.starts_with('-');
        let lines = |lines: u32| {
            if (1..=LINES_LIMIT).contains(&lines) {
                Ok(())
            } else {
                Err("lines_out_of_range")
            }
        };
        match self {
            Self::ReadScreen { pane } => {
                if key(pane) {
                    Ok(())
                } else {
                    Err("pane_unavailable")
                }
            }
            Self::Read { pane, lines: count } => {
                if !key(pane) {
                    return Err("pane_unavailable");
                }
                lines(*count)
            }
            Self::AgentRead {
                agent,
                lines: count,
            } => {
                if !key(agent) {
                    return Err("agent_unavailable");
                }
                lines(*count)
            }
            Self::Send {
                pane,
                text,
                keys,
                enter,
                paste,
            } => {
                if !key(pane) {
                    return Err("pane_unavailable");
                }
                match text {
                    Some(text) => {
                        if text.is_empty() {
                            return Err("text_empty");
                        }
                        if text.len() > TEXT_LIMIT {
                            return Err("text_too_long");
                        }
                        // A control byte would act as a key the caller did
                        // not name: an Escape could end a paste early and a
                        // line break submit part of the text. Only a paste
                        // carries line breaks and tabs.
                        let kept = |c: char| *paste && matches!(c, '\n' | '\r' | '\t');
                        if text.chars().any(|c| c.is_control() && !kept(c)) {
                            return Err("text_invalid");
                        }
                    }
                    None if *paste => return Err("text_empty"),
                    None if keys.is_empty() && !enter => return Err("nothing_to_send"),
                    None => {}
                }
                if keys.len() > KEYS_LIMIT {
                    return Err("too_many_keys");
                }
                Ok(())
            }
            Self::Open { command, .. } => {
                if command.trim().is_empty() || command.chars().any(char::is_control) {
                    return Err("command_invalid");
                }
                if command.len() > COMMAND_LIMIT {
                    return Err("command_too_long");
                }
                Ok(())
            }
            Self::Purpose { text, .. } => {
                let text = text.trim();
                if text.chars().any(char::is_control) {
                    return Err("purpose_invalid");
                }
                if text.chars().count() > PURPOSE_CHARS {
                    return Err("purpose_too_long");
                }
                Ok(())
            }
        }
    }

    /// Whether the command fits its limits: what the daemon admits.
    pub fn valid(&self) -> bool {
        self.check().is_ok()
    }
}

/// What the caller does about each refusal these commands give; `None` for
/// the ones every pane-bound command gives, which the daemon words.
pub fn next_action(code: &str) -> Option<&'static str> {
    Some(match code {
        "lines_out_of_range" => "Pass --lines from 1 to 2000",
        "text_empty" => "Pass the text to type",
        "nothing_to_send" => "Pass text, one or more --key <name>, or --enter",
        "text_invalid" => {
            "Pass one line of text without control characters; for several lines add --paste, and press keys with --key"
        }
        "too_many_keys" => {
            "Press at most 32 keys at a time; split them into several hide pane send calls"
        }
        "paste_unsupported" => {
            "This pane's program is not known to take a paste as one; send one line at a time, with --key enter between lines only if each line should be submitted"
        }
        "pane_mission_stopped" => {
            "The operator stopped this agent's mission, so nothing is typed into it until the mission goes on; send it a letter with hide letter send, which it gets then"
        }
        "pane_asleep" => {
            "The agent in that pane is asleep or waking; send it a letter with hide letter send instead"
        }
        "composer_not_empty" => {
            "Someone typed into the agent's input box and its text may be a person's draft; nothing was sent. Read the pane with hide pane read, and send again once the box is empty or submitted"
        }
        "operator_typing" => {
            "Someone typed into the pane while the send was writing, so it stopped; sent says what landed. Read the pane with hide pane read before sending again"
        }
        "keys_not_sent" => {
            "The text was typed but the keys were not pressed; read the pane with hide pane read before sending again"
        }
        "send_unconfirmed" => {
            "The send was made but its answer was lost, so part or all of it may have landed; read the pane with hide pane read before sending again"
        }
        "text_too_long" => {
            "Send at most 16 KiB at a time; split the text into several hide pane send calls"
        }
        "command_invalid" => "Pass the command after --, on one line",
        "command_too_long" => {
            "Put a command longer than 1000 bytes in a script and open the script"
        }
        "purpose_invalid" => "Write the purpose as one line of text",
        "purpose_too_long" => "Write the purpose in 40 characters or fewer",
        "pane_unavailable" => {
            "Run hide ps for the panes there are and their ids; a bare id such as w1:p2 names a pane of your own machine, a pane this machine runs on another is remote:<device id>:pane:<id>, one another machine's own Hide keeps is core:<device id>:pane:<id>, and another machine's work running on this one is guest:<device id>:pane:<id> (hide device list shows the device ids and the guest panes)"
        }
        crate::access::MACHINE_NOT_PERMITTED => crate::access::MACHINE_NOT_PERMITTED_NEXT,
        "guest_pane_read" => {
            "This pane is another machine's work running here: this machine draws it in the Hide window but keeps no text of it. Read it on the machine it belongs to"
        }
        "guest_pane_keys" => {
            "This pane is another machine's work running here: it takes text and --enter from this machine; a named key is encoded by the pane's own machine, so press it there or in the Hide window"
        }
        "agent_unavailable" => {
            "Run hide ps for the agents there are, their names and panes; an agent of another machine is named by its registration id from hide agent list, a pane that is no registered agent by the address hide ps prints, remote:<device id>:pane:<id> or core:<device id>:pane:<id>"
        }
        "target_ambiguous" => {
            "Name the agent by its registration id or its pane, both shown by hide ps"
        }
        "pane_required" => "Run the command in a pane of Hide",
        crate::access::DESK_NOT_OWN_PANE => crate::access::DESK_NOT_OWN_PANE_NEXT,
        crate::access::DESK_OPERATOR_STEP => crate::access::DESK_OPERATOR_STEP_NEXT,
        crate::access::DESK_NO_PROMPT => crate::access::DESK_NO_PROMPT_NEXT,
        "caller_context_changed" => "Run hide checkout show and retry from the checkout you are in",
        "purpose_no_workspace" => "Open the checkout in Hide and retry",
        "purpose_checkout_unlisted" => {
            "Hide lists this folder in no checkout of your pane's project yet; retry once its row shows in the sidebar, or run the command from a pane opened in it"
        }
        "pane_open_unconfirmed" => {
            "Run hide ps to see whether the pane opened before you open another"
        }
        "pane_too_narrow" => {
            "Your pane is too narrow to split: each side would be under the narrowest pane an agent's input box reads in, so nothing was opened; ask the operator to widen it, or run the command in a pane of its own"
        }
        "pane_unmeasured" => {
            "The panes of your tab are not drawn yet, so nothing was opened; run the same command again in a moment"
        }
        "pane_tab_busy" => {
            "Your tab is still busy with the splits and moves ahead of this one, so nothing was opened; run the same command again in a moment"
        }
        "shell_not_ready" => {
            "The pane opened but its shell did not take the command; type it with hide pane send <pane> <command> --enter"
        }
        "engine_unavailable" | "purpose_unavailable" => {
            "Retry; the reason is in Hide's diagnostic log"
        }
        _ => return None,
    })
}

/// `hide pane read` and `hide agent read`: text in the requested form.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PaneRead {
    /// The pane read, as the caller uses it: a pane of the caller's own
    /// machine bare, as `hide ps` lists it there (`w1:p2`), one this core
    /// runs on another machine as `remote:<device>:pane:<id>`, and one
    /// another machine's own core keeps as `core:<device>:pane:<id>`.
    pub pane: String,
    pub text: String,
    /// Whether the engine cut the answer short.
    pub truncated: bool,
    /// Who put what the agent's input box shows there, read from the pane's
    /// visible screen by the agent's composer declaration; absent for a pane
    /// that runs no agent Hide observes (`docs/delivery/pane-commands.md`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<PaneInput>,
}

/// What an agent's input box shows and who put it there. `text` keeps the
/// same words wherever the box shows them; only this says whose they are.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PaneInput {
    pub author: InputAuthor,
    /// What the box shows, its lines joined by newlines; null for an empty
    /// box and for one Hide did not find.
    pub text: Option<String>,
}

/// Who put the input box's text there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InputAuthor {
    /// Nothing, or only a hint the agent always draws there.
    Empty,
    /// The agent's own guess at the next prompt, drawn in the pen its
    /// definition names for one: nobody typed it, and it is no one's words.
    Suggestion,
    /// Typed or pasted into the box and not sent, by whoever typed into the
    /// pane: the operator, Hide or another agent.
    Typed,
    /// Hide cannot tell who put it there: the agent draws its guesses in a
    /// pen typed text can take, or the box was not found or read.
    Unknown,
}

impl From<hide_agent_adapter::composer::Input> for PaneInput {
    fn from(input: hide_agent_adapter::composer::Input) -> Self {
        use hide_agent_adapter::composer::Input;
        let (author, text) = match input {
            Input::Empty => (InputAuthor::Empty, None),
            Input::Suggestion(text) => (InputAuthor::Suggestion, Some(text)),
            Input::Typed(text) => (InputAuthor::Typed, Some(text)),
            Input::Unknown(text) => (InputAuthor::Unknown, text),
        };
        Self { author, text }
    }
}

/// `hide pane send`: the pane typed into and what reached it. Each field
/// says what the pane took, never what the program in the pane did with it:
/// `enter_sent` is an Enter written, not a prompt accepted.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PaneSent {
    pub pane: String,
    pub text_sent: bool,
    /// The keys pressed, in order, by the names `--key` takes.
    pub keys_sent: Vec<PaneKey>,
    pub enter_sent: bool,
}

/// `hide pane open`: the pane made beside the caller's, and whether it took
/// the keyboard focus.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PaneOpened {
    pub pane: String,
    pub focused: bool,
}

/// `hide checkout purpose`: the purpose the checkout now shows.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PurposeSet {
    /// The folder of the checkout that shows it.
    pub checkout: String,
    /// The purpose, empty once cleared.
    pub purpose: String,
}

/// The answer schemas of these commands, by the name the CLI contract gives
/// each.
pub fn answer_schemas() -> Vec<(&'static str, Value)> {
    vec![
        ("pane_read", answer_schema::<PaneRead>()),
        ("pane_sent", answer_schema::<PaneSent>()),
        ("pane_opened", answer_schema::<PaneOpened>()),
        ("purpose_set", answer_schema::<PurposeSet>()),
    ]
}

/// What the runtime resolved for one command: the engine of the machine it
/// acts on and the engine's own pane or workspace ids.
pub(crate) enum Step {
    ReadScreen {
        pane: String,
        raw: String,
    },
    Read {
        pane: String,
        raw: String,
        lines: u32,
    },
    Send {
        pane: String,
        raw: String,
        text: Option<String>,
        keys: Vec<PaneKey>,
        enter: bool,
        paste: bool,
    },
    /// A send into a guest's pane of this machine: its text and Enter, to
    /// the guest's node through the routes this machine's screens type by.
    GuestSend {
        pane: String,
        terminals: std::sync::Arc<dyn hide_node_link::terminal::TerminalRoutes>,
        text: Option<String>,
        enter: bool,
        /// The kind of the agent the guest's core told runs in the pane,
        /// whose prompt the text and Enter are typed as.
        agent: Option<String>,
    },
    /// A read or a send another machine's core answers
    /// (`Runtime::core_pane_forward`).
    Core(Box<crate::core_calls::Forward>),
    Open {
        /// The caller's pane as the core names it, whose tab's line the
        /// split waits its turn in (`runtime::BesideTurn`).
        pane: String,
        caller: String,
        cwd: String,
        command: String,
        focus: bool,
    },
    /// The checkout row's Set purpose write (`worktree_control::write_purpose`)
    /// for the checkout at `path`: with this machine's node for its Git, or
    /// none for a device checkout, which keeps its purpose in the engine only.
    Purpose {
        request: crate::worktree_control::PurposeTaskRequest,
        path: String,
        git: Option<std::sync::Arc<dyn crate::node_access::NodeLink>>,
        remote_target_id: Option<String>,
    },
}

/// A command the runtime admitted, run off its lock.
pub struct Prepared {
    /// The engine of the machine the command acts on; none for a guest's
    /// pane, which no engine of this core runs.
    pub(crate) engine: Option<SharedEngine>,
    pub(crate) step: Step,
    /// The pane a send types into as the core names it: noted as input
    /// routed to it only once a write was taken, since a failed or unknown
    /// write must not count as the answer that allows typed input again
    /// (`delivery::typed`), and the key of its input gate and person check.
    pub(crate) noted: Option<String>,
    /// The caller's pane, for the send's log record.
    pub(crate) caller: String,
    /// Admits a send's write to its pane (`input_gate`).
    pub(crate) gate: Option<std::sync::Arc<crate::input_gate::PaneInputGate>>,
    /// The kind of agent in the pane, whose composer a send reads for a
    /// person's draft right before the write and a read judges for who put
    /// its text there; none for a pane with no agent.
    pub(crate) agent_kind: Option<String>,
    pub(crate) runtime: std::sync::Weak<std::sync::Mutex<crate::runtime::Runtime>>,
    /// The prompt a Hide Bot thread's agent answers with this send: the
    /// keys go only while its session still shows it, and a send that
    /// landed leaves its line in the thread (PRD Hide Bot 2 B17).
    pub(crate) thread_answer: Option<ThreadAnswer>,
}

/// The prompt a Hide Bot thread's agent answers with a send, as the
/// session's row showed it when the send was admitted: the thread, the
/// registration of its work the pane runs (none while that session is still
/// starting), the pane as the core names it, and the session and the state
/// change that prompt stands on. Right before each write the row must still
/// show that same prompt of that same session, so a key never answers a
/// prompt that moved on, or another one that took its place, while the send
/// waited for its turn, its permit or the composer read (review round 2, S4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ThreadAnswer {
    pub thread: u64,
    pub agent_id: Option<String>,
    pub pane: String,
    pub session: Option<String>,
    pub state_change: Option<u64>,
    pub changed_at_ms: Option<u64>,
    pub asked: Option<String>,
}

impl ThreadAnswer {
    /// Whether the prompt it answers still stands in the core that admitted
    /// it, judged under that core's lock for this check alone.
    fn still(
        &self,
        runtime: &std::sync::Weak<std::sync::Mutex<crate::runtime::Runtime>>,
    ) -> Result<(), &'static str> {
        let runtime = runtime.upgrade().ok_or(crate::access::DESK_NO_PROMPT)?;
        let runtime = runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        runtime.desk_thread_answer_still(self)
    }
}

/// A Hide Bot thread's line for a send that answered one of its sessions'
/// prompts (PRD Hide Bot 2 B17): `sent`, the text and then each key by its
/// name, as a reader older than `answer` draws it; what the send did; and the
/// text it typed. Which choice keys picked is never named: nothing the core
/// holds establishes the row they landed on (operator 2026-12-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AnsweredLine {
    pub sent: String,
    pub answer: crate::model::DeskAnswered,
    pub words: Option<String>,
}

/// The line a send of `text`, `keys` and then Enter when `enter` leaves:
/// typed text as typed, else what its first key that answers did, refused
/// for Esc or Ctrl-C and picked for Enter. `None` for keys that answer
/// nothing, such as ones that only move the highlight.
fn answered_line(text: Option<&str>, keys: &[PaneKey], enter: bool) -> Option<AnsweredLine> {
    use crate::model::DeskAnswered;
    let text = text.filter(|text| !text.is_empty());
    let pressed: Vec<PaneKey> = keys
        .iter()
        .copied()
        .chain(enter.then_some(PaneKey::Enter))
        .collect();
    let sent = text
        .map(str::to_owned)
        .into_iter()
        .chain(pressed.iter().map(|key| format!("[{}]", key.name())))
        .collect::<Vec<_>>()
        .join(" ");
    let answer = match text {
        Some(_) => DeskAnswered::Typed,
        None => match pressed
            .iter()
            .find(|key| matches!(key, PaneKey::Enter | PaneKey::Esc | PaneKey::CtrlC))?
        {
            PaneKey::Esc | PaneKey::CtrlC => DeskAnswered::Refused,
            _ => DeskAnswered::Chose,
        },
    };
    Some(AnsweredLine {
        sent,
        answer,
        words: text.map(str::to_owned),
    })
}

impl Prepared {
    /// Makes the command's engine calls on the caller's task: the answer,
    /// or the refusal's code.
    pub fn run(self) -> Result<Value, String> {
        let Prepared {
            engine,
            step,
            noted,
            caller,
            gate,
            agent_kind,
            runtime,
            thread_answer,
        } = self;
        let step = match step {
            Step::GuestSend {
                pane,
                terminals,
                text,
                enter,
                agent,
            } => {
                let still = || match &thread_answer {
                    Some(answer) => answer.still(&runtime),
                    None => Ok(()),
                };
                return send_to_guest(
                    terminals.as_ref(),
                    &caller,
                    pane,
                    text,
                    enter,
                    agent.as_deref(),
                    still,
                );
            }
            // A Hide Bot thread may read another core's pane, never type into
            // one: `prepare_pane_command` already refuses non-owned sends with
            // `desk_thread_send_target` and sets `thread_answer` to `None` on
            // `Step::Core`.
            Step::Core(_) if thread_answer.is_some() => {
                return Err(crate::access::DESK_NOT_OWN_PANE.into());
            }
            Step::Core(forward) => return forward.run(CORE_WAIT),
            step => step,
        };
        let engine = engine.ok_or_else(|| "engine_unavailable".to_owned())?;
        let engine = engine.as_ref();
        let wait = Wait::Each(CALL_WAIT);
        let value = match step {
            Step::GuestSend { .. } | Step::Core(_) => unreachable!("answered above"),
            Step::ReadScreen { pane, raw } => {
                let read = engine
                    .read_screen(wait, &raw)
                    .map_err(|error| failed("read_screen", &raw, &error, "pane_unavailable"))?;
                let input = agent_kind.as_deref().map(|kind| {
                    let input = match composer::declaration(kind) {
                        None => composer::unread(&raw, kind, "kind_undeclared"),
                        Some(_) if read.truncated => composer::unread(&raw, kind, "read_truncated"),
                        Some(declaration) => {
                            composer::input_on(&declaration, &read.text, &raw, kind)
                        }
                    };
                    input.into()
                });
                serde_json::to_value(PaneRead {
                    pane,
                    text: read.text,
                    truncated: read.truncated,
                    input,
                })
            }
            Step::Read { pane, raw, lines } => {
                let (read, input) = read_recent(engine, wait, &raw, lines, agent_kind.as_deref())?;
                serde_json::to_value(PaneRead {
                    pane,
                    text: read.text,
                    truncated: read.truncated,
                    input,
                })
            }
            Step::Send {
                pane,
                raw,
                text,
                keys,
                enter,
                paste,
            } => {
                let send = Send {
                    engine,
                    wait,
                    raw: &raw,
                    noted: noted.as_deref(),
                    gate: gate.as_ref(),
                    agent_kind: agent_kind.as_deref(),
                    runtime: &runtime,
                    answer: thread_answer.as_ref(),
                };
                let outcome = send.run(text.as_deref(), &keys, enter, paste);
                let landed = match &outcome {
                    Ok(landed) | Err((_, landed)) => *landed,
                };
                crate::diagnostic!(
                    json!({"component":"pane_command","kind":"pane_command.sent",
                    "caller":caller,"pane_id":noted.as_deref().unwrap_or(&raw),
                    "text_bytes":text.as_ref().map_or(0, String::len),"keys":keys.len(),
                    "enter":enter,"paste":paste,
                    "outcome":outcome.as_ref().err().map_or("sent", |(code, _)| code.as_str()),
                    "text_landed":landed.text,"keys_landed":landed.keys})
                );
                let line = answered_line(text.as_deref(), &keys, enter);
                let sent = PaneSent {
                    pane,
                    text_sent: landed.text,
                    keys_sent: if landed.keys { keys } else { Vec::new() },
                    enter_sent: landed.keys && enter,
                };
                if outcome.is_ok()
                    && let (Some(answer), Some(line), Some(pane), Some(runtime)) =
                        (thread_answer, line, noted.as_deref(), runtime.upgrade())
                {
                    let mut runtime = runtime
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    runtime.desk_answered_line(
                        answer.thread,
                        answer.agent_id.as_deref(),
                        pane,
                        line,
                    );
                }
                match outcome {
                    Ok(_) => serde_json::to_value(sent),
                    // What landed of a send that stopped partway is a field
                    // of its refusal, never a guess for the caller to make.
                    Err((code, _)) if PARTIAL.contains(&code.as_str()) => {
                        return Err(crate::coordination::refusal(
                            &code,
                            &json!({"text_sent":sent.text_sent,"keys_sent":sent.keys_sent,
                                "enter_sent":sent.enter_sent})
                            .to_string(),
                        ));
                    }
                    Err((code, _)) => return Err(code),
                }
            }
            Step::Open {
                pane,
                caller,
                cwd,
                command,
                focus,
            } => {
                let turn = crate::runtime::BesideTurn::take(&runtime, &pane)
                    .map_err(|refusal| refusal.code("pane_"))?;
                turn.confirm().map_err(|refusal| refusal.code("pane_"))?;
                let raw = engine
                    .split_beside(wait, &caller, Some(&cwd), Default::default())
                    .map_err(|error| {
                        let unknown = if error.reply_unknown() {
                            "pane_open_unconfirmed"
                        } else {
                            "pane_unavailable"
                        };
                        failed("open", &caller, &error, unknown)
                    })?;
                // Drawn and holding the tab's line until the engine's layout
                // lists it, in the step that lets the turn go.
                turn.finish(Some((pane.as_str(), raw.as_str())));
                crate::diagnostic!(
                    json!({"component":"pane_command","kind":"pane_command.opened",
                    "pane_id":caller,"created":raw,"focus":focus})
                );
                wait_for_shell(engine, &raw)?;
                engine
                    .submit_text(wait, &raw, &command)
                    .map_err(|error| failed("run", &raw, &error, "shell_not_ready"))?;
                if focus {
                    // The core names a device's pane by its device.
                    let opened = crate::address::pane_device(&pane).map_or_else(
                        || raw.clone(),
                        |device| crate::address::scoped_pane_id(device, &raw),
                    );
                    let owner = runtime
                        .upgrade()
                        .ok_or_else(|| "pane_unavailable".to_owned())?;
                    owner
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .focus_opened_pane(&opened);
                }
                serde_json::to_value(PaneOpened {
                    // The caller's machine numbers its own panes, so the
                    // new one is told bare, as its own pane is.
                    pane: raw,
                    focused: focus,
                })
            }
            Step::Purpose {
                request,
                path,
                git,
                remote_target_id,
            } => {
                let outcome = crate::worktree_control::write_checkout_purpose(
                    engine,
                    git.as_deref(),
                    &request,
                );
                let purpose = request.purpose.clone();
                let token_written = match outcome {
                    Ok(token_written) => token_written,
                    Err(detail) => {
                        crate::diagnostic!(
                            json!({"component":"pane_command","kind":"pane_command.failed",
                            "step":"purpose","checkout_id":request.checkout_id,"message":detail})
                        );
                        return Err("purpose_unavailable".to_owned());
                    }
                };
                if let Some(runtime) = runtime.upgrade() {
                    runtime
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .show_checkout_purpose(
                            &request.checkout_id,
                            remote_target_id.as_deref(),
                            purpose.clone(),
                            token_written,
                        );
                }
                serde_json::to_value(PurposeSet {
                    checkout: path,
                    purpose,
                })
            }
        };
        value.map_err(|_| "result_encoding_failed".to_owned())
    }
}

/// One `hide pane send`'s writes, in order: the text, then the keys and the
/// Enter in one call. Never more than one sender writes to a pane at a time,
/// and the checks that refuse a send run right before its first write.
struct Send<'a> {
    engine: &'a dyn crate::engine::Engine,
    wait: Wait,
    raw: &'a str,
    noted: Option<&'a str>,
    gate: Option<&'a std::sync::Arc<crate::input_gate::PaneInputGate>>,
    agent_kind: Option<&'a str>,
    runtime: &'a std::sync::Weak<std::sync::Mutex<crate::runtime::Runtime>>,
    /// The prompt a Hide Bot thread answers, judged again before each write.
    answer: Option<&'a ThreadAnswer>,
}

/// One write of a send's in flight on its pane's observation
/// (`Runtime::begin_pane_send_write`). It ends only after the write's input
/// is noted: by [`Writing::wrote`] with the engine's answer, or, on a path
/// that leaves without one (an unwind out of the engine call), as a write
/// that may have landed, so the composer is never read as untouched while
/// that write's text may stand in it.
struct Writing<'s, 'a> {
    send: &'s Send<'a>,
    fence: Fence,
    noted: bool,
}

impl Writing<'_, '_> {
    /// Notes the write by the engine's answer ([`Send::wrote`]) and ends it.
    fn wrote(mut self, written: &Result<(), EngineError>) -> Fence {
        let next = self.send.wrote(self.fence, written);
        self.noted = true;
        next
    }
}

impl Drop for Writing<'_, '_> {
    fn drop(&mut self) {
        let (fence, noted) = (self.fence, self.noted);
        self.send.with_runtime(|runtime, pane| {
            if !noted && let Fence::At(at) = fence {
                runtime.note_pane_send_write(pane, at);
            }
            runtime.end_pane_send_write(pane);
        });
    }
}

/// One lock per stripe of panes, so two senders never interleave their
/// writes to one pane; a fixed number, so the set never grows with panes.
static SEND_STRIPES: [std::sync::Mutex<()>; 16] = [const { std::sync::Mutex::new(()) }; 16];

/// The pane's input as a send last saw it: `At` the input generation it
/// read or its own write left, `Moved` once someone else's input came
/// meanwhile, and `Unfenced` for a pane Hide observes no agent in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fence {
    Unfenced,
    At(u64),
    Moved,
}

/// What of one send landed: its text, then its keys and Enter, one write,
/// or with the text one submission.
#[derive(Clone, Copy, Default)]
struct Landed {
    text: bool,
    keys: bool,
}

/// Types `text` and then Enter into the guest's pane `pane`, once the
/// guest's node is there to take them. Text with its Enter goes as one
/// submission the node types as a prompt for the pane's `agent`, with the
/// prompt's gap between them (`TerminalNode::type_prompt`), since an agent
/// that reads fast keys as a paste takes an Enter in the text's burst as a
/// line break, as Codex does (with-hide/hide issue 3903); text or Enter
/// alone goes as the keys a screen types. Nothing here reads the pane, so a
/// send's checks of what is in it (a person's draft, someone typing) are
/// not made, and the answer says what was handed to the node. `still` is
/// asked once the permit came, right before anything goes: a refusal sends
/// nothing.
fn send_to_guest(
    terminals: &dyn hide_node_link::terminal::TerminalRoutes,
    caller: &str,
    pane: String,
    text: Option<String>,
    enter: bool,
    agent: Option<&str>,
    still: impl FnOnce() -> Result<(), &'static str>,
) -> Result<Value, String> {
    let bytes = text.as_ref().map_or(0, String::len) + usize::from(enter);
    let permitted = hide_node_link::terminal::wait_for_input_permit(terminals, &pane, bytes);
    if permitted.is_ok() {
        still().map_err(str::to_owned)?;
    }
    let handed = permitted.is_ok()
        && match text.as_deref() {
            Some(line) if enter && !line.is_empty() => {
                terminals.type_prompt(&pane, agent.unwrap_or_default(), line.as_bytes().to_vec())
            }
            _ => {
                let mut keys = text.clone().map(String::into_bytes).unwrap_or_default();
                if enter {
                    keys.push(b'\r');
                }
                terminals.type_into(
                    hide_node_link::terminal::KeyTarget::Pane(pane.clone()),
                    hide_node_link::terminal::ScreenInput::Keys(keys),
                    crate::observed::now_unix_ms(),
                );
                true
            }
        };
    crate::diagnostic!(
        json!({"component":"pane_command","kind":"pane_command.sent",
        "caller":caller,"pane_id":pane,
        "text_bytes":text.as_ref().map_or(0, String::len),"keys":0,
        "enter":enter,"paste":false,
        "outcome":if handed { "sent" } else { "pane_unavailable" },
        "text_landed":handed && text.is_some(),"keys_landed":handed && enter})
    );
    if !handed {
        return Err("pane_unavailable".to_owned());
    }
    serde_json::to_value(PaneSent {
        pane,
        text_sent: text.is_some(),
        keys_sent: Vec::new(),
        enter_sent: enter,
    })
    .map_err(|error| error.to_string())
}

/// The refusals of a send that may have landed part of itself; each carries
/// what did land (`sent`) as its detail. `keys_not_sent` comes only from an
/// older Hide's core a send is forwarded to: keys after text now go with it
/// as one submission.
pub const PARTIAL: [&str; 4] = [
    "keys_not_sent",
    "send_unconfirmed",
    "operator_typing",
    crate::access::DESK_NO_PROMPT,
];

impl<'a> Send<'a> {
    /// What landed, or the refusal's code with what landed before it.
    fn run(
        &self,
        text: Option<&str>,
        keys: &[PaneKey],
        enter: bool,
        paste: bool,
    ) -> Result<Landed, (String, Landed)> {
        let mut landed = Landed::default();
        let refused = |code: &str, landed: Landed| (code.to_owned(), landed);
        let subject = self.noted.unwrap_or(self.raw);
        let stripe = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            subject.hash(&mut hasher);
            (hasher.finish() % SEND_STRIPES.len() as u64) as usize
        };
        let _serial = SEND_STRIPES[stripe]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Held across every write: the pane of an agent being put to sleep
        // takes nothing, and the sleep waits for a write already admitted.
        let _admitted = match self.gate {
            Some(gate) => Some(
                gate.admit(subject)
                    .map_err(|_| refused("pane_asleep", landed))?,
            ),
            None => None,
        };
        // The pane's input as the send found it: input noted after this,
        // during the composer read or a write, is someone else's, and the
        // send stops before its next write (`operator_typing`).
        let mut fence = self
            .with_runtime(|runtime, pane| runtime.input_fence(pane))
            .flatten()
            .map_or(Fence::Unfenced, Fence::At);
        // A person's draft is judged by the two rules a held letter is: the
        // core's draft rule, input since the pane's last submission that no
        // send wrote (`Observation::person_draft`), and the agent's composer
        // read now (`composer::forced_clear`). Text read where no person can
        // have made a draft is the agent's own screen, such as Codex's hooks
        // review, whose `›` cursor reads as its composer, and a screen with
        // no composer to read is the screen a send exists to answer.
        if self
            .with_runtime(|runtime, pane| runtime.person_draft(pane))
            .unwrap_or(false)
            && let Some(kind) = self.agent_kind
            && crate::delivery::composer::forced_clear(self.engine, self.raw, kind)
                == Err(crate::delivery::composer::NOT_EMPTY)
        {
            return Err(refused(crate::delivery::composer::NOT_EMPTY, landed));
        }
        let mut pressed: Vec<PaneKey> = keys.to_vec();
        if enter {
            pressed.push(PaneKey::Enter);
        }
        if let Some(text) = text {
            self.unmoved(fence).map_err(|code| refused(code, landed))?;
            self.prompt_still().map_err(|code| refused(code, landed))?;
            self.mission_still().map_err(|code| refused(code, landed))?;
            // As a terminal pastes: each line break a CR, so no program
            // reads one as the LF some take for Enter.
            let text = if paste {
                text.replace("\r\n", "\r").replace('\n', "\r")
            } else {
                text.to_owned()
            };
            // Keys after the text go with it, after the prompt's gap: an
            // agent that reads fast keys as a paste, as Codex does, would
            // take an Enter right behind the text as a line break.
            let writing = self.writing(fence);
            let written = if !pressed.is_empty() {
                self.engine
                    .send_text_then_keys(self.wait, self.raw, &text, paste, &pressed)
            } else if paste {
                self.engine.paste_text(self.wait, self.raw, &text)
            } else {
                self.engine.send_text(self.wait, self.raw, &text)
            };
            fence = writing.wrote(&written);
            written.map_err(|error| refused(&self.failed("text", &error), landed))?;
            landed.text = true;
            landed.keys = !pressed.is_empty();
            if !landed.keys && fence == Fence::Moved {
                return Err(refused("operator_typing", landed));
            }
        }
        if text.is_none() && !pressed.is_empty() {
            self.unmoved(fence).map_err(|code| refused(code, landed))?;
            self.prompt_still().map_err(|code| refused(code, landed))?;
            self.mission_still().map_err(|code| refused(code, landed))?;
            let writing = self.writing(fence);
            let written = self.engine.press_pane_keys(self.wait, self.raw, &pressed);
            writing.wrote(&written);
            written.map_err(|error| refused(&self.failed("keys", &error), landed))?;
            landed.keys = true;
        }
        // Only a send that landed whole answered the agent's screen.
        self.with_runtime(|runtime, pane| runtime.note_pane_send_answered(pane));
        Ok(landed)
    }

    /// `act` on the runtime and the observed pane, when there are both.
    fn with_runtime<T>(
        &self,
        act: impl FnOnce(&mut crate::runtime::Runtime, &str) -> T,
    ) -> Option<T> {
        let (pane, runtime) = (self.noted?, self.runtime.upgrade()?);
        let mut runtime = runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Some(act(&mut runtime, pane))
    }

    /// Refuses the next write when the prompt a Hide Bot thread answers is
    /// no longer the one its session shows.
    fn prompt_still(&self) -> Result<(), &'static str> {
        self.answer
            .map_or(Ok(()), |answer| answer.still(self.runtime))
    }

    /// Refuses the next write once the operator stopped the mission of the
    /// pane's agent, though the send waited for its turn since before it.
    fn mission_still(&self) -> Result<(), &'static str> {
        self.with_runtime(|runtime, pane| runtime.pane_send_clear(pane))
            .unwrap_or(Ok(()))
    }

    /// Refuses the next write with `operator_typing` when input came to the
    /// pane since `fence`.
    fn unmoved(&self, fence: Fence) -> Result<(), &'static str> {
        let fence = match fence {
            Fence::Unfenced => return Ok(()),
            Fence::Moved => return Err("operator_typing"),
            Fence::At(fence) => fence,
        };
        let moved = self
            .with_runtime(|runtime, pane| runtime.input_fence(pane).is_some_and(|now| now != fence))
            .unwrap_or(false);
        if moved {
            Err("operator_typing")
        } else {
            Ok(())
        }
    }

    /// A write about to be asked of the engine, in flight on the pane's
    /// observation until its input is noted ([`Writing::wrote`]), so a
    /// letter is never typed over text it may have left that no input
    /// record shows yet.
    fn writing(&self, fence: Fence) -> Writing<'_, 'a> {
        self.with_runtime(|runtime, pane| runtime.begin_pane_send_write(pane));
        Writing {
            send: self,
            fence,
            noted: false,
        }
    }

    /// Notes a write that engine took, or whose reply was lost and so may
    /// have landed, as input the sender wrote after `fence`; a refused one
    /// is none. The answer is the next write's fence, `Moved` once someone
    /// else's input came during this one.
    fn wrote(&self, fence: Fence, written: &Result<(), EngineError>) -> Fence {
        let Fence::At(at) = fence else {
            return fence;
        };
        if matches!(written, Err(error) if !error.reply_unknown()) {
            return fence;
        }
        match self.with_runtime(|runtime, pane| runtime.note_pane_send_write(pane, at)) {
            Some(Some(next)) => Fence::At(next),
            Some(None) => Fence::Moved,
            None => fence,
        }
    }

    /// A write that failed: refused, nothing landed, is
    /// `pane_unavailable`, and with its answer lost `send_unconfirmed`.
    fn failed(&self, step: &str, error: &EngineError) -> String {
        let code = if error.reply_unknown() {
            "send_unconfirmed"
        } else {
            "pane_unavailable"
        };
        failed(step, self.raw, error, code)
    }
}

/// Prefer a single terminal capture. If it fails, discard the attempt
/// altogether; the fallback's text supplies no evidence about styling.
fn read_recent(
    engine: &dyn Engine,
    wait: Wait,
    pane: &str,
    lines: u32,
    kind: Option<&str>,
) -> Result<(PaneText, Option<PaneInput>), String> {
    let input = if let Some(kind) = kind {
        let reason = if let Some(declaration) = composer::declaration(kind) {
            match engine.read_pane_with_screen(Instant::now() + READ_WITH_SCREEN_WAIT, pane, lines)
            {
                Ok((body, screen)) => {
                    let input = match screen {
                        Some(screen) => composer::input_on(&declaration, &screen, pane, kind),
                        None => composer::unread(pane, kind, "screen_unavailable"),
                    };
                    return Ok((body, Some(input.into())));
                }
                Err(_) => "read_failed",
            }
        } else {
            "kind_undeclared"
        };
        Some(composer::unread(pane, kind, reason).into())
    } else {
        None
    };
    engine
        .read_pane(wait, pane, "recent_unwrapped", lines)
        .map(|body| (body, input))
        .map_err(|error| failed("read", pane, &error, "pane_unavailable"))
}

/// A failed engine call, logged with the pane or workspace it was about and
/// never with text, answered by `code`.
fn failed(step: &str, subject: &str, error: &EngineError, code: &str) -> String {
    crate::diagnostic!(
        json!({"component":"pane_command","kind":"pane_command.failed",
        "step":step,"subject":subject,"code":code,"engine_code":error.code(),
        "reply_unknown":error.reply_unknown(),"detail":error.to_string()})
    );
    code.to_owned()
}

/// Waits, within [`SHELL_WAIT`], until the new pane's shell alone holds its
/// terminal, the moment a typed line reaches it whole.
#[allow(clippy::disallowed_methods)] // bounded production polling between two engine reads
fn wait_for_shell(engine: &dyn crate::engine::Engine, pane: &str) -> Result<(), String> {
    let deadline = Instant::now() + SHELL_WAIT;
    loop {
        let ready = engine
            .pane_processes(Wait::Each(CALL_WAIT), pane)
            .is_ok_and(|group| group.shell_holds_terminal());
        if ready {
            return Ok(());
        }
        if Instant::now() >= deadline {
            crate::diagnostic!(json!({"component":"pane_command",
                "kind":"pane_command.shell_not_ready","pane_id":pane}));
            return Err("shell_not_ready".to_owned());
        }
        thread::sleep(SHELL_POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Operator 2026-12-04: a Hide Bot's answered line says typed words as
    /// typed and else only what its first answering key did, never a choice
    /// and never a key's name; `sent` keeps the text and keys an older reader
    /// draws, and keys that only move the highlight leave no line.
    #[test]
    fn an_answered_line_says_the_typed_words_or_what_the_first_answering_key_did() {
        use crate::model::DeskAnswered::{Chose, Refused, Typed};
        let line = |text: Option<&str>, keys: &[PaneKey], enter: bool| {
            answered_line(text, keys, enter).map(|line| (line.sent, line.answer, line.words))
        };
        let words = |text: &str| Some(text.to_owned());
        assert_eq!(
            line(None, &[PaneKey::Down], true),
            Some(("[down] [enter]".to_owned(), Chose, None))
        );
        assert_eq!(
            line(None, &[PaneKey::Enter, PaneKey::Down], false),
            Some(("[enter] [down]".to_owned(), Chose, None))
        );
        assert_eq!(
            line(None, &[PaneKey::Down, PaneKey::Esc], false),
            Some(("[down] [esc]".to_owned(), Refused, None))
        );
        assert_eq!(
            line(None, &[PaneKey::CtrlC], false),
            Some(("[ctrl-c]".to_owned(), Refused, None))
        );
        // Typed words stay whole, brackets in them included.
        assert_eq!(
            line(Some("Select [enter]"), &[], true),
            Some((
                "Select [enter] [enter]".to_owned(),
                Typed,
                words("Select [enter]")
            ))
        );
        assert_eq!(
            line(Some("[down]"), &[], false),
            Some(("[down]".to_owned(), Typed, words("[down]")))
        );
        // Keys that only move the highlight say nothing.
        assert_eq!(line(None, &[PaneKey::Down, PaneKey::Up], false), None);
        assert_eq!(line(Some(""), &[PaneKey::Tab], false), None);
    }

    #[test]
    fn each_limit_refuses_one_past_it_and_takes_the_limit_itself() {
        let read = |lines| PaneCommand::Read {
            pane: "w1:p2".into(),
            lines,
        };
        assert_eq!(read(LINES_LIMIT).check(), Ok(()));
        assert_eq!(read(LINES_LIMIT + 1).check(), Err("lines_out_of_range"));
        assert_eq!(read(0).check(), Err("lines_out_of_range"));
        let send = |text: String| PaneCommand::Send {
            pane: "w1:p2".into(),
            text: Some(text),
            keys: Vec::new(),
            enter: false,
            paste: false,
        };
        assert_eq!(send("x".repeat(16 * 1024)).check(), Ok(()));
        assert_eq!(
            send("x".repeat(16 * 1024 + 1)).check(),
            Err("text_too_long")
        );
        let purpose = |text: String| PaneCommand::Purpose {
            text,
            checkout: None,
        };
        assert_eq!(purpose("가".repeat(40)).check(), Ok(()));
        assert_eq!(
            purpose("  ".into()).check(),
            Ok(()),
            "an empty purpose clears it"
        );
        assert_eq!(purpose("가".repeat(41)).check(), Err("purpose_too_long"));
        assert_eq!(purpose("one\ntwo".into()).check(), Err("purpose_invalid"));
        let open = |command: String| PaneCommand::Open {
            command,
            focus: false,
        };
        assert_eq!(open("x".repeat(COMMAND_LIMIT)).check(), Ok(()));
        assert_eq!(
            open("x".repeat(COMMAND_LIMIT + 1)).check(),
            Err("command_too_long")
        );
    }

    /// A send is judged whole before anything is written: what it carries,
    /// its control bytes and its key count.
    #[test]
    fn a_send_is_refused_whole_for_what_it_carries_before_any_write() {
        let send = |text: Option<&str>, keys: usize, enter: bool, paste: bool| {
            PaneCommand::Send {
                pane: "w1:p2".into(),
                text: text.map(str::to_owned),
                keys: vec![PaneKey::Down; keys],
                enter,
                paste,
            }
            .check()
        };
        assert_eq!(send(None, 0, false, false), Err("nothing_to_send"));
        assert_eq!(send(None, 0, true, false), Ok(()), "Enter alone");
        assert_eq!(send(None, 1, false, false), Ok(()), "a key alone");
        assert_eq!(send(None, KEYS_LIMIT, true, false), Ok(()));
        assert_eq!(
            send(None, KEYS_LIMIT + 1, false, false),
            Err("too_many_keys")
        );
        assert_eq!(send(Some("yes"), 1, true, false), Ok(()));
        // A line break, a tab or an Escape types a key nobody named.
        for text in ["a\nb", "a\rb", "a\tb", "a\u{1b}b", "\u{1b}[201~"] {
            assert_eq!(
                send(Some(text), 0, false, false),
                Err("text_invalid"),
                "{text:?}"
            );
        }
        // A paste keeps its line breaks and tabs, never an Escape that
        // could end it early or another control byte.
        assert_eq!(send(Some("a\nb\r\n\tc"), 0, false, true), Ok(()));
        for text in ["a\u{1b}[201~b", "a\u{7}b", "a\u{9b}b"] {
            assert_eq!(
                send(Some(text), 0, false, true),
                Err("text_invalid"),
                "{text:?}"
            );
        }
        assert_eq!(
            send(None, 1, false, true),
            Err("text_empty"),
            "a paste of nothing"
        );
        assert_eq!(send(Some(""), 1, false, false), Err("text_empty"));
    }

    #[test]
    fn a_pane_refusal_names_the_address_of_a_pane_on_another_machine() {
        // A bare id names a pane of the caller's machine; the refusal is the
        // only place an agent that pasted one from another machine learns why,
        // and a pane another machine's own core keeps is no `remote:` pane.
        for code in ["pane_unavailable", "agent_unavailable"] {
            let next = next_action(code).expect(code);
            for form in ["remote:<device id>:pane:<id>", "core:<device id>:pane:<id>"] {
                assert!(next.contains(form), "{code}: {form}: {next}");
            }
        }
    }

    #[test]
    fn every_refusal_a_command_gives_names_its_own_next_step() {
        assert_eq!(next_action("anything_else"), None);
        for code in [
            "lines_out_of_range",
            "text_empty",
            "text_too_long",
            "command_invalid",
            "command_too_long",
            "purpose_invalid",
            "purpose_too_long",
            "pane_unavailable",
            "agent_unavailable",
            "target_ambiguous",
            "pane_required",
            "pane_open_unconfirmed",
            "pane_too_narrow",
            "pane_unmeasured",
            "pane_tab_busy",
            "shell_not_ready",
            "nothing_to_send",
            "text_invalid",
            "too_many_keys",
            "paste_unsupported",
            "pane_asleep",
            "composer_not_empty",
            "keys_not_sent",
            "send_unconfirmed",
            "operator_typing",
            "guest_pane_read",
            "guest_pane_keys",
        ] {
            assert!(next_action(code).is_some(), "{code}");
        }
    }
}
