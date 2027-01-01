//! A phone's Hide Bot (PRD Hide Bot 2 B35-B37, B40, B46, B49): the `bots`
//! frame, and the phone's two requests on the threads, each the desktop
//! window's own way into the core. `bot_thread` is one `desk_thread_call`
//! (`read` a page, `list` a bot's older rows, `threads` its threads by when
//! each moved or by the words in them, `send` a post or a reply, an
//! answer to the bot's card among them) with the phone as its surface,
//! answered by `bot_thread_result` to this phone alone; `bot_seen` is the
//! desktop's `desk_thread_seen`. A call is taken only while the phone's
//! `bots` frame lists a bot (Hide Bot on) and, for `list` and a new post, only
//! for a bot it lists; a read's page and a list's rows reach the phone through
//! the core's phone whitelist (`hide_core::agent_state::phone::PhoneThreadPage`).
//! A send is an effect: claimed by its request id as a mission's answer is,
//! so a repeat of the same press, on this socket or another, reaches the core
//! once; a new post also carries its intent, which the core answers with the
//! thread the first one made. A post or a reply names the files the phone
//! uploaded for its box (`stages`, `uploads.rs`), which the desktop's own
//! send commits (`desk_thread_call::phone_send`) to a computer whose hello
//! says `sent_files`. `stop` is ■, answered with the message it gives back to
//! this phone alone, which leaves the conversation once the phone says its box
//! holds it (`stop_taken`), as with a window.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::projection::{PhoneBotTurns, PhoneBots};
use super::{InputState, Mobile, Reservation};
use hide_core::agent_state::phone::{
    PhoneThreadPage, PhoneThreadStopped, PhoneThreadsPage, rows_of_wire,
};
use hide_core::product_analytics::ActiveSurface;

pub(super) fn bots_frame(bots: &PhoneBots) -> Value {
    let mut frame = serde_json::to_value(bots).unwrap_or_else(|_| json!({}));
    frame["type"] = json!("bots");
    frame
}

/// What each running turn does now, beside the rows (`PhoneBotTurns`); a
/// bundle before it passes the frame by.
pub(super) fn turns_frame(turns: &PhoneBotTurns) -> Value {
    json!({"type": "bot_turns", "threads": turns.threads})
}

/// The calls a phone makes, and nothing else of a window's: no chips, no bot
/// settings, no taking a waiting post back; files only as the stages it
/// uploaded.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Call {
    Read {
        thread: u64,
        #[serde(default)]
        before: Option<u64>,
        #[serde(default)]
        after: Option<u64>,
    },
    List {
        bot: String,
        before: u64,
        #[serde(default)]
        since: Option<u64>,
    },
    Threads(Threads),
    /// The items of a thread whose words hold a term, newest first, which
    /// the phone steps through itself.
    Find {
        thread: u64,
        term: String,
    },
    Send(Box<Send>),
    /// `새 주제로 시작` in a bot room (mission-163), the desktop's own
    /// `topic`: settled by the core, which places one divider however often
    /// it is pressed.
    Topic {
        bot: String,
    },
    /// `3번 더` on a talk's last question (PRD bot-to-bot-talk 4), the
    /// desktop's own `talk_more`, settled by the core.
    TalkMore {
        thread: u64,
    },
    /// `다시 시도` on a thread that stopped, by its line of `확인할 것` (the
    /// desktop's own `retry`): pressed again after it went, it sends nothing.
    Retry {
        thread: u64,
        since: u64,
    },
    /// `지금 전달` on a waiting message its page says is `deliverable`
    /// (with-hide/hide#4185), the desktop's own `deliver`: the core gives a
    /// message once, so a repeat of the press is refused.
    Deliver {
        thread: u64,
        id: u64,
    },
    /// ■ on a thread's turn, the desktop's own `stop`: the core refuses a
    /// thread no screen shows, and pressed again it gives nothing more.
    Stop {
        thread: u64,
    },
    /// The words ■ gave this phone stand in its box (`stop_taken`).
    StopTaken {
        thread: u64,
        item: u64,
    },
    /// The answer to an approval card in a thread, one of the agent's own
    /// options or a refusal with its line: the desktop's `desk_approval`,
    /// judged by the core, whose refusal comes back.
    Approval {
        thread: u64,
        id: u64,
        #[serde(default)]
        option: Option<String>,
        #[serde(default)]
        text: Option<String>,
    },
}

/// A press of the person's that acts once however often its frame comes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Press {
    Message,
    /// An answer to an approval card.
    Answer,
}

impl Call {
    fn press(&self) -> Option<Press> {
        match self {
            // A question about a message is no press: it claims nothing.
            Call::Send(send) => (!send.known).then_some(Press::Message),
            Call::Approval { .. } => Some(Press::Answer),
            Call::Read { .. }
            | Call::List { .. }
            | Call::Threads(_)
            | Call::Find { .. }
            | Call::Topic { .. }
            | Call::Stop { .. }
            | Call::StopTaken { .. }
            | Call::TalkMore { .. }
            | Call::Retry { .. }
            | Call::Deliver { .. } => None,
        }
    }
}

/// A bot's threads as the core's `DeskThreadsRead` names them, with no
/// project filter, which the phone has none of.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Threads {
    bot: String,
    #[serde(default)]
    outside: bool,
    #[serde(default)]
    find: Option<String>,
    /// The `next` of the page before.
    #[serde(default)]
    from: Option<Value>,
    /// The `rev` of a page read earlier: only what changed after it.
    #[serde(default)]
    since: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Send {
    source: Option<String>,
    start: Option<Value>,
    continue_with: Option<String>,
    #[serde(default)]
    thread: Option<u64>,
    #[serde(default)]
    bot: Option<String>,
    text: String,
    #[serde(default)]
    ask: Option<u64>,
    #[serde(default)]
    way: Option<String>,
    #[serde(default)]
    intent: Option<String>,
    /// The files the phone uploaded for the box, by their stages.
    #[serde(default)]
    stages: Vec<String>,
    /// Talk mode's turn (mission-167): the post keeps its 🎤
    /// (`DeskThreadSend::spoken`). A phone sends it only to a computer
    /// whose hello says `spoken`, since one before it refuses the field.
    #[serde(default)]
    spoken: bool,
    /// Whether the message sent under `intent` was taken, asked by a phone
    /// whose link was lost as it sent it (mission-186): nothing is sent. A
    /// phone asks only a computer whose hello says `inputs`.
    #[serde(default)]
    known: bool,
    /// The bots the person picked with `@`, by id (PRD bot-to-bot-talk 3,
    /// `DeskThreadSend::to`); a phone sends it only to a computer whose
    /// hello says `bot_talk`.
    #[serde(default)]
    to: Vec<String>,
    /// Whether a thread's question was answered in its bot's main
    /// conversation (`DeskThreadSend::from_conversation`); a phone sends it
    /// only to a computer whose hello says `from_conversation`. A bundle
    /// from before it names no place, and its answer to a card counts as
    /// given there: a result told once too often costs less than one the
    /// operator waits for and never hears.
    #[serde(default)]
    from_conversation: Option<bool>,
}

