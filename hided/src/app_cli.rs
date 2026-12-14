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
     hide app fill <ref> <text> [--app <name>] [--window <id>] [--json]\n\
     hide app click <ref> [--app <name>] [--window <id>] [--json]\n\
     hide app scroll (up|down|left|right|<ref>) [--amount <n>] [--app <name>] [--window <id>] [--json]\n\
     hide app type <text> [--ref <ref>] [--app <name>] [--window <id>] [--json]\n\
     hide app press <key> [--ref <ref>] [--app <name>] [--window <id>] [--json]\n\
     hide app submit [<ref>] [--app <name>] [--window <id>] [--json]";

pub const NOTE: &str = "These commands act on another desktop app's window through Hide's desktop host (macOS and Windows): by default the window picked with the hotkey, or the frontmost window of `--app <name>`. Element refs are valid only for the latest read; every action re-reads the window. Use `fill` to put text in a box and stop there; use `submit` only when the operator's latest message explicitly asked to send.";

/// The desktop host's call for `hide app` (`ACT_PATH`, `desktop/src/main/ask/act/contract.ts`).
const HOST_PATH: &str = "/app-act";
/// How long one act waits for the desktop host: above its own deadline
/// (`ACT_DEADLINE_MS`, 14 s) and its socket's (`ACT_SOCKET_MS`, 16 s).
const HOST_TIMEOUT: Duration = Duration::from_secs(18);
/// The most of one act's answer read: a capped re-read and its attempts.
const MAX_ANSWER_BYTES: u64 = 512 * 1024;

/// Maximum text length accepted for `fill` / `type` (matches `ACT_MAX_TEXT_CHARS`).
pub const MAX_TEXT_CHARS: usize = 16_000;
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
    },
    Click {
        r#ref: String,
    },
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
    },
    Submit {
        #[serde(skip_serializing_if = "Option::is_none")]
        r#ref: Option<String>,
    },
}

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
                && !valid_text(app)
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
            AppActAction::Read => true,
            AppActAction::Fill { r#ref, text } => {
                valid_ref(r#ref) && text.chars().count() <= MAX_TEXT_CHARS
            }
            AppActAction::Click { r#ref } => valid_ref(r#ref),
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
                    && text.chars().count() <= MAX_TEXT_CHARS
                    && r#ref.as_deref().is_none_or(valid_ref)
            }
            AppActAction::Press { key, r#ref } => {
                valid_text(key) && key.len() <= 64 && r#ref.as_deref().is_none_or(valid_ref)
            }
            AppActAction::Submit { r#ref } => r#ref.as_deref().is_none_or(valid_ref),
        }
    }

    pub fn is_submit(&self) -> bool {
        matches!(self.action, AppActAction::Submit { .. })
    }

    /// Builds the `POST /app-act` JSON frame sent to the desktop host.
    pub fn host_frame(&self, conversation_id: &str, thread_id: Option<u64>) -> Value {
        let mut frame = json!({
            "conversationId": conversation_id,
            "action": self.action,
        });
        if let Some(thread) = thread_id {
            frame["threadId"] = json!(thread);
        }
        if let Some(target) = &self.target
            && !target.is_empty()
        {
            frame["target"] = json!(target);
        }
        frame
    }
}

/// Hands one `hide app` command, run in `conversation_id` (and Hide Bot
/// thread `thread_id`, when the caller is one), to this machine's desktop
/// host and returns its `ActResult`; a `submit` is logged with the
/// conversation it was asked in, whatever its result (A4).
pub fn forward(
    control: &BrowserControl,
    command: &AppActCommand,
    conversation_id: &str,
    thread_id: Option<u64>,
) -> Result<Value, Failure> {
    let frame = command.host_frame(conversation_id, thread_id);
    let answer = control.host_call(HOST_PATH, &frame, HOST_TIMEOUT, MAX_ANSWER_BYTES);
    if command.is_submit() {
        let result = answer.as_ref().ok();
        hide_core::diagnostic!(json!({
            "component": "ask_act",
            "kind": "app.submit",
            "conversation_id": conversation_id,
            "thread_id": thread_id,
            "status": result.map_or(json!("no_answer"), |result| result["status"].clone()),
            "changed": result.map(|result| result["changed"].clone()),
            "via": result.map(|result| result["via"].clone()),
            "code": result.map(|result| result["code"].clone()),
            "reason": result.map(|result| result["reason"].clone()),
        }));
    }
    answer.map_err(refusal)
}

