//! `hide app`: read and act inside another desktop app's window through Hide's
//! desktop host (mission-156 round 2). The CLI sends the command to `hided`,
//! which forwards it over the desktop host's loopback gateway to
//! `desktop/src/main/ask/act/`, which runs the bundled `agent-desktop` child,
//! re-reads the window, and returns a structured result.

use std::fmt::Write as _;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::browser_control::{BrowserControl, Failure, HostCallError};
use crate::env::Env;

pub const USAGE: &str = "hide app read [--app <name>] [--window <id>] [--json]\n\
     hide app fill <ref> <text> [--replace | --append] [--app <name>] [--window <id>] [--json]\n\
     hide app click (<ref> | --xy <x> <y> --screenshot <id> [--why <words>]) [--final] [--app <name>] [--window <id>] [--json]\n\
     hide app scroll (up|down|left|right|<ref>) [--amount <n>] [--app <name>] [--window <id>] [--json]\n\
     hide app type <text> [--ref <ref>] [--app <name>] [--window <id>] [--json]\n\
     hide app press <key> [--ref <ref>] [--final] [--app <name>] [--window <id>] [--json]\n\
     hide app note <line> [--app <name>] [--window <id>] [--json]\n\
     hide app screenshot [--app <name>] [--window <id>] [--json]";

pub const NOTE: &str = "These commands act on another desktop app's window through Hide's desktop host (macOS and Windows): by default the window picked with the hotkey, or the frontmost window of `--app <name>`. Element refs are valid only for the latest read; every action but `note` and `screenshot` re-reads the window. Use refs first; when what you need is not in the read, `screenshot` saves a picture of the window, and `click --xy <x> <y> --screenshot <id>` presses what stands at that place of it, in its pixels from its top left, without moving the operator's mouse, or asks the operator for the real mouse once per app in the conversation when nothing there can be pressed in the background. Use `fill` to put text in a box and stop there; it writes only an empty box, and over words Hide did not write it is refused (`replaces_text`, saying what is there) unless `--append` (add after them) or `--replace` (replace them) says what the operator chose. A step that is hard to undo (sending, submitting, deleting, paying) is confirmed by the operator once before Hide makes it: run it as any other, and it answers `needs_confirm`. Add `--final` to a click or a key that reaches other people or is hard to undo when its name does not say so; it only adds that question. `note` reads and does nothing in the window: it leaves one short line about how an app works, which the next hotkey conversation over that app starts with: never what the app shows or holds, names of people or rooms, titles or addresses.";

/// The desktop host's call for `hide app` (`ACT_PATH`, `desktop/src/main/ask/act/contract.ts`).
const HOST_PATH: &str = "/app-act";
/// How long one act waits for the desktop host: above its own deadline
/// (`ACT_DEADLINE_MS`, 14 s) and its socket's (`ACT_SOCKET_MS`, 16 s).
const HOST_TIMEOUT: Duration = Duration::from_secs(18);
/// The most of one act's answer read: a capped re-read and its attempts.
const MAX_ANSWER_BYTES: u64 = 512 * 1024;

/// Maximum text accepted for `fill` / `type`, in UTF-8 bytes (matches
/// `ACT_MAX_TEXT_BYTES`): with JSON's escapes it fits the 64 KiB frame a
/// command comes in.
pub const MAX_TEXT_BYTES: usize = 16_000;
/// The longest line `note` leaves about an app, in characters (matches
/// `ACT_MAX_NOTE_CHARS`).
pub const MAX_NOTE_CHARS: usize = 200;
/// The longest `--why` a click at a place carries, in characters (matches
/// `ACT_MAX_WHY_CHARS`).
pub const MAX_WHY_CHARS: usize = 120;
/// The longest picture id `--screenshot` takes.
const MAX_SHOT_ID: usize = 64;
/// Maximum scroll amount forwarded to the desktop host (matches `ACT_MAX_SCROLL_AMOUNT`).
pub const MAX_SCROLL_AMOUNT: u32 = 50;

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct AppTarget {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(rename = "windowId", skip_serializing_if = "Option::is_none")]
    pub window_id: Option<String>,
}