/// What a phone's call asks the core: the call, or a send with the files
/// it uploaded, which goes as a window's send naming their stages.
enum CoreCall {
    Call(Box<hide_core::DeskThreadCall>),
    Files(Value),
}

/// What a `bot_thread` asks, judged against the bots the phone was sent:
/// the core's call, or why it goes no further.
fn core_call(call: &Call, bots: &PhoneBots) -> Result<CoreCall, &'static str> {
    if bots.bots.is_empty() {
        return Err("desk_off");
    }
    let listed = |bot: &str| bots.bot(bot).is_some();
    let value = match call {
        Call::Read {
            before: Some(_),
            after: Some(_),
            ..
        } => return Err("invalid_request"),
        Call::Read {
            thread,
            before,
            after,
        } => json!({"read": {"thread": thread, "before": before, "after":after}}),
        Call::List { bot, before, since } if listed(bot) => {
            json!({"list": {"bot": bot, "before": before, "since": since}})
        }
        Call::Threads(read) if listed(&read.bot) => json!({"threads": {
            "bot": read.bot, "place": if read.outside { "outside" } else { "room" },
            "find": read.find, "from": read.from, "since": read.since,
        }}),
        Call::Find { thread, term } => json!({"find": {"thread": thread, "term": term}}),
        Call::Topic { bot } if listed(bot) => json!({"topic": {"bot": bot}}),
        Call::TalkMore { thread } => json!({"talk_more": {"thread": thread}}),
        Call::Retry { thread, since } => {
            json!({"retry": {"thread": thread, "since": since}})
        }
        Call::Deliver { thread, id } => json!({"deliver": {"thread": thread, "id": id}}),
        Call::Stop { thread } => json!({"stop": {"thread": thread}}),
        Call::StopTaken { thread, item } => {
            json!({"stop_taken": {"thread": thread, "item": item}})
        }
        Call::Approval {
            thread,
            id,
            option,
            text,
        } => json!({"approval": {
            "thread": thread, "id": id, "option": option, "text": text,
        }}),
        Call::List { .. } | Call::Threads(_) | Call::Topic { .. } => return Err("gone"),
        Call::Send(send) => {
            if send
                .source
                .as_deref()
                .is_some_and(|source| source != "conversation")
                || send.start.is_some() && (send.thread.is_some() || send.source.is_some())
            {
                return Err("invalid_request");
            }
            // A card's answer names its thread, or the bot's conversation,
            // which holds cards of its own, and says how it was given.
            if send.ask.is_some() && send.thread.is_none() && send.source.is_none() {
                return Err("invalid_request");
            }
            if !matches!(send.way.as_deref(), None | Some("choice" | "direct")) {
                return Err("invalid_request");
            }
            // A new post names its bot; a reply goes to its thread's.
            if send.thread.is_none() && !send.bot.as_deref().is_some_and(listed) {
                return Err("gone");
            }
            if send.known && (send.intent.is_none() || !send.stages.is_empty()) {
                return Err("invalid_request");
            }
            json!({"send": {
                "thread": send.thread, "bot": send.thread.map_or(send.bot.as_deref(), |_| None),
                "source": send.source, "start":send.start,"continue_with":send.continue_with,
                "text": send.text, "ask": send.ask, "way": send.way, "intent": send.intent,
                "spoken": send.spoken, "to": send.to,
                "from_conversation": send.from_conversation.unwrap_or(send.ask.is_some()),
            }})
        }
    };
    let mut typed = serde_json::from_value(value.clone()).map_err(|_| "invalid_request")?;
    if let (Call::Send(asked), hide_core::DeskThreadCall::Send(send)) = (call, &mut typed) {
        send.known = asked.known;
    }
    match call {
        Call::Send(send) if !send.stages.is_empty() => {
            let stages = super::phone::stages_of(&json!({"stages": send.stages}))?;
            let mut send = value["send"].clone();
            send["stages"] = json!(stages);
            Ok(CoreCall::Files(send))
        }
        _ => Ok(CoreCall::Call(Box::new(typed))),
    }
}

/// The core's answer, as the phone reads it: a page and a list through the
/// whitelist, a send's thread as it is.
fn phone_value(call: &Call, value: Value) -> Result<Value, &'static str> {
    let shown = match call {
        Call::Read { after, .. } => serde_json::to_value(
            PhoneThreadPage::project(value, after.is_some()).map_err(|_| "unavailable")?,
        ),
        Call::List { .. } => {
            let (rows, more) = rows_of_wire(value).map_err(|_| "unavailable")?;
            Ok(json!({"rows": rows, "more": more}))
        }
        Call::Threads(_) => {
            serde_json::to_value(PhoneThreadsPage::of_wire(value).map_err(|_| "unavailable")?)
        }
        // Numbers, a flag and a reason word: nothing of the thread's words.
        Call::Find { .. } => Ok(value),
        Call::Stop { .. } => {
            serde_json::to_value(PhoneThreadStopped::of_wire(value).map_err(|_| "unavailable")?)
        }
        Call::Send(_)
        | Call::Topic { .. }
        | Call::StopTaken { .. }
        | Call::TalkMore { .. }
        | Call::Retry { .. }
        | Call::Deliver { .. }
        | Call::Approval { .. } => Ok(json!({"thread": value.get("thread")})),
    };
    shown.map_err(|_| "unavailable")
}