/// What a `hide app` caller is told when the desktop host gave no answer.
fn refusal(error: HostCallError) -> Failure {
    match error {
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
    let mut app: Option<String> = None;
    let mut window_id: Option<String> = None;
    let mut amount: Option<u32> = None;
    let mut ref_opt: Option<String> = None;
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
            "--app" if app.is_none() => {
                let value = args.next().filter(|v| valid_text(v)).ok_or(USAGE)?;
                app = Some(value.clone());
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
            "--ref" if ref_opt.is_none() => {
                let value = args.next().filter(|v| valid_ref(v)).ok_or(USAGE)?;
                ref_opt = Some(value.clone());
            }
            other if other.starts_with("--") => return Err(USAGE.to_owned()),
            other => words.push(other),
        }
    }

    let action = match verb {
        "read" if words.is_empty() && amount.is_none() && ref_opt.is_none() => AppActAction::Read,
        "fill"
            if words.len() == 2 && amount.is_none() && ref_opt.is_none() && valid_ref(words[0]) =>
        {
            AppActAction::Fill {
                r#ref: words[0].to_owned(),
                text: words[1].to_owned(),
            }
        }
        "click"
            if words.len() == 1 && amount.is_none() && ref_opt.is_none() && valid_ref(words[0]) =>
        {
            AppActAction::Click {
                r#ref: words[0].to_owned(),
            }
        }
        "scroll" if words.len() == 1 && ref_opt.is_none() => {
            let target = words[0];
            if matches!(target, "up" | "down" | "left" | "right") {
                AppActAction::Scroll {
                    direction: Some(target.to_owned()),
                    r#ref: None,
                    amount: amount.map(|n| n.clamp(1, MAX_SCROLL_AMOUNT)),
                }
            } else if valid_ref(target) {
                AppActAction::Scroll {
                    direction: None,
                    r#ref: Some(target.to_owned()),
                    amount: amount.map(|n| n.clamp(1, MAX_SCROLL_AMOUNT)),
                }
            } else {
                return Err(USAGE.to_owned());
            }
        }
        "type" if words.len() == 1 && !words[0].is_empty() && amount.is_none() => {
            AppActAction::Type {
                text: words[0].to_owned(),
                r#ref: ref_opt,
            }
        }
        "press" if words.len() == 1 && valid_text(words[0]) && amount.is_none() => {
            AppActAction::Press {
                key: words[0].to_owned(),
                r#ref: ref_opt,
            }
        }
        "submit" if words.len() <= 1 && amount.is_none() && ref_opt.is_none() => {
            let r#ref = match words.first().copied() {
                Some(word) if valid_ref(word) => Some(word.to_owned()),
                Some(_) => return Err(USAGE.to_owned()),
                None => None,
            };
            AppActAction::Submit { r#ref }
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
    let mut credential = match crate::workspace_cli::Credential::acquire(env) {
        Ok(credential) => credential,
        Err(reason) => return refusal(&reason, crate::cli::bootstrap_next_action(&reason)),
    };
    let answer = match crate::workspace_cli::request_app_act(&mut credential, &cli.command) {
        Ok(answer) => answer,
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

/// The desktop host holds a screen request for a `needs_physical` result
/// (`takeover.id`, `desktop/src/main/ask/physical/`) and shows its mini;
/// `ask` raises the same request as the caller's thread question, so the
/// operator can answer it in Needs You and on the phone as well (none for a
/// caller with no thread). The result says where it was asked: `thread`, or
/// `mini` alone for a pane's agent or when the thread refused it (logged).
pub(crate) fn ask_for_screen(
    result: &mut Value,
    thread: bool,
    ask: impl FnOnce(&str, &str) -> Result<Value, String>,
) -> Option<(String, &'static str)> {
    if result["status"] != "needs_physical" {
        return None;
    }
    let id = result["takeover"]["id"].as_str()?.to_owned();
    let line = result["takeover"]["line"].as_str().unwrap_or("").to_owned();
    let asked = if !thread {
        "mini"
    } else {
        match ask(&id, &line) {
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
                "mini"
            }
        }
    };
    result["takeover"]["asked"] = json!(asked);
    Some((id, asked))
}

/// The desktop host's path for a screen request's news from `hided`
/// (`desktop/src/main/ask/physical/`, `SCREEN_PATH`).
const SCREEN_PATH: &str = "/app-screen";
/// The host answers a screen note at once; the wait only bounds a stuck window.
const SCREEN_TIMEOUT: Duration = Duration::from_secs(5);
const SCREEN_ANSWER_BYTES: u64 = 1024;

/// Tells the desktop host where request `id` was asked (`thread` or `mini`),
/// so its mini waits for the thread's card or answers alone, never guessing.
pub fn tell_host_asked(control: &BrowserControl, id: &str, asked: &str) {
    note_host(control, &json!({"id": id, "asked": asked}));
}

/// Hands the desktop host how a screen question settled
/// (`Core::on_screen_answer`): it runs the step on an allow and drops it
/// otherwise; a request it no longer holds (the app restarted) reaches the
/// thread's conversation as expired, and is logged here.
pub fn tell_host_answer(control: &BrowserControl, answer: &hide_core::ScreenAnswer) {
    note_host(
        control,
        &json!({"id": answer.id, "thread": answer.thread, "answer": {"allow": answer.allow, "how": answer.how}}),
    );
}

/// Waits before trying a screen note again when the host was busy or did not
/// answer; past them the note is lost and logged (review S6).
const SCREEN_RETRY_MS: [u64; 3] = [500, 1_000, 2_000];

fn note_host(control: &BrowserControl, body: &Value) {
    let mut known = control
        .host_call(SCREEN_PATH, body, SCREEN_TIMEOUT, SCREEN_ANSWER_BYTES)
        .map(|answer| answer["known"] == true);
    // A host that answered, knowing the request or not, is not asked again.
    for wait in SCREEN_RETRY_MS {
        if known.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(wait));
        known = control
            .host_call(SCREEN_PATH, body, SCREEN_TIMEOUT, SCREEN_ANSWER_BYTES)
            .map(|answer| answer["known"] == true);
    }
    if known != Ok(true) {
        hide_core::diagnostic!(json!({
            "component": "ask_act",
            "kind": "app.screen_note_lost",
            "request": body["id"],
            "reached": known.is_ok(),
        }));
    }
}

/// Formats an `ok` or `needs_physical` `ActResult` as concise text an agent can read directly.
pub(crate) fn format_result(result: &Value) -> String {
    let mut out = String::new();
    let status = result["status"].as_str().unwrap_or("unknown");
    let changed = result["changed"].as_bool().unwrap_or(false);
    if status == "ok" {
        let via = result["via"].as_str().unwrap_or("");
        let observed = result["observed"].as_str().unwrap_or("");
        let _ = writeln!(out, "status: ok  changed: {changed}  via: {via}");
        if !observed.is_empty() {
            let _ = writeln!(out, "observed: {observed}");
        }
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
        if let Some(id) = result["takeover"]["id"].as_str() {
            if result["takeover"]["asked"] == "thread" {
                let _ = writeln!(
                    out,
                    "screen: Hide asked the operator to let it use the real mouse and keyboard for this step (request {id}). End your turn and wait for their answer, which comes as your next message. If they allow, Hide does this step itself; then run `hide app read` to check the result. If they say they will do it themselves, do not retry."
                );
            } else {
                let _ = writeln!(
                    out,
                    "screen: Hide asked the operator in its screen mini to let it use the real mouse and keyboard for this step (request {id}); their answer does not come to you as a message. Tell the operator plainly what you are waiting for, then run `hide app read` after a minute or so: its `screen step` line says asking, running, done, stopped, failed or declined. Never retry the step yourself."
                );
            }
        }
    }
    if let Some(screen) = result.get("screen")
        && screen.is_object()
    {
        let outcome = screen["outcome"].as_str().unwrap_or("");
        let did = screen["did"].as_str().unwrap_or("");
        let _ = writeln!(out, "screen step: {outcome} · {did}");
    }
    if let Some(read) = result.get("read") {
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
            read.command.host_frame("thread:7", Some(7)),
            json!({
                "conversationId": "thread:7",
                "threadId": 7,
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
            }
        );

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
            }
        );

        let submit_key = parse(words(&["submit"]).iter()).unwrap();
        assert!(submit_key.command.is_submit());
        assert_eq!(
            submit_key.command.action,
            AppActAction::Submit { r#ref: None }
        );

        let submit_ref = parse(words(&["submit", "@s1:e4"]).iter()).unwrap();
        assert_eq!(
            submit_ref.command.action,
            AppActAction::Submit {
                r#ref: Some("@s1:e4".to_owned()),
            }
        );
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
        assert!(text.contains("status: ok  changed: true  via: set_value"));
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
        let noted = ask_for_screen(&mut result, true, |id, line| {
            asked.push((id.to_owned(), line.to_owned()));
            Ok(json!({"thread": 4, "item": 9}))
        });
        assert_eq!(noted, Some(("p-1".to_owned(), "thread")));
        assert_eq!(
            asked,
            [("p-1".to_owned(), "KakaoTalk: press Search".to_owned())]
        );
        let text = format_result(&result);
        assert!(text.contains("request p-1"), "{text}");
        assert!(text.contains("comes as your next message"), "{text}");

        let mut late = held();
        let noted = ask_for_screen(&mut late, true, |_, _| Err("desk_ask_unsaved".into()));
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
}