impl AppTarget {
    pub fn is_empty(&self) -> bool {
        self.app.is_none() && self.window_id.is_none()
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppActAction {
    Read,
    Fill {
        r#ref: String,
        text: String,
        /// The operator asked for the words in the box to be replaced, or
        /// agreed to it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        replace: bool,
        /// The operator asked for the text to be added after the words in
        /// the box, or agreed to it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        append: bool,
    },
    /// A click on a ref, or at a place in a picture `screenshot` took
    /// (`xy` in its pixels, `shot` its id, `why` what the press is for).
    Click {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        r#ref: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        xy: Option<Xy>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shot: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        /// The agent says the step is hard to undo: it is confirmed first,
        /// whatever the screen tells.
        #[serde(default, rename = "final", skip_serializing_if = "std::ops::Not::not")]
        is_final: bool,
    },
    /// A picture of the window, saved to a file the agent opens.
    Screenshot,
    Scroll {
        #[serde(skip_serializing_if = "Option::is_none")]
        direction: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        r#ref: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        amount: Option<u32>,
    },
    Type {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        r#ref: Option<String>,
    },
    Press {
        key: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        r#ref: Option<String>,
        /// As for a click.
        #[serde(default, rename = "final", skip_serializing_if = "std::ops::Not::not")]
        is_final: bool,
    },
    /// A line about how the target window's app works, for the next agent.
    Note {
        text: String,
    },
}

/// A place in a picture, in its pixels from its top left.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Xy {
    pub x: f64,
    pub y: f64,
}

impl Eq for Xy {}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct AppActCommand {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<AppTarget>,
    pub action: AppActAction,
}

impl AppActCommand {
    /// Wire validation run by `hided` before forwarding to the desktop host.
    pub fn valid(&self) -> bool {
        if let Some(target) = &self.target {
            if let Some(app) = &target.app
                && (!valid_text(app) || app.trim().is_empty())
            {
                return false;
            }
            if let Some(window_id) = &target.window_id
                && !valid_key(window_id)
            {
                return false;
            }
        }
        match &self.action {
            AppActAction::Read | AppActAction::Screenshot => true,
            AppActAction::Fill { r#ref, text, .. } => valid_ref(r#ref) && valid_field_text(text),
            AppActAction::Click {
                r#ref,
                xy,
                shot,
                why,
                ..
            } => match (r#ref, xy, shot) {
                (Some(r), None, None) => valid_ref(r) && why.is_none(),
                (None, Some(xy), Some(shot)) => {
                    valid_xy(*xy) && valid_shot(shot) && why.as_deref().is_none_or(valid_why)
                }
                _ => false,
            },
            AppActAction::Scroll {
                direction,
                r#ref,
                amount,
            } => {
                let target_ok = match (direction.as_deref(), r#ref.as_deref()) {
                    (Some(dir), None) => matches!(dir, "up" | "down" | "left" | "right"),
                    (None, Some(r)) => valid_ref(r),
                    _ => false,
                };
                let amount_ok = amount.is_none_or(|n| (1..=MAX_SCROLL_AMOUNT).contains(&n));
                target_ok && amount_ok
            }
            AppActAction::Type { text, r#ref } => {
                !text.is_empty()
                    && !has_line_break(text)
                    && !text.chars().any(char::is_control)
                    && text.len() <= MAX_TEXT_BYTES
                    && r#ref.as_deref().is_none_or(valid_ref)
            }
            AppActAction::Press { key, r#ref, .. } => {
                valid_text(key) && key.len() <= 64 && r#ref.as_deref().is_none_or(valid_ref)
            }
            AppActAction::Note { text } => valid_note(text),
        }
    }

    /// Whether the command changes the window: anything but a read, a
    /// picture or a note.
    pub fn acts(&self) -> bool {
        !matches!(
            self.action,
            AppActAction::Read | AppActAction::Screenshot | AppActAction::Note { .. }
        )
    }

    /// Builds the `POST /app-act` JSON frame sent to the desktop host: the
    /// caller's pane, or its Hide Bot thread, the window that conversation
    /// was last asked over (`picked`, its default target) and its turn's
    /// place in the order its turns started (`turn`: reads and the write
    /// lock are bound to it).
    pub fn host_frame(&self, pane: &str, conversation: Option<&Conversation>) -> Value {
        let mut frame = json!({
            "conversationId": conversation_id(pane, conversation),
            "action": self.action,
        });
        if let Some(conversation) = conversation {
            frame["threadId"] = json!(conversation.thread);
            if let Some(turn) = conversation.turn {
                frame["turn"] = json!(turn);
            }
            if let Some(picked) = &conversation.picked {
                frame["picked"] = json!({
                    "app": picked.app,
                    "pid": picked.pid,
                    "windowId": picked.window_id,
                    "title": picked.title,
                });
            }
        }
        if let Some(target) = &self.target
            && !target.is_empty()
        {
            frame["target"] = json!(target);
        }
        frame
    }
}

/// A caller's Hide Bot thread, the window its conversation was last asked
/// over with the hotkey and its turn
/// (`Core::desk_caller_conversation`).
pub type Conversation = hide_core::DeskCallerConversation;

/// The conversation an act is logged and routed under: its Hide Bot thread,
/// or the caller's pane.
fn conversation_id(pane: &str, conversation: Option<&Conversation>) -> String {
    conversation.map_or_else(
        || pane.to_owned(),
        |conversation| format!("thread:{}", conversation.thread),
    )
}

/// Hands one `hide app` command, run in the caller's pane or Hide Bot
/// conversation, to this machine's desktop host and returns its `ActResult`.
pub fn forward(
    control: &BrowserControl,
    command: &AppActCommand,
    pane: &str,
    conversation: Option<&Conversation>,
) -> Result<Value, Failure> {
    let frame = command.host_frame(pane, conversation);
    let answer = control.host_call(HOST_PATH, &frame, HOST_TIMEOUT, MAX_ANSWER_BYTES);
    answer.map_err(|error| refusal(error, command.acts()))
}

/// What the caller of an act whose answer was lost is told: it may have
/// run, so it is never retried blind (principle 11); the window is read first.
const ACT_UNKNOWN: &str = "It may have run: run `hide app read` and check before acting again";

/// What a `hide app` caller is told when the desktop host gave no answer.
fn refusal(error: HostCallError, acts: bool) -> Failure {
    match error {
        HostCallError::TimedOut | HostCallError::Unreachable if acts => {
            ("unconfirmed", ACT_UNKNOWN)
        }
        HostCallError::NoWindow | HostCallError::Unreachable => (
            "host_unavailable",
            "Open the Hide desktop app on this computer and retry",
        ),
        HostCallError::Window(failure) => failure,
        HostCallError::Busy => (
            "busy",
            "Wait for the current app action to finish and retry",
        ),
        HostCallError::TimedOut => (
            "timed_out",
            "Run `hide app read` to check the window's current state",
        ),
        HostCallError::NotServed => (
            "host_unavailable",
            "Update the Hide desktop app on this computer and retry",
        ),
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Cli {
    pub command: AppActCommand,
    pub json: bool,
}

fn valid_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.starts_with("--")
        && !value.chars().any(char::is_control)
}

fn valid_key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.starts_with('-')
        && !value.chars().any(char::is_control)
}

/// Text a field may hold: within [`MAX_TEXT_BYTES`], line breaks and tabs
/// kept, no other control character.
fn valid_field_text(text: &str) -> bool {
    text.len() <= MAX_TEXT_BYTES
        && !text
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
}

/// A place: a finite number each way. One outside the picture is refused by
/// the desktop host, which holds the picture's size.
fn valid_xy(xy: Xy) -> bool {
    xy.x.is_finite() && xy.y.is_finite()
}

/// A picture id as `screenshot` gives it.
fn valid_shot(id: &str) -> bool {
    valid_key(id) && id.len() <= MAX_SHOT_ID
}

/// What a press at a place is for: one line of words, within [`MAX_WHY_CHARS`].
fn valid_why(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= MAX_WHY_CHARS
        && !text.chars().any(char::is_control)
}

/// Why `click --xy` refused its place, picture or words.
const CLICK_AT: &str = "hide app click --xy takes two numbers, the place in the picture's pixels from its top left, and --screenshot with the id `hide app screenshot` gave; --why is one line of at most 120 characters";

/// A line `note` keeps: one line of words, within [`MAX_NOTE_CHARS`].
fn valid_note(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= MAX_NOTE_CHARS
        && !text.chars().any(char::is_control)
}

/// Why `note` refused its line.
const NOTE_LINE: &str =
    "hide app note takes one short line, at most 200 characters, with no line break";

/// Why a scroll's `--amount` was refused.
const AMOUNT_RANGE: &str = "--amount takes a whole number from 1 to 50";

/// Why `fill` or `type` refused its text as too long.
fn text_too_long() -> String {
    format!("the text is at most {MAX_TEXT_BYTES} bytes (UTF-8); shorten it\n{USAGE}")
}

/// A line break `type` would play as Return, which sends in a chat (A4):
/// text with line breaks is written with `fill`, which keeps them.
fn has_line_break(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}'))
}

/// Why `type` refused its text, with the command that writes it.
const TYPE_LINE_BREAK: &str = "hide app type takes one line: a line break is a Return key, which sends; write text with line breaks with `hide app fill <ref> <text>`";

pub(crate) fn valid_ref(value: &str) -> bool {
    value.starts_with('@')
        && value.len() >= 2
        && value.len() <= 128
        && !value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
}

pub fn parse<'a>(mut args: impl Iterator<Item = &'a String>) -> Result<Cli, String> {
    let verb = args.next().map(String::as_str).ok_or(USAGE)?;
    let mut json_flag = false;
    let mut replace = false;
    let mut append = false;
    let mut is_final = false;
    let mut app: Option<String> = None;
    let mut window_id: Option<String> = None;
    let mut amount: Option<u32> = None;
    let mut ref_opt: Option<String> = None;
    let mut xy: Option<Xy> = None;
    let mut shot: Option<String> = None;
    let mut why: Option<String> = None;
    let mut words: Vec<&str> = Vec::new();
    let mut after_dash = false;

    while let Some(arg) = args.next() {
        if after_dash {
            words.push(arg.as_str());
            continue;
        }
        match arg.as_str() {
            "--" => after_dash = true,
            "--json" if !json_flag => json_flag = true,
            "--replace" if !replace && !append && verb == "fill" => replace = true,
            "--append" if !append && !replace && verb == "fill" => append = true,
            "--final" if !is_final && matches!(verb, "click" | "press") => is_final = true,
            "--app" if app.is_none() => {
                let value = args
                    .next()
                    .filter(|v| valid_text(v) && !v.trim().is_empty())
                    .ok_or(USAGE)?;
                app = Some(value.trim().to_owned());
            }
            "--window" if window_id.is_none() => {
                let value = args.next().filter(|v| valid_key(v)).ok_or(USAGE)?;
                window_id = Some(value.clone());
            }
            "--amount" if amount.is_none() => {
                let raw = args.next().ok_or(USAGE)?;
                let parsed = raw.parse::<u32>().map_err(|_| USAGE.to_owned())?;
                amount = Some(parsed);
            }
            "--xy" if xy.is_none() && verb == "click" => {
                let mut number = || {
                    args.next()
                        .and_then(|raw| raw.parse::<f64>().ok())
                        .ok_or_else(|| format!("{CLICK_AT}\n{USAGE}"))
                };
                let at = Xy {
                    x: number()?,
                    y: number()?,
                };
                if !valid_xy(at) {
                    return Err(format!("{CLICK_AT}\n{USAGE}"));
                }
                xy = Some(at);
            }
            "--screenshot" if shot.is_none() && verb == "click" => {
                let value = args
                    .next()
                    .filter(|v| valid_shot(v))
                    .ok_or_else(|| format!("{CLICK_AT}\n{USAGE}"))?;
                shot = Some(value.clone());
            }
            "--why" if why.is_none() && verb == "click" => {
                let value = args
                    .next()
                    .filter(|v| valid_why(v) && !v.starts_with("--"))
                    .ok_or_else(|| format!("{CLICK_AT}\n{USAGE}"))?;
                why = Some(value.trim().to_owned());
            }
            "--ref" if ref_opt.is_none() => {
                let value = args.next().filter(|v| valid_ref(v)).ok_or(USAGE)?;
                ref_opt = Some(value.clone());
            }
            other if other.starts_with("--") => return Err(USAGE.to_owned()),
            other => words.push(other),
        }
    }

    let action = match verb {
        "fill" | "type" if words.last().is_some_and(|text| text.len() > MAX_TEXT_BYTES) => {
            return Err(text_too_long());
        }
        "read" if words.is_empty() && amount.is_none() && ref_opt.is_none() => AppActAction::Read,
        "screenshot" if words.is_empty() && amount.is_none() && ref_opt.is_none() => {
            AppActAction::Screenshot
        }
        "fill"
            if words.len() == 2 && amount.is_none() && ref_opt.is_none() && valid_ref(words[0]) =>
        {
            AppActAction::Fill {
                r#ref: words[0].to_owned(),
                text: words[1].to_owned(),
                replace,
                append,
            }
        }
        "click"
            if words.len() == 1
                && amount.is_none()
                && ref_opt.is_none()
                && xy.is_none()
                && shot.is_none()
                && why.is_none()
                && valid_ref(words[0]) =>
        {
            AppActAction::Click {
                r#ref: Some(words[0].to_owned()),
                xy: None,
                shot: None,
                why: None,
                is_final,
            }
        }
        "click" if words.is_empty() && amount.is_none() && ref_opt.is_none() => {
            let (Some(xy), Some(shot)) = (xy, shot) else {
                return Err(format!("{CLICK_AT}\n{USAGE}"));
            };
            AppActAction::Click {
                r#ref: None,
                xy: Some(xy),
                shot: Some(shot),
                why,
                is_final,
            }
        }
        "scroll" if words.len() == 1 && ref_opt.is_none() => {
            let target = words[0];
            if matches!(target, "up" | "down" | "left" | "right") {
                AppActAction::Scroll {
                    direction: Some(target.to_owned()),
                    r#ref: None,
                    amount,
                }
            } else if valid_ref(target) {
                AppActAction::Scroll {
                    direction: None,
                    r#ref: Some(target.to_owned()),
                    amount,
                }
            } else {
                return Err(USAGE.to_owned());
            }
        }
        "type" if words.len() == 1 && has_line_break(words[0]) => {
            return Err(TYPE_LINE_BREAK.to_owned());
        }
        // A tab or another control character would be played as its key too.
        "type"
            if words.len() == 1
                && !words[0].is_empty()
                && !words[0].chars().any(char::is_control)
                && amount.is_none() =>
        {
            AppActAction::Type {
                text: words[0].to_owned(),
                r#ref: ref_opt,
            }
        }
        "press" if words.len() == 1 && valid_text(words[0]) && amount.is_none() => {
            AppActAction::Press {
                key: words[0].to_owned(),
                r#ref: ref_opt,
                is_final,
            }
        }
        "note" if words.len() == 1 && amount.is_none() && ref_opt.is_none() => {
            if !valid_note(words[0]) {
                return Err(format!("{NOTE_LINE}\n{USAGE}"));
            }
            AppActAction::Note {
                text: words[0].to_owned(),
            }
        }
        _ => return Err(USAGE.to_owned()),
    };

    let target = AppTarget { app, window_id };
    Ok(Cli {
        command: AppActCommand {
            target: (!target.is_empty()).then_some(target),
            action,
        },
        json: json_flag,
    })
}