/// The Hide Bot calls one connection has waiting on the core at once: a
/// read, an older page and a send or two go together, and a phone that
/// sends more is answered `busy` until one ends.
pub(super) const CALLS_MAX: usize = 8;

/// A phone's `bot_thread`: answered on the phone's own frame channel once
/// the core has, so the socket keeps reading meanwhile; `calls` is the
/// connection's calls the core has not answered.
pub(super) fn bot_thread(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    frames: &mpsc::Sender<Value>,
    calls: &mut Vec<tokio::task::JoinHandle<()>>,
) -> Option<Value> {
    let Some(request_id) = super::phone::request_id_of(message).map(str::to_owned) else {
        return Some(result("", Err("invalid_request")));
    };
    let call = match message
        .get("call")
        .cloned()
        .map(serde_json::from_value::<Call>)
    {
        Some(Ok(call)) => call,
        _ => return Some(result(&request_id, Err("invalid_request"))),
    };
    let press = call.press();
    // An id this phone already sent is answered from its claim, before the
    // bots are judged again.
    if press.is_some()
        && let Some(state) = mobile.claimed_input(phone_id, &request_id)
    {
        return Some(result(&request_id, claimed(state)));
    }
    let core_call = match core_call(&call, &mobile.bots()) {
        Ok(core_call) => core_call,
        Err(reason) => {
            super::phone::refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("bot_thread:{reason}"),
            );
            return Some(result(&request_id, Err(reason)));
        }
    };
    calls.retain(|call| !call.is_finished());
    if calls.len() >= CALLS_MAX {
        return Some(result(&request_id, Err("busy")));
    }
    let (mobile, phone_id, frames) = (Arc::clone(mobile), phone_id.to_owned(), frames.clone());
    calls.push(tokio::spawn(async move {
        let answer = tokio::task::spawn_blocking({
            let (mobile, request_id) = (Arc::clone(&mobile), request_id.clone());
            move || run(&mobile, &phone_id, &request_id, press, core_call)
        })
        .await
        .unwrap_or_else(|_| Err("unavailable".to_owned()));
        let frame = result_of(
            &request_id,
            answer.and_then(|value| phone_value(&call, value).map_err(str::to_owned)),
        );
        let _ = frames.send(frame).await;
    }));
    None
}

/// The core's answer to one call, a press's under its claim.
fn run(
    mobile: &Mobile,
    phone_id: &str,
    request_id: &str,
    press: Option<Press>,
    call: CoreCall,
) -> Result<Value, String> {
    mobile.still_admitted(phone_id).map_err(str::to_owned)?;
    let core = &mobile.config.core;
    let ask = |call: CoreCall| match call {
        CoreCall::Call(call) => core.desk_thread_call(*call, ActiveSurface::Phone),
        CoreCall::Files(send) => crate::desk_thread_call::phone_send(
            core,
            &mobile.config.attachments,
            &mobile.config.desk_calls,
            send,
        )
        // Files sent from the phone, counted as a reply's are.
        .inspect(|_| {
            core.note_feature_used(hide_core::product_analytics::Feature::PhoneAttachments)
        })
        .map_err(|code| match code.as_str() {
            // A stage released with a lost connection, or never closed: the
            // phone uploads it again, as for a session's reply.
            "unknown_stage" | "stage_incomplete" => "attachment_lost".to_owned(),
            _ => code,
        }),
    };
    match press {
        Some(press) => once(mobile, phone_id, request_id, press, || ask(call)),
        None => ask(call),
    }
}

/// `press` under its request id's claim, so the same press again never
/// reaches the core twice. A refusal frees the id, since nothing was
/// written, but for an answer the core judged and refused, its card being
/// answered or closed already: that is phone use as a taken one is
/// (docs/ui-behavior/settings.md, Phone), and counts once.
fn once(
    mobile: &Mobile,
    phone_id: &str,
    request_id: &str,
    press: Press,
    ask: impl FnOnce() -> Result<Value, String>,
) -> Result<Value, String> {
    match mobile.reserve_input(phone_id, request_id) {
        Reservation::Write => {}
        Reservation::Seen(state) => return claimed(state).map_err(str::to_owned),
    }
    let answer = ask();
    let state = match &answer {
        Ok(_) => Some(InputState::Written),
        Err(code) if press == Press::Answer && code.starts_with("approval_") => {
            Some(InputState::Written)
        }
        Err(_) => None,
    };
    mobile.settle_input(phone_id, request_id, state);
    answer
}

fn claimed(state: InputState) -> Result<Value, &'static str> {
    match state {
        InputState::Written => Ok(json!({"thread": null})),
        InputState::InFlight => Err("in_flight"),
        InputState::Uncertain => Err("uncertain"),
    }
}

fn result(request_id: &str, answer: Result<Value, &str>) -> Value {
    result_of(request_id, answer.map_err(str::to_owned))
}

fn result_of(request_id: &str, answer: Result<Value, String>) -> Value {
    match answer {
        Ok(value) => {
            json!({"type": "bot_thread_result", "request_id": request_id, "ok": true, "value": value})
        }
        Err(code) => {
            json!({"type": "bot_thread_result", "request_id": request_id, "ok": false, "code": code})
        }
    }
}

/// A phone showed a thread's replies up to item `through`: the desktop's
/// `desk_thread_seen`, which only moves forward, so a repeat changes
/// nothing. Only while Hide Bot is on.
pub(super) fn seen_event(message: &Value, bots: &PhoneBots) -> Result<Vec<u8>, &'static str> {
    if bots.bots.is_empty() {
        return Err("desk_off");
    }
    let (Some(thread), Some(through)) = (
        message.get("thread").and_then(Value::as_u64),
        message.get("through").and_then(Value::as_u64),
    ) else {
        return Err("invalid_request");
    };
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "desk_thread_seen",
        "payload": {"thread": thread, "through": through},
    })
    .to_string()
    .into_bytes())
}

/// A phone's `×` or `다시 보기` on a thread's question card (`id`), or one press
/// on several (`ids`, `ask_fold_many` in its hello): the desktop's own
/// `desk_ask_fold`, which the core judges as it judges a window's.
pub(super) fn ask_fold_event(message: &Value, bots: &PhoneBots) -> Result<Vec<u8>, &'static str> {
    if bots.bots.is_empty() {
        return Err("desk_off");
    }
    let ids: Vec<&str> = match (message.get("id"), message.get("ids")) {
        (Some(id), None) => id.as_str().map(|id| vec![id]),
        (None, Some(ids)) => ids
            .as_array()
            .filter(|ids| !ids.is_empty())
            .and_then(|ids| ids.iter().map(Value::as_str).collect()),
        _ => None,
    }
    .ok_or("invalid_request")?;
    let status = match message.get("status").and_then(Value::as_str) {
        Some(status @ ("open" | "dismissed")) => status,
        _ => return Err("invalid_request"),
    };
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "desk_ask_fold",
        "payload": {"ids": ids, "status": status},
    })
    .to_string()
    .into_bytes())
}

/// A phone's pick for a bot's next post or a thread's next turns
/// (mission-135): the agent, model, effort and profile its box's agent bar
/// changed, as the desktop's bar sends them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Select {
    #[serde(default)]
    bot: Option<String>,
    #[serde(default)]
    thread: Option<u64>,
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default)]
    profile: Option<String>,
}

/// A load button only names an account the computer offered. Like a
/// selection, it reaches the core as one screen event.
pub(super) fn models_event(message: &Value, bots: &PhoneBots) -> Result<Vec<u8>, &'static str> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Models {
        agent: String,
        profile: Option<String>,
        bot: Option<String>,
    }
    if bots.bots.is_empty() {
        return Err("desk_off");
    }
    let request: Models =
        serde_json::from_value(message["models"].clone()).map_err(|_| "invalid_request")?;
    let offered = bots
        .agents
        .iter()
        .chain(&bots.added_agents)
        .find(|agent| agent.id.as_str() == request.agent)
        .ok_or("gone")?;
    if request
        .bot
        .as_deref()
        .is_some_and(|id| bots.bot(id).is_none())
        || request
            .profile
            .as_ref()
            .is_some_and(|id| !offered.profiles.iter().flatten().any(|p| p.id == *id))
    {
        return Err("gone");
    }
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "desk_models",
        "payload": {"agent": request.agent, "profile": request.profile, "bot": request.bot},
    })
    .to_string()
    .into_bytes())
}