pub fn run(env: &Env, cli: &Cli) -> Result<(), String> {
    let refusal = |reason: &str, next_action: &str| {
        crate::cli_answer::print(
            &json!({"ok": false, "reason": reason, "next_action": next_action}),
        );
        Err(reason.to_owned())
    };
    // The contract takes any whole number; a scroll's own bounds are refused here, never clamped.
    if let AppActAction::Scroll {
        amount: Some(amount),
        ..
    } = cli.command.action
        && !(1..=MAX_SCROLL_AMOUNT).contains(&amount)
    {
        return refusal("invalid_request", AMOUNT_RANGE);
    }
    let mut credential = match crate::workspace_cli::Credential::acquire(env) {
        Ok(credential) => credential,
        Err(reason) => return refusal(&reason, crate::cli::bootstrap_next_action(&reason)),
    };
    let answer = match crate::workspace_cli::request_app_act(&mut credential, &cli.command) {
        Ok(answer) => answer,
        // The command may have reached `hided` before the connection ended:
        // an act is never told to run again blind, only to read first.
        Err(reason) if cli.command.acts() => return refusal(&reason, ACT_UNKNOWN),
        Err(reason) => return refusal(&reason, crate::cli::request_next_action(&reason)),
    };
    if answer["ok"] != true {
        let reason = answer["reason"].as_str().unwrap_or("app_act_unavailable");
        let next = answer["next_action"].as_str().unwrap_or(reason);
        return refusal(reason, next);
    }
    let result = &answer["result"];
    let status = result["status"].as_str().unwrap_or("refused");
    if status == "refused" {
        let code = result["code"].as_str().unwrap_or("app_act_refused");
        let next = result["nextAction"]
            .as_str()
            .or_else(|| result["message"].as_str())
            .unwrap_or(code);
        crate::cli_answer::print(
            &json!({"ok": false, "reason": code, "next_action": next, "value": result}),
        );
        return Err(code.to_owned());
    }
    if cli.json {
        crate::cli_answer::print(&json!({"ok": true, "value": result}));
    } else {
        print!("{}", format_result(result));
    }
    Ok(())
}

/// The desktop host holds a request for a `needs_physical` result, or for a
/// `needs_confirm` one, a step that is hard to undo (`takeover.id`, `desktop/src/main/ask/physical/`) and shows its mini;
/// `ask` raises the same request as the caller's thread question, so the
/// operator can answer it in Needs You and on the phone as well. The result
/// says where it was asked: `thread`; `mini` alone for a pane's agent or a
/// caller with no Hide Bot seat now; or `failed` when the thread could not
/// be asked for another reason, so no screen decides in its place (review S5).
pub(crate) fn ask_for_screen(
    result: &mut Value,
    thread: bool,
    ask: impl FnOnce(&str, hide_core::ScreenAsk) -> Result<Value, String>,
) -> Option<(String, &'static str)> {
    if result["status"] != "needs_physical" && result["status"] != "needs_confirm" {
        return None;
    }
    let id = result["takeover"]["id"].as_str()?.to_owned();
    // Earlier hosts sent the language only inside a confirmation. Normalize
    // it here, and keep both it and the card's private words out of the reply.
    let takeover = &mut result["takeover"];
    if takeover.get("language").is_none()
        && let Some(language) = takeover["confirm"].get("language")
    {
        takeover["language"] = language.clone();
    }
    let words = hide_core::ScreenAsk::deserialize(&*takeover);
    let fields = takeover.as_object_mut()?;
    fields.remove("language");
    fields.remove("confirm");
    let question = match words {
        Ok(question) if question.confirm.is_some() || result["status"] != "needs_confirm" => {
            question
        }
        _ => {
            hide_core::diagnostic!(json!({
                "component": "ask_act",
                "kind": "app.confirm_unread",
                "request": id,
            }));
            result["takeover"]["asked"] = json!("failed");
            return Some((id, "failed"));
        }
    };
    let asked = if !thread {
        "mini"
    } else {
        match ask(&id, question) {
            Ok(_) => "thread",
            // The card stands and shows; only its write to disk was late,
            // so the thread's card stays the one answer (review S5).
            Err(code) if code == "desk_ask_unsaved" => "thread",
            Err(code) => {
                hide_core::diagnostic!(json!({
                    "component": "ask_act",
                    "kind": "app.screen_ask_refused",
                    "request": id,
                    "code": code,
                }));
                // The caller holds no Hide Bot seat now: no thread to ask.
                if code == "desk_ask_not_bot" || code == "desk_not_running" {
                    "mini"
                } else {
                    "failed"
                }
            }
        }
    };
    result["takeover"]["asked"] = json!(asked);
    Some((id, asked))
}

/// What the caller of a step that waits for the operator is told: the step
/// is theirs to allow, and how their answer comes.
fn confirm_line(result: &Value) -> String {
    let takeover = &result["takeover"];
    let Some(id) = takeover["id"].as_str() else {
        return "confirm: this step already waits for the operator's answer, or Hide is making it now; its `screen step` line says which. Do not run it again.".to_owned();
    };
    match takeover["asked"].as_str() {
        Some("thread") => format!(
            "confirm: Hide asked the operator whether to do this (request {id}). End your turn and wait for their answer, which comes as your next message. If they said yes, Hide does it once by itself: run `hide app read`, whose `screen step` line says how it ended, and never run the step again. `done` means Hide pressed it once: tell them what that read shows of it, and when it does not show, or the line says `unconfirmed`, ask them to look."
        ),
        Some("failed") => "confirm: Hide could not ask the operator, so nothing will be done. Tell them plainly what needs doing by hand; never retry the step yourself.".to_owned(),
        _ => format!(
            "confirm: Hide asked the operator in its small window whether to do this (request {id}); their answer does not come to you as a message. Tell them plainly what you are waiting for, then run `hide app read` after a minute or so: its `screen step` line says asking, running, done, unconfirmed, failed, declined or expired; `done` means Hide pressed it once, and whether it went shows in that read. Never run the step again yourself."
        ),
    }
}

/// Where the conversation's screen step stands, or how it ended (told once).
fn screen_line(out: &mut String, result: &Value) {
    if let Some(screen) = result.get("screen")
        && screen.is_object()
    {
        let outcome = screen["outcome"].as_str().unwrap_or("");
        let did = screen["did"].as_str().unwrap_or("");
        let _ = writeln!(out, "screen step: {outcome} · {did}");
    }
}