/// A phone's `bot_select`: the desktop's own `desk_select`, which the core
/// judges as it judges a window's (no rule of the phone's own). It names a
/// bot the phone was sent, or a thread, whose agent its next turn opens
/// (mission-163); only while Hide Bot is on.
pub(super) fn select_event(message: &Value, bots: &PhoneBots) -> Result<Vec<u8>, &'static str> {
    if bots.bots.is_empty() {
        return Err("desk_off");
    }
    let select: Select = message
        .get("select")
        .cloned()
        .map(serde_json::from_value)
        .and_then(Result::ok)
        .ok_or("invalid_request")?;
    match (&select.bot, select.thread) {
        (Some(bot), None) if bots.bot(bot).is_none() => return Err("gone"),
        (Some(_), None) | (None, Some(_)) => {}
        _ => return Err("invalid_request"),
    }
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "desk_select",
        "payload": {
            "bot": select.bot, "thread": select.thread, "agent": select.agent,
            "model": select.model, "effort": select.effort, "profile": select.profile,
        },
    })
    .to_string()
    .into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_core::agent_state::phone::PhoneBot;

    fn bots(listed: &[&str]) -> PhoneBots {
        PhoneBots {
            bots: listed
                .iter()
                .map(|id| PhoneBot {
                    checks: vec![],
                    checks_more: 0,
                    id: (*id).into(),
                    name: (*id).into(),
                    default: *id == "hide",
                    rows_rev: 0,
                    look: None,
                    agent: None,
                    model: None,
                    effort: None,
                    selection: Default::default(),
                    unread: false,
                    turn: false,
                    counts: Default::default(),
                    more: false,
                    sources: Vec::new(),
                    conversation: None,
                    listed: 0,
                    outside: Vec::new(),
                    outside_more: 0,
                    role: None,
                })
                .collect(),
            ..PhoneBots::default()
        }
    }

    #[test]
    fn a_phone_cannot_request_models_for_an_unlisted_agent_or_send_extra_data() {
        let ask = |models: Value, listed: &[&str]| {
            models_event(&json!({"type":"bot_models","models":models}), &bots(listed)).unwrap_err()
        };
        let read = json!({"bot":"hide","agent":"claude","profile":"work"});
        assert_eq!(ask(read.clone(), &[]), "desk_off");
        assert_eq!(ask(read, &["hide"]), "gone");
        assert_eq!(
            ask(json!({"agent":"claude","text":"hello"}), &["hide"]),
            "invalid_request"
        );
    }

    fn call(value: Value) -> Result<Call, serde_json::Error> {
        serde_json::from_value(value)
    }

    /// B35, B40: with Hide Bot off nothing is asked of the core, and a
    /// phone names only bots it was sent and only the calls it has.
    #[test]
    fn a_phone_reaches_only_the_bots_it_was_sent_with_its_own_calls() {
        let read = call(json!({"read": {"thread": 3}})).unwrap();
        assert_eq!(core_call(&read, &bots(&[])).err(), Some("desk_off"));
        assert!(core_call(&read, &bots(&["hide"])).is_ok());
        let next = call(json!({"read":{"thread":3,"after":12}})).unwrap();
        let CoreCall::Call(next) = core_call(&next, &bots(&["hide"])).unwrap() else {
            panic!("a read");
        };
        let hide_core::DeskThreadCall::Read(next) = *next else {
            panic!("a thread page");
        };
        assert_eq!(
            (next.thread, next.after, next.before),
            (Some(3), Some(12), None)
        );
        let both = call(json!({"read":{"thread":3,"after":12,"before":17}})).unwrap();
        assert_eq!(
            core_call(&both, &bots(&["hide"])).err(),
            Some("invalid_request")
        );
        let list = call(json!({"list": {"bot": "b9", "before": 10}})).unwrap();
        assert_eq!(core_call(&list, &bots(&["hide"])).err(), Some("gone"));
        // `새 주제로 시작` names a bot it was sent (mission-163).
        let topic = call(json!({"topic": {"bot": "hide"}})).unwrap();
        let CoreCall::Call(topic) = core_call(&topic, &bots(&["hide"])).unwrap() else {
            panic!("a call");
        };
        let hide_core::DeskThreadCall::Topic(topic) = *topic else {
            panic!("the desktop's topic");
        };
        assert_eq!(topic.bot.as_deref(), Some("hide"));
        let elsewhere = call(json!({"topic": {"bot": "b9"}})).unwrap();
        assert_eq!(core_call(&elsewhere, &bots(&["hide"])).err(), Some("gone"));
        let refresh = call(json!({"list": {"bot": "hide", "before": 10, "since": 5}})).unwrap();
        let CoreCall::Call(refresh) = core_call(&refresh, &bots(&["hide"])).unwrap() else {
            panic!("a call");
        };
        let hide_core::DeskThreadCall::List(refresh) = *refresh else {
            panic!("a room refresh is a list page");
        };
        assert_eq!((refresh.before, refresh.since), (10, Some(5)));
        let post = call(json!({"send": {"bot": "b9", "text": "x"}})).unwrap();
        assert_eq!(core_call(&post, &bots(&["hide"])).err(), Some("gone"));
        let post = call(json!({"send": {"bot": "hide", "text": "x", "intent": "k1"}})).unwrap();
        assert!(core_call(&post, &bots(&["hide"])).is_ok());
        for refused in [
            json!({"send": {"bot": "hide", "text": "x", "files": []}}),
            json!({"send": {"thread": 1, "text": "x", "mentions": []}}),
            json!({"cancel": {"thread": 1}}),
            json!({"bot_delete": {"id": "b1"}}),
            json!({"delete": {"thread": 1}}),
        ] {
            assert!(call(refused.clone()).is_err(), "{refused}");
        }
        let answer = call(json!({"send": {"text": "x", "ask": 4}})).unwrap();
        assert_eq!(
            core_call(&answer, &bots(&["hide"])).err(),
            Some("invalid_request"),
            "a card's answer names its thread"
        );
        let own = json!({"send": {
            "bot": "hide", "source": "conversation", "text": "x", "ask": 4, "way": "direct",
        }});
        assert!(
            core_call(&call(own).unwrap(), &bots(&["hide"])).is_ok(),
            "or the conversation, whose own card it is"
        );
        let retry = call(json!({"retry": {"thread": 3, "since": 9}})).unwrap();
        assert!(matches!(
            core_call(&retry, &bots(&["hide"])),
            Ok(CoreCall::Call(call))
                if matches!(*call, hide_core::DeskThreadCall::Retry(ref retry) if (retry.thread, retry.since) == (3, Some(9)))
        ));
        let way =
            call(json!({"send": {"thread": 1, "text": "x", "ask": 4, "way": "other"}})).unwrap();
        assert_eq!(
            core_call(&way, &bots(&["hide"])).err(),
            Some("invalid_request")
        );
    }

    /// A phone asks whether a message whose answer it lost was taken
    /// (`known`): the core is asked by the key alone and told it is a
    /// question, it is no press that claims or counts anything, and a
    /// message sent in the usual way is never marked so.
    #[test]
    fn a_question_about_a_message_reaches_the_core_as_one() {
        let known = |send: Value| {
            let call = call(json!({ "send": send })).unwrap();
            let presses = call.press().is_some();
            core_call(&call, &bots(&["hide"])).map(|call| match call {
                CoreCall::Call(call) => match *call {
                    hide_core::DeskThreadCall::Send(send) => (send.known, presses),
                    _ => panic!("a send"),
                },
                CoreCall::Files(_) => panic!("no files"),
            })
        };
        assert_eq!(
            known(json!({"thread": 3, "text": "", "intent": "k1", "known": true})),
            Ok((true, false))
        );
        assert_eq!(
            known(json!({"thread": 3, "text": "x", "intent": "k1"})),
            Ok((false, true))
        );
        assert_eq!(
            known(json!({"thread": 3, "text": "", "known": true})),
            Err("invalid_request"),
            "a question names the message"
        );
    }

    /// Talk mode's turn from a phone keeps its 🎤 (mission-167): `spoken`
    /// reaches the core's send, to the bot's conversation and to a thread,
    /// and a typed message carries none.
    #[test]
    fn a_phone_s_spoken_turn_reaches_the_core_marked() {
        let sent = |send: Value| match core_call(
            &call(json!({ "send": send })).unwrap(),
            &bots(&["hide"]),
        )
        .unwrap()
        {
            CoreCall::Call(call) => match *call {
                hide_core::DeskThreadCall::Send(send) => send.spoken,
                _ => panic!("a send"),
            },
            CoreCall::Files(send) => send["spoken"] == json!(true),
        };
        assert!(sent(
            json!({"bot": "hide", "source": "conversation", "text": "들려?", "intent": "k1", "spoken": true})
        ));
        assert!(sent(json!({"thread": 3, "text": "들려?", "spoken": true})));
        assert!(!sent(json!({"thread": 3, "text": "typed"})));
        assert!(call(json!({"send": {"thread": 3, "text": "x", "spoken": "yes"}})).is_err());
    }

    /// Where a phone answered a thread's card reaches the core as it says it
    /// (2026-12-28), and an older bundle's answer, which says no place, as
    /// one given in the main conversation; its words that answer no card
    /// stay the thread's.
    #[test]
    fn a_phone_s_answer_says_where_it_was_given() {
        let main = |send: Value| match core_call(
            &call(json!({ "send": send })).unwrap(),
            &bots(&["hide"]),
        )
        .unwrap()
        {
            CoreCall::Call(call) => match *call {
                hide_core::DeskThreadCall::Send(send) => send.from_conversation,
                _ => panic!("a send"),
            },
            CoreCall::Files(_) => panic!("no files"),
        };
        let card = |place: Value| {
            let mut send = json!({"thread": 3, "text": "①", "ask": 7, "way": "choice"});
            if !place.is_null() {
                send["from_conversation"] = place;
            }
            send
        };
        assert!(main(card(json!(true))));
        assert!(!main(card(json!(false))));
        assert!(main(card(Value::Null)), "an older bundle's");
        assert!(!main(json!({"thread": 3, "text": "그리고 메뉴도"})));
    }

    /// PRD bot-other-device 6: a phone's answer to an approval card reaches
    /// the core as the window's own answer, option and line as they were
    /// pressed.
    #[test]
    fn a_phone_s_answer_to_a_card_reaches_the_core_as_it_was_pressed() {
        let asked = |value: Value| core_call(&call(value).unwrap(), &bots(&["hide"])).unwrap();
        for (value, option, text) in [
            (
                json!({"thread": 4, "id": 9, "option": "allow-once"}),
                Some("allow-once"),
                None,
            ),
            (
                json!({"thread": 4, "id": 9, "option": "reject-once", "text": "그 폴더는 두세요"}),
                Some("reject-once"),
                Some("그 폴더는 두세요"),
            ),
            (json!({"thread": 4, "id": 9}), None, None),
        ] {
            let sent = call(json!({ "approval": value })).unwrap();
            assert_eq!(sent.press(), Some(Press::Answer));
            match asked(json!({ "approval": value })) {
                CoreCall::Call(call) => match *call {
                    hide_core::DeskThreadCall::Approval(answer) => assert_eq!(
                        (
                            answer.thread,
                            answer.id,
                            answer.option.as_deref(),
                            answer.text.as_deref()
                        ),
                        (4, 9, option, text)
                    ),
                    _ => panic!("an answer to a card"),
                },
                CoreCall::Files(_) => panic!("no files"),
            }
        }
        assert!(call(json!({"approval": {"thread": 4}})).is_err());
        assert_eq!(
            core_call(
                &call(json!({"approval": {"thread": 4, "id": 9}})).unwrap(),
                &bots(&[])
            )
            .err(),
            Some("desk_off")
        );
    }

    /// docs/ui-behavior/settings.md, Phone: an answer to a card the computer
    /// answered first still hands the notices to the phone, once: the press
    /// sent again never reaches the core and takes nothing over. One no core
    /// judged is no use of the phone and may be sent again under its id.
    #[tokio::test]
    async fn an_answer_the_core_refuses_counts_as_phone_use_once() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = crate::mobile::test_mobile(directory.path(), &gate);
        let desktop = &mobile.config.desktop;
        desktop.set(1, true);
        let past = std::time::Instant::now() - std::time::Duration::from_secs(2);
        desktop.activity_at(1, true, past);
        assert!(desktop.rests_phone());
        let press = |id: &str, press, code: &str| {
            let mut asked = false;
            let answer = once(&mobile, "phone", id, press, || {
                asked = true;
                Err(code.to_owned())
            });
            (asked, answer)
        };
        for _ in 0..2 {
            let (asked, answer) = press("lost", Press::Answer, "desk_unavailable");
            assert!(asked, "an answer that reached no card goes again");
            assert_eq!(answer, Err("desk_unavailable".to_owned()));
        }
        let (_, answer) = press("words", Press::Message, "desk_queued_full");
        assert_eq!(answer, Err("desk_queued_full".to_owned()));
        assert!(desktop.rests_phone());

        let (asked, answer) = press("late", Press::Answer, "approval_unknown");
        assert!(asked);
        assert_eq!(answer, Err("approval_unknown".to_owned()));
        assert!(!desktop.rests_phone(), "the phone was used last");

        desktop.activity(1, true);
        assert!(desktop.rests_phone());
        let (asked, _) = press("late", Press::Answer, "approval_unknown");
        assert!(!asked, "the same press reaches the core once");
        assert!(desktop.rests_phone(), "and takes nothing over again");
    }

    /// PRD bot-to-bot-talk: a phone's `@` of bots and its `3번 더` reach the
    /// core as the desktop's own calls.
    #[test]
    fn a_phone_s_at_and_three_more_reach_the_core_as_the_desktop_s() {
        let asked = |value: Value| core_call(&call(value).unwrap(), &bots(&["hide"])).unwrap();
        match asked(json!({"talk_more": {"thread": 4}})) {
            CoreCall::Call(call) => match *call {
                hide_core::DeskThreadCall::TalkMore(more) => assert_eq!(more.thread, 4),
                _ => panic!("three more"),
            },
            CoreCall::Files(_) => panic!("no files"),
        }
        match asked(json!({"deliver": {"thread": 4, "id": 9}})) {
            CoreCall::Call(call) => match *call {
                hide_core::DeskThreadCall::Deliver(deliver) => {
                    assert_eq!((deliver.thread, deliver.id), (4, 9));
                }
                _ => panic!("deliver"),
            },
            CoreCall::Files(_) => panic!("no files"),
        }
        match asked(json!({"send": {"thread": 3, "text": "봐 줘", "to": ["b1"]}})) {
            CoreCall::Call(call) => match *call {
                hide_core::DeskThreadCall::Send(send) => assert_eq!(send.to, ["b1"]),
                _ => panic!("a send"),
            },
            CoreCall::Files(_) => panic!("no files"),
        }
    }

    /// ■ and the word that the phone's box holds what it gave back reach the
    /// core as the desktop's own calls. The answer carries a message's words,
    /// and none of one with a file, a chip or a project's path, which the
    /// phone's box cannot send again.
    #[test]
    fn a_phone_s_stop_is_the_desktop_s_and_gives_back_only_what_its_box_holds() {
        let asked = |value: Value| match core_call(&call(value).unwrap(), &bots(&["hide"])).unwrap()
        {
            CoreCall::Call(call) => *call,
            CoreCall::Files(_) => panic!("no files"),
        };
        let stop = json!({"stop": {"thread": 4}});
        let hide_core::DeskThreadCall::Stop(stopped) = asked(stop.clone()) else {
            panic!("a stop");
        };
        assert_eq!(stopped.thread, 4);
        let hide_core::DeskThreadCall::StopTaken(taken) =
            asked(json!({"stop_taken": {"thread": 4, "item": 9}}))
        else {
            panic!("the box holds it");
        };
        assert_eq!((taken.thread, taken.item), (4, 9));
        let stop = call(stop).unwrap();
        assert_eq!(core_call(&stop, &bots(&[])).err(), Some("desk_off"));

        let given = |text: &str, mentions: Value, kept: Value| {
            let back = json!({"text": text, "mentions": mentions, "kept": kept});
            phone_value(
                &stop,
                json!({"back": back, "item": 9, "thread_leaves": true}),
            )
            .unwrap()
        };
        assert_eq!(
            given("고쳐 줘", json!([]), json!([])),
            json!({"back": "고쳐 줘", "item": 9, "thread_leaves": true})
        );
        let chip = json!([{"kind": "thread", "id": "7", "name": "지난 일"}]);
        for kept in [
            given("@thread(7 지난 일) 고쳐 줘", chip, json!([])),
            given("@project(/secret/web web) 고쳐 줘", json!([]), json!([])),
            given(
                "고쳐 줘",
                json!([]),
                json!([{"name": "a.png", "bytes": 1, "path": "/secret/a.png"}]),
            ),
            phone_value(&stop, json!({"back": null})).unwrap(),
        ] {
            assert_eq!(kept, json!({"back": null}));
        }
    }

    /// What a phone finds its bot's threads by (bot contract B17, B20): the
    /// core's own read of one bot it was sent, asked on from where the page
    /// before ended.
    #[test]
    fn a_phone_reads_and_finds_a_bot_s_threads_by_the_core_s_own_read() {
        let asked = |read: Value| {
            core_call(&call(json!({ "threads": read })).unwrap(), &bots(&["hide"])).map(|call| {
                match call {
                    CoreCall::Call(call) => match *call {
                        hide_core::DeskThreadCall::Threads(read) => read,
                        _ => panic!("a read of the threads"),
                    },
                    CoreCall::Files(_) => panic!("a call"),
                }
            })
        };
        let found = asked(json!({
            "bot": "hide", "find": "sign", "from": {"at_unix_ms": 9, "thread": 4, "part": 2},
            "since": 7,
        }))
        .unwrap();
        assert_eq!(found.find.as_deref(), Some("sign"));
        assert_eq!(format!("{:?}", found.place), "Room");
        let from = found.from.unwrap();
        assert_eq!((from.at_unix_ms, from.thread, from.part), (9, 4, Some(2)));
        assert_eq!(found.since, Some(7));
        let outside = asked(json!({"bot": "hide", "outside": true})).unwrap();
        assert_eq!(format!("{:?}", outside.place), "Outside");
        assert_eq!(asked(json!({"bot": "b9"})).err(), Some("gone"));
        assert_eq!(
            asked(json!({"bot": "hide", "from": 3})).err(),
            Some("invalid_request")
        );
        assert!(call(json!({"threads": {"bot": "hide", "filter": null}})).is_err());
    }

    #[test]
    fn a_phone_can_join_the_room_or_start_from_a_message_but_cannot_choose_an_outside_source() {
        for extra in [
            json!({}),
            json!({"source":"conversation","continue_with":"pi"}),
            json!({"thread":9,"continue_with":"pi","intent":"resume"}),
            json!({"start":"new"}),
            json!({"start":{"conversation":9,"item":4}}),
        ] {
            let mut send = extra.clone();
            send["bot"] = json!("hide");
            send["text"] = if extra.get("thread").is_some() {
                json!("")
            } else {
                json!("words")
            };
            let CoreCall::Call(call) =
                core_call(&call(json!({"send":send})).unwrap(), &bots(&["hide"])).unwrap()
            else {
                panic!()
            };
            let hide_core::DeskThreadCall::Send(send) = *call else {
                panic!()
            };
            assert_eq!(send.source.is_some(), extra.get("source").is_some());
            assert_eq!(send.start.is_some(), extra.get("start").is_some());
            assert_eq!(
                send.continue_with.is_some(),
                extra.get("continue_with").is_some()
            );
        }
        let send = call(json!({"send":{"bot":"hide","source":"hotkey","text":"x"}})).unwrap();
        assert_eq!(
            core_call(&send, &bots(&["hide"])).err(),
            Some("invalid_request")
        );
    }

    /// B46: a card's answer reaches the core as the reply it is, with the
    /// card it answers and how it was given.
    #[test]
    fn a_card_s_answer_is_the_thread_s_reply_with_its_card_and_way() {
        let answer = call(json!({"send": {"thread": 2, "bot": "hide", "text": "새로 만들기", "ask": 7, "way": "choice"}})).unwrap();
        let CoreCall::Call(send) = core_call(&answer, &bots(&["hide"])).unwrap() else {
            panic!("a call");
        };
        let hide_core::DeskThreadCall::Send(send) = *send else {
            panic!("a send");
        };
        assert_eq!((send.thread, send.ask, send.bot), (Some(2), Some(7), None));
        assert!(send.way.is_some());
        assert!(send.files.is_empty() && send.kept.is_empty() && !send.check);
    }

    /// mission-135 phone-files: a post or a reply names the files the phone
    /// uploaded by their stages and goes as a window's send naming them; a
    /// stage of another shape, one named twice, past a send's count, or on a
    /// card's answer is refused before anything is asked of the core.
    #[test]
    fn a_send_names_its_uploaded_files_by_their_stages_only() {
        let stage = |n: usize| format!("{n:08}-0123-4123-8123-0123456789ab");
        let post = call(
            json!({"send": {"bot": "hide", "text": "봐 줘", "intent": "k1", "stages": [stage(1)]}}),
        )
        .unwrap();
        let CoreCall::Files(send) = core_call(&post, &bots(&["hide"])).unwrap() else {
            panic!("a send with files goes as a window's send");
        };
        assert_eq!(
            (&send["bot"], &send["intent"], &send["stages"]),
            (&json!("hide"), &json!("k1"), &json!([stage(1)]))
        );
        assert!(send.get("files").is_none_or(Value::is_null), "never a path");
        let reply =
            call(json!({"send": {"thread": 3, "text": "", "stages": [stage(1), stage(2)]}}))
                .unwrap();
        assert!(matches!(
            core_call(&reply, &bots(&["hide"])),
            Ok(CoreCall::Files(_))
        ));
        // An answer to a card may carry files too, as a window's may.
        let answer = call(
            json!({"send": {"thread": 1, "text": "x", "ask": 4, "way": "direct", "stages": [stage(1)]}}),
        )
        .unwrap();
        let CoreCall::Files(send) = core_call(&answer, &bots(&["hide"])).unwrap() else {
            panic!("an answer with files goes as a window's send");
        };
        assert_eq!(
            (&send["ask"], &send["stages"]),
            (&json!(4), &json!([stage(1)]))
        );
        let nine: Vec<String> = (0..9).map(stage).collect();
        for refused in [
            json!({"send": {"bot": "hide", "text": "x", "stages": ["../a.png"]}}),
            json!({"send": {"bot": "hide", "text": "x", "stages": [stage(1), stage(1)]}}),
            json!({"send": {"bot": "hide", "text": "x", "stages": nine}}),
        ] {
            let refused = call(refused).unwrap();
            assert!(core_call(&refused, &bots(&["hide"])).is_err());
        }
    }

    #[test]
    fn seen_moves_a_thread_only_while_hide_bot_is_on() {
        let message = json!({"type": "bot_seen", "thread": 2, "through": 9});
        assert_eq!(seen_event(&message, &bots(&[])).err(), Some("desk_off"));
        let event: Value =
            serde_json::from_slice(&seen_event(&message, &bots(&["hide"])).unwrap()).unwrap();
        assert_eq!(event["kind"], "desk_thread_seen");
        assert_eq!(event["payload"], json!({"thread": 2, "through": 9}));
        assert!(seen_event(&json!({"thread": 2}), &bots(&["hide"])).is_err());
    }

    /// A phone's `×` and `다시 보기` on a question card reach the core as the
    /// desktop's `desk_ask_fold`, so the fold stands on every screen.
    #[test]
    fn a_phone_s_card_fold_is_the_desktop_s_ask_fold() {
        let message = json!({"type": "bot_ask_fold", "id": "desk:4:9", "status": "dismissed"});
        assert_eq!(ask_fold_event(&message, &bots(&[])).err(), Some("desk_off"));
        let event: Value =
            serde_json::from_slice(&ask_fold_event(&message, &bots(&["hide"])).unwrap()).unwrap();
        assert_eq!(event["kind"], "desk_ask_fold");
        assert_eq!(
            event["payload"],
            json!({"ids": ["desk:4:9"], "status": "dismissed"})
        );
        let several =
            json!({"type": "bot_ask_fold", "ids": ["desk:4:9", "desk:5:2"], "status": "open"});
        let event: Value =
            serde_json::from_slice(&ask_fold_event(&several, &bots(&["hide"])).unwrap()).unwrap();
        assert_eq!(
            event["payload"],
            json!({"ids": ["desk:4:9", "desk:5:2"], "status": "open"})
        );
        let bad = json!({"type": "bot_ask_fold", "id": "desk:4:9", "status": "gone"});
        assert_eq!(
            ask_fold_event(&bad, &bots(&["hide"])).err(),
            Some("invalid_request")
        );
        for bad in [
            json!({"status": "open"}),
            json!({"ids": [], "status": "open"}),
            json!({"ids": ["desk:4:9", 5], "status": "open"}),
        ] {
            assert!(ask_fold_event(&bad, &bots(&["hide"])).is_err(), "{bad}");
        }
    }

    /// mission-135: a phone's agent bar reaches the core as the desktop's
    /// `desk_select`, for a bot it was sent or a thread, a thread keeping its
    /// agent; nothing while Hide Bot is off.
    #[test]
    fn a_phone_s_pick_is_the_desktop_s_select_for_a_bot_it_was_sent_or_a_thread() {
        let pick = |select: Value| json!({"type": "bot_select", "select": select});
        let event = |select: Value| -> Value {
            serde_json::from_slice(&select_event(&pick(select), &bots(&["hide"])).unwrap()).unwrap()
        };
        let bot = event(json!({"bot": "hide", "agent": "claude", "profile": "p-work"}));
        assert_eq!(bot["kind"], "desk_select");
        assert_eq!(bot["payload"]["bot"], "hide");
        assert_eq!(bot["payload"]["agent"], "claude");
        assert_eq!(bot["payload"]["profile"], "p-work");
        let thread = event(json!({"thread": 4, "model": "opus"}));
        assert_eq!(thread["payload"]["thread"], 4);
        assert_eq!(thread["payload"]["model"], "opus");
        assert!(thread["payload"]["agent"].is_null());
        // Another agent for a thread's next turn (mission-163).
        let switch = event(json!({"thread": 4, "agent": "codex"}));
        assert_eq!(switch["payload"]["thread"], 4);
        assert_eq!(switch["payload"]["agent"], "codex");
        let refused = |select: Value, on: &[&str]| select_event(&pick(select), &bots(on)).err();
        assert_eq!(
            refused(json!({"bot": "hide", "agent": "claude"}), &[]),
            Some("desk_off")
        );
        assert_eq!(
            refused(json!({"bot": "b9", "agent": "claude"}), &["hide"]),
            Some("gone")
        );
        for invalid in [
            json!({"bot": "hide", "thread": 4}),
            json!({"model": "opus"}),
            json!({"bot": "hide", "words": "x"}),
        ] {
            assert_eq!(
                refused(invalid.clone(), &["hide"]),
                Some("invalid_request"),
                "{invalid}"
            );
        }
    }

    /// The bots frame grows only by additions (mission-135): the agents a box
    /// picks from and each bot's pick by id stand beside the agent, model and
    /// effort names an older phone page draws, which keep their places.
    #[test]
    fn the_frame_keeps_what_an_older_phone_reads_beside_the_agents_and_picks() {
        let mut sent = bots(&["hide"]);
        sent.bots[0].agent = Some(hide_desk::AdapterId::CLAUDE);
        sent.bots[0].model = Some("Opus 5.5".into());
        let frame = bots_frame(&sent);
        for older in [
            "id", "name", "default", "agent", "model", "effort", "unread", "turn", "counts", "more",
        ] {
            assert!(frame["bots"][0].get(older).is_some(), "{older}");
        }
        assert_eq!(frame["bots"][0]["model"], "Opus 5.5");
        assert_eq!(frame["bots"][0]["selection"]["agent"], Value::Null);
        // Sent empty while no agent is on: only a Mac before it sends none.
        assert_eq!(frame["agents"], json!([]));
    }

    #[test]
    fn the_frame_is_typed_bots() {
        let frame = bots_frame(&bots(&["hide"]));
        assert_eq!(frame["type"], "bots");
        assert_eq!(frame["bots"][0]["id"], "hide");
    }
}