/// Formats an `ok`, `needs_physical`, `needs_confirm`, `noted` or `screenshot` `ActResult` as concise text an agent can read directly.
pub(crate) fn format_result(result: &Value) -> String {
    let mut out = String::new();
    let status = result["status"].as_str().unwrap_or("unknown");
    let changed = result["changed"].as_bool().unwrap_or(false);
    if status == "screenshot" {
        let path = result["path"].as_str().unwrap_or("");
        let id = result["id"].as_str().unwrap_or("");
        let width = result["width"].as_u64().unwrap_or(0);
        let height = result["height"].as_u64().unwrap_or(0);
        let window = result["windowId"].as_str().unwrap_or("");
        let _ = writeln!(out, "status: screenshot  id: {id}  size: {width}x{height}");
        let _ = writeln!(out, "path: {path}");
        let _ = writeln!(
            out,
            "Open the picture to look at the window. To press something there that the read does not give, run `hide app click --xy <x> <y> --screenshot {id} --window {window} --why <what it is for>` with the place in its pixels from its top left; the picture is good only while it is this window's latest and the window does not move or change size."
        );
        screen_line(&mut out, result);
        return out;
    }
    if status == "noted" {
        let app = result["app"].as_str().unwrap_or("");
        let _ = writeln!(
            out,
            "status: noted for {app}; the next hotkey conversation over it starts with this line"
        );
    } else if status == "ok" {
        let via = result["via"].as_str().unwrap_or("");
        let observed = result["observed"].as_str().unwrap_or("");
        let _ = writeln!(out, "status: ok  changed: {changed}  via: {via}");
        if !observed.is_empty() {
            let _ = writeln!(out, "observed: {observed}");
        }
    } else if status == "needs_confirm" {
        let kind = result["confirm"]["kind"].as_str().unwrap_or("step");
        let label = result["confirm"]["label"].as_str().unwrap_or("");
        let _ = write!(out, "status: needs_confirm  changed: false  step: {kind}");
        if !label.is_empty() {
            let _ = write!(out, " {label:?}");
        }
        out.push('\n');
        if let Some(message) = result["message"].as_str() {
            let _ = writeln!(out, "message: {message}");
        }
        let _ = writeln!(out, "{}", confirm_line(result));
    } else if status == "needs_physical" {
        let reason = result["reason"].as_str().unwrap_or("no_background_action");
        let message = result["message"].as_str().unwrap_or("");
        let _ = writeln!(
            out,
            "status: needs_physical  changed: false  reason: {reason}"
        );
        if !message.is_empty() {
            let _ = writeln!(out, "message: {message}");
        }
        if let Some(physical) = result.get("physical") {
            let kind = physical["kind"].as_str().unwrap_or("");
            let label = physical["label"].as_str().unwrap_or("");
            let _ = write!(out, "physical: {kind}");
            if !label.is_empty() {
                let _ = write!(out, " {label:?}");
            }
            if let Some(point) = physical.get("point")
                && let (Some(x), Some(y), Some(unit)) = (
                    point["x"].as_f64(),
                    point["y"].as_f64(),
                    point["unit"].as_str(),
                )
            {
                let _ = write!(out, " at ({x}, {y} {unit})");
            }
            if let Some(key) = physical["key"].as_str() {
                let _ = write!(out, " key={key}");
            }
            if let Some(direction) = physical["direction"].as_str() {
                let _ = write!(out, " direction={direction}");
            }
            out.push('\n');
        }
        // The host runs only a click or a wheel scroll with the real mouse; typing,
        // a key and a send are the operator's (`screenStep` in the desktop host).
        let mouse = matches!(
            result["physical"]["kind"].as_str(),
            Some("click" | "scroll")
        );
        if result["takeover"]["id"].is_null() && !mouse {
            let _ = writeln!(
                out,
                "screen: Hide does not type or press keys with the real keyboard. Ask the operator to do this step themselves (for typing, say exactly what to enter where), then run `hide app read` to check."
            );
        }
        if let Some(id) = result["takeover"]["id"].as_str() {
            if result["takeover"]["asked"] == "thread" {
                let _ = writeln!(
                    out,
                    "screen: Hide asked the operator to let it use the real mouse in this app for this conversation (request {id}); once they allow, later screen steps in this app run without asking. End your turn and wait for their answer, which comes as your next message. If they allow, Hide does this step itself; then run `hide app read` to check the result. If they say they will do it themselves, do not retry."
                );
            } else if result["takeover"]["asked"] == "failed" {
                let _ = writeln!(
                    out,
                    "screen: Hide could not ask the operator to let it use the real mouse for this step, so nothing will be done. Tell the operator plainly what needs doing by hand; never retry the step yourself."
                );
            } else {
                let _ = writeln!(
                    out,
                    "screen: Hide asked the operator in its screen mini to let it use the real mouse in this app for this conversation (request {id}); once they allow, later screen steps in this app run without asking. Their answer does not come to you as a message. Tell the operator plainly what you are waiting for, then run `hide app read` after a minute or so: its `screen step` line says asking, running, done, unconfirmed, stopped, failed, declined or expired. Never retry the step yourself."
                );
            }
        }
    }
    if let Some(found) = result.get("found")
        && found.is_object()
    {
        let role = found["role"].as_str().unwrap_or("");
        let name = found["name"].as_str().unwrap_or("");
        let _ = write!(out, "found at the place: {role} {name:?}");
        if let Some(entry) = found["entry"].as_str() {
            let _ = write!(out, " in {entry:?}");
        }
        out.push('\n');
    }
    screen_line(&mut out, result);
    if let Some(read) = result.get("read") {
        let cut: Vec<String> = read["dropped"]
            .as_object()
            .map(|dropped| {
                dropped
                    .iter()
                    .filter_map(|(why, count)| Some(format!("{why} {}", count.as_u64()?)))
                    .collect()
            })
            .unwrap_or_default();
        let lists: Vec<String> = read["lists"]
            .as_array()
            .map(|lists| {
                lists
                    .iter()
                    .map(|list| {
                        let role = list["role"].as_str().unwrap_or("list");
                        let shown = list["shown"].as_u64().unwrap_or(0);
                        match list["total"].as_u64() {
                            Some(total) => format!("{role} {shown} of {total} rows"),
                            None => format!("{role} {shown} loaded rows"),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        if read["complete"].as_bool() == Some(false) || !cut.is_empty() || !lists.is_empty() {
            let mut parts = Vec::new();
            if read["complete"].as_bool() == Some(false) {
                parts.push("tree not read to its end".to_owned());
            }
            if !cut.is_empty() {
                parts.push(format!("left out: {}", cut.join(", ")));
            }
            if !lists.is_empty() {
                parts.push(format!("partly read: {}", lists.join(", ")));
            }
            let _ = writeln!(out, "read cut: {}", parts.join("; "));
        }
        let app = read["app"]["name"].as_str().unwrap_or("");
        let title = read["window"]["title"].as_str().unwrap_or("");
        let wid = read["window"]["id"].as_str().unwrap_or("");
        let rid = read["readId"].as_str().unwrap_or("");
        let _ = writeln!(out, "window: {app} · {title} ({wid}, {rid})");
        if let Some(url) = read["window"]["url"].as_str()
            && !url.is_empty()
        {
            let _ = writeln!(out, "url: {url}");
        }
        if let Some(focus) = read.get("focus")
            && focus.is_object()
        {
            let fref = focus["ref"].as_str().unwrap_or("");
            let frole = focus["role"].as_str().unwrap_or("");
            let fname = focus["name"].as_str().unwrap_or("");
            let fval = focus["value"].as_str().unwrap_or("");
            let _ = writeln!(out, "focus: {frole} {fref} {fname:?} = {fval:?}");
        }
        if let Some(pieces) = read["pieces"].as_array() {
            for piece in pieces {
                let depth = piece["depth"].as_u64().unwrap_or(0).min(8) as usize;
                let role = piece["role"].as_str().unwrap_or("");
                let _ = write!(out, "{}{role}", "  ".repeat(depth));
                if let Some(r) = piece["ref"].as_str() {
                    let _ = write!(out, " {r}");
                }
                if let Some(text) = piece["text"].as_str()
                    && !text.is_empty()
                {
                    let _ = write!(out, " {text:?}");
                }
                if let Some(value) = piece["value"].as_str()
                    && !value.is_empty()
                {
                    let _ = write!(out, " = {value:?}");
                }
                if let Some(states) = piece["states"].as_array()
                    && !states.is_empty()
                {
                    let joined: Vec<&str> = states.iter().filter_map(Value::as_str).collect();
                    if !joined.is_empty() {
                        let _ = write!(out, " ({})", joined.join(","));
                    }
                }
                if piece["visible"].as_bool() == Some(false) {
                    out.push_str(" [off screen]");
                }
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_every_app_act_subcommand_and_builds_host_frame() {
        let read = parse(words(&["read", "--app", "캘린더", "--json"]).iter()).unwrap();
        assert!(read.json);
        assert_eq!(
            read.command.host_frame(
                "h1:p1",
                Some(&hide_core::DeskCallerConversation {
                    thread: 7,
                    picked: Some(hide_core::DeskPicked {
                        app: "Slack".to_owned(),
                        pid: 42,
                        window_id: "w-9".to_owned(),
                        title: "DM".to_owned(),
                    }),
                    turn: Some(31),
                })
            ),
            json!({
                "conversationId": "thread:7",
                "threadId": 7,
                "turn": 31,
                "picked": {"app": "Slack", "pid": 42, "windowId": "w-9", "title": "DM"},
                "target": {"app": "캘린더"},
                "action": {"kind": "read"},
            })
        );

        let fill = parse(words(&["fill", "@s1:e2", "--", "--leading-dash"]).iter()).unwrap();
        assert_eq!(
            fill.command.action,
            AppActAction::Fill {
                r#ref: "@s1:e2".to_owned(),
                text: "--leading-dash".to_owned(),
                replace: false,
                append: false,
            }
        );
        // `--replace` reaches the desktop host only when it was given, and only on `fill`.
        let replace = parse(words(&["fill", "@s1:e2", "새 글", "--replace"]).iter()).unwrap();
        assert_eq!(
            replace.command.host_frame("pane:1", None)["action"],
            json!({"kind": "fill", "ref": "@s1:e2", "text": "새 글", "replace": true})
        );
        assert_eq!(
            fill.command.host_frame("pane:1", None)["action"],
            json!({"kind": "fill", "ref": "@s1:e2", "text": "--leading-dash"})
        );
        assert!(parse(words(&["type", "새 글", "--replace"]).iter()).is_err());
        // `--append` likewise, and never beside `--replace`.
        let append = parse(words(&["fill", "@s1:e2", "새 글", "--append"]).iter()).unwrap();
        assert_eq!(
            append.command.host_frame("pane:1", None)["action"],
            json!({"kind": "fill", "ref": "@s1:e2", "text": "새 글", "append": true})
        );
        assert!(
            parse(words(&["fill", "@s1:e2", "새 글", "--append", "--replace"]).iter()).is_err()
        );
        assert!(parse(words(&["type", "새 글", "--append"]).iter()).is_err());

        let note = parse(words(&["note", "the + button opens a box", "--app", "Calendar"]).iter())
            .unwrap();
        assert_eq!(
            note.command.host_frame("pane:1", None),
            json!({
                "conversationId": "pane:1",
                "target": {"app": "Calendar"},
                "action": {"kind": "note", "text": "the + button opens a box"},
            })
        );
        assert!(note.command.valid() && !note.command.acts());

        let click = parse(words(&["click", "@e3", "--window", "w-10"]).iter()).unwrap();
        assert_eq!(
            click.command.target,
            Some(AppTarget {
                app: None,
                window_id: Some("w-10".to_owned()),
            })
        );

        let scroll_dir = parse(words(&["scroll", "down", "--amount", "5"]).iter()).unwrap();
        assert_eq!(
            scroll_dir.command.action,
            AppActAction::Scroll {
                direction: Some("down".to_owned()),
                r#ref: None,
                amount: Some(5),
            }
        );

        let scroll_ref = parse(words(&["scroll", "@s1:e9"]).iter()).unwrap();
        assert_eq!(
            scroll_ref.command.action,
            AppActAction::Scroll {
                direction: None,
                r#ref: Some("@s1:e9".to_owned()),
                amount: None,
            }
        );

        let typed = parse(words(&["type", "hello", "--ref", "@s1:e2"]).iter()).unwrap();
        assert_eq!(
            typed.command.action,
            AppActAction::Type {
                text: "hello".to_owned(),
                r#ref: Some("@s1:e2".to_owned()),
            }
        );

        let pressed = parse(words(&["press", "escape"]).iter()).unwrap();
        assert_eq!(
            pressed.command.action,
            AppActAction::Press {
                key: "escape".to_owned(),
                r#ref: None,
                is_final: false,
            }
        );

        // Sending is the operator's own this round: there is no command for it.
        assert!(parse(words(&["submit"]).iter()).is_err());
        assert!(!USAGE.contains("submit"));
    }

    #[test]
    fn type_refuses_a_line_break_and_scroll_an_amount_out_of_range() {
        for text in ["one\ntwo", "one\rtwo", "one\u{2028}two", "one\u{2029}two"] {
            let refused = parse(words(&["type", text]).iter()).unwrap_err();
            assert!(refused.contains("hide app fill"), "{refused}");
            let command = AppActCommand {
                target: None,
                action: AppActAction::Type {
                    text: text.to_owned(),
                    r#ref: None,
                },
            };
            assert!(!command.valid(), "{text:?}");
        }
        assert!(parse(words(&["fill", "@s1:e2", "one\ntwo"]).iter()).is_ok());
        assert!(parse(words(&["type", "one\ttwo"]).iter()).is_err());
        // An amount out of range is refused, never clamped: the parser takes the contract's whole number, the command refuses it before sending.
        for amount in ["0", "51", "999"] {
            let parsed = parse(words(&["scroll", "down", "--amount", amount]).iter()).unwrap();
            assert!(!parsed.command.valid(), "{amount}");
        }
        assert!(AMOUNT_RANGE.contains(&MAX_SCROLL_AMOUNT.to_string()));
    }

    #[test]
    fn caps_text_in_bytes_and_refuses_a_blank_app() {
        // 6,000 Korean characters are 18,000 bytes: past the cap whatever the character count.
        let long = "가".repeat(6_000);
        let refused = parse(words(&["fill", "@s1:e2", &long]).iter()).unwrap_err();
        assert!(refused.contains("16000 bytes"), "{refused}");
        assert!(parse(words(&["fill", "@s1:e2", &"가".repeat(5_000)]).iter()).is_ok());
        let command = AppActCommand {
            target: None,
            action: AppActAction::Fill {
                r#ref: "@s1:e2".to_owned(),
                text: long,
                replace: false,
                append: false,
            },
        };
        assert!(!command.valid());
        let bell = AppActCommand {
            target: None,
            action: AppActAction::Fill {
                r#ref: "@s1:e2".to_owned(),
                text: "a\u{7}b".to_owned(),
                replace: false,
                append: false,
            },
        };
        assert!(!bell.valid());
        // A line about an app is one short line, counted in characters.
        assert!(parse(words(&["note", &"가".repeat(MAX_NOTE_CHARS)]).iter()).is_ok());
        for line in ["", " ", "two\nlines", &"가".repeat(MAX_NOTE_CHARS + 1)] {
            let refused = parse(words(&["note", line]).iter()).unwrap_err();
            assert!(refused.contains("one short line"), "{refused}");
            let command = AppActCommand {
                target: None,
                action: AppActAction::Note {
                    text: line.to_owned(),
                },
            };
            assert!(!command.valid());
        }
        assert!(parse(words(&["note", "a line", "--ref", "@s1:e2"]).iter()).is_err());
        assert!(parse(words(&["read", "--app", "  "]).iter()).is_err());
        let trimmed = parse(words(&["read", "--app", " Slack "]).iter()).unwrap();
        assert_eq!(
            trimmed
                .command
                .target
                .and_then(|target| target.app)
                .as_deref(),
            Some("Slack")
        );
    }

    #[test]
    fn an_act_whose_answer_was_lost_is_unconfirmed_never_retried_blind() {
        for error in [HostCallError::TimedOut, HostCallError::Unreachable] {
            let (code, next) = refusal(error, true);
            assert_eq!(code, "unconfirmed");
            assert!(next.contains("hide app read"), "{next}");
        }
        assert_eq!(refusal(HostCallError::TimedOut, false).0, "timed_out");
        assert_eq!(refusal(HostCallError::Busy, true).0, "busy");
        let click = parse(words(&["click", "@s1:e3"]).iter()).unwrap();
        let read = parse(words(&["read"]).iter()).unwrap();
        assert!(click.command.acts() && !read.command.acts());
        assert!(ACT_UNKNOWN.contains("hide app read") && !ACT_UNKNOWN.contains("retry"));
    }

    #[test]
    fn rejects_invalid_refs_and_unknown_verbs() {
        assert!(parse(words(&["click", "e3"]).iter()).is_err());
        assert!(parse(words(&["fill", "1", "hi"]).iter()).is_err());
        assert!(parse(words(&["scroll", "sideways"]).iter()).is_err());
        assert!(parse(words(&["type", ""]).iter()).is_err());
        assert!(parse(words(&["unknown"]).iter()).is_err());
    }

    #[test]
    fn formats_ok_and_needs_physical_results_for_agents() {
        let ok = json!({
            "status": "ok",
            "changed": true,
            "via": "set_value",
            "observed": "field value verified",
            "read": {
                "readId": "r-2",
                "app": {"name": "Slack"},
                "window": {"id": "w-1", "title": "Self DM", "url": null},
                "focus": {"ref": "@s2:e2", "role": "field", "name": "Message", "value": "안녕"},
                "pieces": [
                    {"role": "field", "text": "Message", "value": "안녕", "depth": 1, "ref": "@s2:e2", "visible": true}
                ]
            }
        });
        let text = format_result(&ok);
        assert_eq!(
            format_result(&json!({"status": "noted", "changed": false, "app": "Calendar"})),
            "status: noted for Calendar; the next hotkey conversation over it starts with this line\n"
        );
        assert!(text.contains("status: ok  changed: true  via: set_value"));
        assert!(!text.contains("read cut"), "{text}");
        let mut cut = ok.clone();
        cut["read"]["complete"] = json!(true);
        cut["read"]["dropped"] = json!({"bytes": 12});
        cut["read"]["lists"] =
            json!([{"role": "list", "shown": 40, "total": 900, "range": "complete"}]);
        assert!(
            format_result(&cut)
                .contains("read cut: left out: bytes 12; partly read: list 40 of 900 rows"),
            "{}",
            format_result(&cut)
        );
        assert!(text.contains("window: Slack · Self DM (w-1, r-2)"));
        assert!(text.contains("field @s2:e2 \"Message\" = \"안녕\""));

        let phys = json!({
            "status": "needs_physical",
            "changed": false,
            "reason": "no_background_action",
            "message": "physical click needed",
            "physical": {
                "kind": "click",
                "label": "Emoji",
                "point": {"x": 420, "y": 680, "unit": "point"}
            },
            "read": {
                "readId": "r-3",
                "app": {"name": "Slack"},
                "window": {"id": "w-1", "title": "Self DM", "url": null},
                "focus": null,
                "pieces": []
            }
        });
        let phys_text = format_result(&phys);
        assert!(
            phys_text
                .contains("status: needs_physical  changed: false  reason: no_background_action")
        );
        assert!(phys_text.contains("physical: click \"Emoji\" at (420, 680 point)"));
        assert!(!phys_text.contains("screen:"));
    }

    /// Mission-156 takeover T1 and review O1: a held screen request is
    /// asked on the caller's thread once and that agent waits for its next
    /// message; a pane's agent, or one whose thread refused the question, is
    /// told the answer comes in the mini and to read again, never to retry.
    #[test]
    fn a_screen_request_is_asked_on_the_thread_and_the_agent_waits() {
        let held = || {
            json!({
                "status": "needs_physical",
                "changed": false,
                "reason": "no_background_action",
                "message": "physical click needed",
                "physical": {"kind": "click", "label": "Search", "point": {"x": 1, "y": 2, "unit": "point"}},
                "takeover": {"id": "p-1", "line": "KakaoTalk: press Search"},
            })
        };
        let mut asked = Vec::new();
        let mut result = held();
        result["takeover"]["language"] = json!("ko");
        let noted = ask_for_screen(&mut result, true, |id, question| {
            assert_eq!(
                question.language,
                Some(hide_core::InterfaceLanguage::Korean)
            );
            asked.push((id.to_owned(), question.line));
            Ok(json!({"thread": 4, "item": 9}))
        });
        assert_eq!(noted, Some(("p-1".to_owned(), "thread")));
        assert_eq!(
            asked,
            [("p-1".to_owned(), "KakaoTalk: press Search".to_owned())]
        );
        assert!(result["takeover"].get("language").is_none());
        let text = format_result(&result);
        assert!(text.contains("request p-1"), "{text}");
        assert!(text.contains("comes as your next message"), "{text}");

        let mut late = held();
        let noted = ask_for_screen(&mut late, true, |_, question| {
            assert_eq!(question.language, None);
            Err("desk_ask_unsaved".into())
        });
        assert_eq!(
            noted,
            Some(("p-1".to_owned(), "thread")),
            "a card late to disk still stands"
        );

        let mut refused = held();
        let noted = ask_for_screen(&mut refused, true, |_, _| Err("desk_not_running".into()));
        assert_eq!(noted, Some(("p-1".to_owned(), "mini")));
        let mut pane = held();
        let noted = ask_for_screen(&mut pane, false, |_, _| {
            panic!("a pane has no thread to ask")
        });
        assert_eq!(noted, Some(("p-1".to_owned(), "mini")));
        for result in [refused, pane] {
            let text = format_result(&result);
            assert!(text.contains("does not come to you as a message"), "{text}");
            assert!(text.contains("Never retry"), "{text}");
        }
        // Review S5: a thread that could not be asked for any other reason
        // leaves no screen to decide in its place.
        let mut lost = held();
        let noted = ask_for_screen(
            &mut lost,
            true,
            |_, _| Err("desk_thread_unavailable".into()),
        );
        assert_eq!(noted, Some(("p-1".to_owned(), "failed")));
        let text = format_result(&lost);
        assert!(text.contains("could not ask the operator"), "{text}");
        assert!(text.contains("never retry"), "{text}");

        // Operator decision: typing and keys are the operator's own; no request is held.
        let send = json!({"status": "needs_physical", "reason": "no_background_action", "physical": {"kind": "type", "label": "Message"}});
        let text = format_result(&send);
        assert!(text.contains("does not type or press keys"), "{text}");

        let mut ok = json!({"status": "ok", "changed": true, "takeover": {"id": "p-2"}});
        assert_eq!(
            ask_for_screen(&mut ok, true, |_, _| panic!(
                "only a needs_physical result asks"
            )),
            None
        );
        assert!(ok["takeover"].get("asked").is_none());

        let after = json!({"status": "ok", "changed": true, "via": "read", "observed": "", "screen": {"outcome": "stopped", "did": "typed 3 of 9 characters"}});
        assert!(format_result(&after).contains("screen step: stopped · typed 3 of 9 characters"));
    }

    /// A step that is hard to undo is asked on the caller's thread with the
    /// card's own words, which the caller is never handed back, and its
    /// caller is told to wait, that Hide makes it, and when it may say so.
    #[test]
    fn a_hard_to_undo_step_is_asked_with_its_words_and_the_agent_waits() {
        let held = || {
            json!({
                "status": "needs_confirm",
                "changed": false,
                "message": "This step is hard to undo",
                "confirm": {"kind": "send", "label": "전송"},
                "takeover": {
                    "id": "s-4-a",
                    "line": "카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?",
                    "confirm": {"text": "첫 줄\n\n둘째 줄", "note": "", "yes": "보내기"},
                },
            })
        };
        let mut result = held();
        let mut asked = None;
        result["takeover"]["confirm"]["language"] = json!("ko");
        let noted = ask_for_screen(&mut result, true, |_, question| {
            assert_eq!(
                question.language,
                Some(hide_core::InterfaceLanguage::Korean)
            );
            asked = Some((question.line, question.confirm));
            Ok(json!({"thread": 4, "item": 9}))
        });
        assert_eq!(noted, Some(("s-4-a".to_owned(), "thread")));
        let (line, confirm) = asked.expect("asked");
        assert_eq!(line, "카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?");
        let confirm = confirm.expect("the card's words");
        assert_eq!(
            (confirm.text.as_str(), confirm.yes.as_str()),
            ("첫 줄\n\n둘째 줄", "보내기")
        );
        assert!(result["takeover"].get("confirm").is_none());
        let text = format_result(&result);
        assert!(
            text.starts_with("status: needs_confirm  changed: false  step: send \"전송\""),
            "{text}"
        );
        assert!(
            text.contains("comes as your next message")
                && text.contains("`done` means Hide pressed it once"),
            "{text}"
        );

        let mut pane = held();
        assert_eq!(
            ask_for_screen(&mut pane, false, |_, _| panic!("a pane has no thread")),
            Some(("s-4-a".to_owned(), "mini"))
        );
        assert!(format_result(&pane).contains("does not come to you as a message"));

        // A card whose words do not read is asked nowhere, never without them.
        for confirm in [json!(null), json!({"text": "x"})] {
            let mut unread = held();
            unread["takeover"]["confirm"] = confirm;
            assert_eq!(
                ask_for_screen(&mut unread, true, |_, _| panic!("asked without its words")),
                Some(("s-4-a".to_owned(), "failed"))
            );
            assert!(format_result(&unread).contains("nothing will be done"));
        }
        // The same step while it waits, or the app's own question about it.
        let waits = json!({"status": "needs_confirm", "confirm": {"kind": "send"}, "screen": {"outcome": "asking", "did": "the operator has not answered yet"}});
        let text = format_result(&waits);
        assert!(
            text.contains("already waits") && text.contains("screen step: asking"),
            "{text}"
        );
    }

    #[test]
    fn a_click_at_a_place_names_its_picture_and_a_screenshot_acts_on_nothing() {
        let at = parse(
            words(&[
                "click",
                "--xy",
                "120",
                "48.5",
                "--screenshot",
                "shot-1",
                "--why",
                "open the channel",
            ])
            .iter(),
        )
        .unwrap();
        assert_eq!(
            json!(at.command.action),
            json!({"kind": "click", "xy": {"x": 120.0, "y": 48.5}, "shot": "shot-1", "why": "open the channel"})
        );
        assert!(at.command.valid() && at.command.acts());
        // A place needs its picture, and a ref takes neither.
        for wrong in [
            &["click", "--xy", "1", "2"][..],
            &["click", "--screenshot", "shot-1"],
            &["click", "@e1", "--xy", "1", "2", "--screenshot", "shot-1"],
            &["click", "--xy", "inf", "2", "--screenshot", "shot-1"],
            &["click", "--xy", "1", "--screenshot", "shot-1"],
            &["screenshot", "@e1"],
            &["read", "--xy", "1", "2"],
        ] {
            assert!(parse(words(wrong).iter()).is_err(), "{wrong:?}");
        }
        let shot = parse(words(&["screenshot", "--app", "Slack"]).iter()).unwrap();
        assert_eq!(json!(shot.command.action), json!({"kind": "screenshot"}));
        assert!(shot.command.valid() && !shot.command.acts());
        let both: AppActCommand = serde_json::from_value(json!({"action": {"kind": "click", "ref": "@e1", "xy": {"x": 1.0, "y": 2.0}, "shot": "s"}})).unwrap();
        assert!(!both.valid());
        let text = format_result(
            &json!({"status": "screenshot", "changed": false, "id": "shot-1", "path": "/tmp/shot-1.jpg", "width": 800, "height": 600, "app": "Slack", "windowId": "w-1", "windowTitle": "t"}),
        );
        let told = format_result(
            &json!({"status": "screenshot", "changed": false, "id": "shot-2", "path": "/tmp/shot-2.jpg", "width": 8, "height": 6, "app": "A", "windowId": "w-1", "windowTitle": "t", "screen": {"id": "s-1", "outcome": "stopped", "did": "stopped by the operator"}}),
        );
        assert!(told.contains("screen step: stopped"), "{told}");
        let found = format_result(
            &json!({"status": "ok", "changed": true, "via": "ax_press", "observed": "x", "attempts": [], "found": {"role": "treeitem", "name": "random", "entry": "Channels"}}),
        );
        assert!(
            found.contains("found at the place: treeitem \"random\" in \"Channels\""),
            "{found}"
        );
        assert!(
            text.contains("/tmp/shot-1.jpg")
                && text.contains("800x600")
                && text.contains("--screenshot shot-1 --window w-1"),
            "{text}"
        );
    }

    #[test]
    fn only_a_press_takes_the_agents_own_word_that_it_is_final() {
        let click = parse(words(&["click", "@s1:e3", "--final"]).iter()).unwrap();
        assert_eq!(
            json!(click.command.action),
            json!({"kind": "click", "ref": "@s1:e3", "final": true})
        );
        let press = parse(words(&["press", "cmd+d", "--final"]).iter()).unwrap();
        assert_eq!(
            json!(press.command.action),
            json!({"kind": "press", "key": "cmd+d", "final": true})
        );
        assert_eq!(
            json!(
                parse(words(&["press", "tab"]).iter())
                    .unwrap()
                    .command
                    .action
            ),
            json!({"kind": "press", "key": "tab"})
        );
        assert!(parse(words(&["scroll", "down", "--final"]).iter()).is_err());
        assert!(parse(words(&["fill", "@s1:e3", "x", "--final"]).iter()).is_err());
    }
}
