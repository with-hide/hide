//! A window's call on Hide Bot's threads (PRD hide-bot-threads D-02, B15,
//! B24, B46): a post or a reply with its files, a page of a thread, older
//! threads, a waiting post taken back, each answered to this window alone
//! as `desk_thread_result`. A send's staged files are committed here, only
//! after the core admitted the message, so a refused one leaves the box its
//! words and files; the paths the agent receives are hided's own.

use std::cell::Cell;
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use serde_json::{Value, json};

use crate::attachments::Attachments;
use crate::core::CoreHandle;

/// The frame a window sends: `{"schema_version":2,"kind":"desk_thread_call",
/// "payload":{"request_id":…,"call":{"send":{…}}}}`.
pub const KIND: &str = "desk_thread_call";

/// Asks the core on a blocking task, since the call waits on the core's
/// owner thread, and hands the answer frame to the window's socket loop; a
/// window gone by then drops it.
pub fn spawn(
    core: &Arc<CoreHandle>,
    attachments: &Arc<Attachments>,
    keyed: &Arc<KeyedCalls>,
    event: Value,
    frames: tokio::sync::mpsc::Sender<String>,
    window_calls: &tokio::sync::broadcast::Sender<Value>,
) {
    let core = Arc::clone(core);
    let attachments = Arc::clone(attachments);
    let keyed = Arc::clone(keyed);
    let window_calls = window_calls.clone();
    tokio::spawn(async move {
        let request_id = request_id(&event);
        let open = opens(&event);
        let frame = tokio::task::spawn_blocking(move || {
            answer(
                &event,
                &Committer {
                    core: &core,
                    attachments: &attachments,
                    keyed: &keyed,
                },
            )
        })
        .await
        .unwrap_or_else(|error| {
            hide_core::diagnostic!(json!({
                "component": "desk", "kind": "desk.thread_call_failed",
                "request_id": request_id, "reason": error.to_string(),
            }));
            result(
                &request_id,
                Err("desk_thread_unavailable".to_owned().into()),
            )
        });
        if let Some(call) = open.and_then(|bot| window_call(&frame, bot)) {
            // No window receives it when none is open.
            let _ = window_calls.send(call);
        }
        let _ = frames.send(frame.to_string()).await;
    });
}

/// The lists of threads one socket asked for
/// (`threads` `search`, `hide_core::DeskThreadsSearch`), ended with it: what
/// the core still reads for a window that is gone stops before its next
/// file, and nothing of its lists reads again.
pub struct ThreadLists {
    /// Ends a list in the core, waiting for its owner thread.
    end: Arc<dyn Fn(String) + Send + Sync>,
    /// The newest [`LISTS_MAX`]: a window shows two or three at a time, and
    /// each ends its own turn as it goes.
    lists: VecDeque<String>,
}

const LISTS_MAX: usize = 8;

impl ThreadLists {
    pub fn new(core: &Arc<CoreHandle>) -> Self {
        let core = Arc::clone(core);
        Self::ending(move |list| {
            let stop = hide_core::DeskThreadsSearch {
                list,
                turn: u64::MAX,
            };
            // A core going down has nothing left to stop.
            let _ = core.desk_thread_call(
                hide_core::DeskThreadCall::ThreadsStop(stop),
                hide_core::product_analytics::ActiveSurface::Desktop,
            );
        })
    }

    fn ending(end: impl Fn(String) + Send + Sync + 'static) -> Self {
        Self {
            end: Arc::new(end),
            lists: VecDeque::new(),
        }
    }

    /// Keeps the list a call names.
    pub fn note(&mut self, event: &Value) {
        let Some(list) = event
            .pointer("/payload/call/threads/search/list")
            .and_then(Value::as_str)
        else {
            return;
        };
        if self.lists.iter().any(|held| held == list) {
            return;
        }
        if self.lists.len() == LISTS_MAX {
            self.lists.pop_front();
        }
        self.lists.push_back(list.to_owned());
    }
}

impl Drop for ThreadLists {
    fn drop(&mut self) {
        let lists = std::mem::take(&mut self.lists);
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        if lists.is_empty() {
            return;
        }
        let end = Arc::clone(&self.end);
        runtime.spawn_blocking(move || lists.into_iter().for_each(|list| end(list)));
    }
}

/// A send that asks this machine's windows to come forward on its thread
/// once taken (`open`, the small window's ⌘Enter, mission-156): the bot it
/// names, if it names one.
fn opens(event: &Value) -> Option<Option<String>> {
    // A window naming a thread to open with nothing to send (the small
    // window's ⌘Enter on an empty box, a press in its conversation).
    if event.pointer("/payload/call/open").is_some() {
        return Some(None);
    }
    let send = event.pointer("/payload/call/send")?;
    send.get("open")
        .and_then(Value::as_bool)
        .filter(|open| *open)
        .map(|_| send.get("bot").and_then(Value::as_str).map(str::to_owned))
}

/// The `window_call` that brings the windows forward on the thread a taken
/// send answered (`{"desk_thread": {"thread", "bot"}}`); none for a refusal.
fn window_call(frame: &Value, bot: Option<String>) -> Option<Value> {
    if frame.pointer("/payload/ok").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let thread = frame
        .pointer("/payload/value/thread")?
        .as_u64()
        .filter(|thread| *thread > 0)?;
    Some(json!({"desk_thread": {"thread": thread, "bot": bot}}))
}

/// The most keyed calls that run at once, and the most finished answers
/// kept ([`KeyedCalls`]).
const KEYED_MAX: usize = 64;

/// A post or a bot make sent with its window's key (`intent`) that commits
/// staged files runs one at a time per key, and once it committed them its
/// answer is kept for the key (PRD Hide Bot 2 B52): the same call sent again,
/// or at the same time from another window, waits for the first and gets
/// its answer, a refusal with the files it kept among them, and never asks
/// for the stages a second time. A call still running is never let go; at
/// most [`KEYED_MAX`] run or wait at once, past which a call is refused
/// `desk_thread_unavailable`, and the newest [`KEYED_MAX`] finished answers
/// are kept; a call that committed nothing keeps no answer, so it runs
/// again in full, and so does one whose message the core has and could not
/// write (`UNSAVED`), whose check then answers with that message. A restart of hided empties its staging folder, so a
/// stage sent again after one is `unknown_stage`, which the window answers
/// by uploading the files again under the same key; the core's own record
/// of the key then answers what was made, or the new stages make it once.
#[derive(Default)]
pub struct KeyedCalls {
    keys: Mutex<Keys>,
    turn: Condvar,
}

#[derive(Default)]
struct Keys {
    running: HashSet<String>,
    /// Calls waiting for a call of their key.
    waiting: usize,
    finished: VecDeque<(String, Result<Value, Refused>)>,
}

/// Lets a running key go however its call ends, a panic included, so the
/// calls waiting on it go on.
struct Running<'a> {
    calls: &'a KeyedCalls,
    key: &'a str,
    answer: Option<Result<Value, Refused>>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut keys = self
            .calls
            .keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        keys.running.remove(self.key);
        if let Some(answer) = self.answer.take() {
            keys.finished.push_back((self.key.to_owned(), answer));
            if keys.finished.len() > KEYED_MAX {
                keys.finished.pop_front();
            }
        }
        self.calls.turn.notify_all();
    }
}

impl KeyedCalls {
    /// `call` under key `key`; it says whether it committed its stages.
    fn run(
        &self,
        key: &str,
        call: impl FnOnce() -> (Result<Value, Refused>, bool),
    ) -> Result<Value, Refused> {
        let full = |keys: &Keys| keys.running.len() + keys.waiting >= KEYED_MAX;
        let mut keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        let mut waited = false;
        let found = loop {
            if let Some((_, answer)) = keys.finished.iter().find(|(held, _)| held == key) {
                break Some(answer.clone());
            }
            if !keys.running.contains(key) {
                break None;
            }
            if !waited {
                if full(&keys) {
                    return Err("desk_thread_unavailable".into());
                }
                keys.waiting += 1;
                waited = true;
            }
            keys = self.turn.wait(keys).unwrap_or_else(PoisonError::into_inner);
        };
        if waited {
            keys.waiting -= 1;
        }
        if let Some(answer) = found {
            return answer;
        }
        if full(&keys) {
            return Err("desk_thread_unavailable".into());
        }
        keys.running.insert(key.to_owned());
        drop(keys);
        let mut running = Running {
            calls: self,
            key,
            answer: None,
        };
        let (answer, committed) = call();
        if committed {
            running.answer = Some(answer.clone());
        }
        answer
    }
}

/// What a call needs of hided: the core, the commit of staged files, the
/// hold of committed files the core then refused, and the keyed calls.
trait Calls {
    fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String>;
    fn commit(&self, stages: &[String]) -> Result<Vec<hide_core::DeskAttachment>, String>;
    fn hold(&self, files: Vec<hide_core::DeskAttachment>) -> Result<(), String>;
    fn keyed(&self) -> &KeyedCalls;
}

/// A call refused: its code, and the files a send committed before the core
/// refused it, now held for the box to send again by path (review O5).
#[derive(Clone, Debug)]
struct Refused {
    code: String,
    kept: Vec<hide_core::DeskAttachment>,
}

impl From<String> for Refused {
    fn from(code: String) -> Self {
        Self {
            code,
            kept: Vec::new(),
        }
    }
}

impl From<&str> for Refused {
    fn from(code: &str) -> Self {
        code.to_owned().into()
    }
}

struct Committer<'a> {
    core: &'a CoreHandle,
    attachments: &'a Attachments,
    keyed: &'a KeyedCalls,
}

impl Calls for Committer<'_> {
    fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String> {
        self.core
            .desk_thread_call(call, hide_core::product_analytics::ActiveSurface::Desktop)
    }

    /// The staged files, committed into Desk's folder beside the files it
    /// still has to send, which its cap never removes.
    fn commit(&self, stages: &[String]) -> Result<Vec<hide_core::DeskAttachment>, String> {
        let in_use = self.core.desk_files_in_use()?;
        let files = self
            .attachments
            .commit_named(stages, &in_use)
            .map_err(str::to_owned)?;
        serde_json::to_value(files)
            .and_then(serde_json::from_value)
            .map_err(|_| "attachments".to_owned())
    }

    fn hold(&self, files: Vec<hide_core::DeskAttachment>) -> Result<(), String> {
        self.core.desk_hold_files(files)
    }

    fn keyed(&self) -> &KeyedCalls {
        self.keyed
    }
}

/// An outside connection's post or reply (PRD external-connections B6,
/// B7, B10, B14): `send` is a window's send whose `stages` hided made from
/// the connection's files (`Attachments::stage_file`), checked, committed
/// and sent as a window's are, with the connection as its author
/// (`Core::desk_thread_talk`), one at a time per the connection's key. A
/// stage the send did not commit goes.
pub fn talk(
    core: &CoreHandle,
    attachments: &Attachments,
    keyed: &KeyedCalls,
    caller: &str,
    send: Value,
    from: Option<String>,
) -> Result<Value, String> {
    let stages: Vec<String> = send["stages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let talker = Talker {
        core,
        attachments,
        keyed,
        caller,
        from: from.as_deref(),
    };
    let committed = Cell::new(false);
    let call = json!({ "send": send });
    let answer = match key(&call) {
        Some(key) => keyed.run(&format!("{caller}:{from:?}:{key}"), || {
            let answer = run(call, &talker, &committed);
            (answer, committed.get())
        }),
        None => run(call, &talker, &committed),
    };
    if !committed.get() {
        for stage in &stages {
            attachments.discard(stage);
        }
    }
    answer.map_err(|refused| refused.code)
}

/// A phone's post or reply with the files it uploaded for its box
/// (`mobile::uploads`, the same store a window's uploads go to): `send` is a
/// window's send naming those stages, checked, committed and sent as a
/// window's are, with the phone as its surface, one at a time per its key.
/// A stage the send did not commit stays for the phone's next press, and the
/// connection's end releases it.
pub fn phone_send(
    core: &CoreHandle,
    attachments: &Attachments,
    keyed: &KeyedCalls,
    send: Value,
) -> Result<Value, String> {
    let phone = Phone(Committer {
        core,
        attachments,
        keyed,
    });
    let committed = Cell::new(false);
    let call = json!({ "send": send });
    let answer = match key(&call) {
        Some(key) => keyed.run(&key, || {
            let answer = run(call, &phone, &committed);
            (answer, committed.get())
        }),
        None => run(call, &phone, &committed),
    };
    answer.map_err(|refused| refused.code)
}

/// A phone's calls: a window's, on the phone's surface.
struct Phone<'a>(Committer<'a>);

impl Calls for Phone<'_> {
    fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String> {
        self.0
            .core
            .desk_thread_call(call, hide_core::product_analytics::ActiveSurface::Phone)
    }

    fn commit(&self, stages: &[String]) -> Result<Vec<hide_core::DeskAttachment>, String> {
        self.0.commit(stages)
    }

    /// A phone sends its files again from its own bytes, uploaded anew
    /// (`attachment_lost`): Desk's folder cap lets the refused ones go with
    /// the oldest.
    fn hold(&self, _files: Vec<hide_core::DeskAttachment>) -> Result<(), String> {
        Ok(())
    }

    fn keyed(&self) -> &KeyedCalls {
        self.0.keyed
    }
}

/// A connection's calls: its send only, as itself.
struct Talker<'a> {
    core: &'a CoreHandle,
    attachments: &'a Attachments,
    keyed: &'a KeyedCalls,
    caller: &'a str,
    from: Option<&'a str>,
}

impl Calls for Talker<'_> {
    fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String> {
        match call {
            hide_core::DeskThreadCall::Send(mut send) => {
                send.author = hide_core::DeskThreadOpener::Operator {
                    from: self.from.map(str::to_owned),
                };
                self.core.desk_thread_talk(self.caller, send)
            }
            _ => Err(INVALID.to_owned()),
        }
    }

    fn commit(&self, stages: &[String]) -> Result<Vec<hide_core::DeskAttachment>, String> {
        Committer {
            core: self.core,
            attachments: self.attachments,
            keyed: self.keyed,
        }
        .commit(stages)
    }

    /// A connection has no box to send them again from: Desk's folder cap
    /// lets them go with the oldest.
    fn hold(&self, _files: Vec<hide_core::DeskAttachment>) -> Result<(), String> {
        Ok(())
    }

    fn keyed(&self) -> &KeyedCalls {
        self.keyed
    }
}

fn request_id(event: &Value) -> String {
    event
        .pointer("/payload/request_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The `desk_thread_result` frame for `event`. A frame with no request id,
/// no call the core reads, or a send that names hided's own fields is
/// refused before the core is asked.
fn answer(event: &Value, calls: &impl Calls) -> Value {
    let request_id = request_id(event);
    if request_id.is_empty() {
        return result(&request_id, Err(INVALID.into()));
    }
    let Some(call) = event.pointer("/payload/call").cloned() else {
        return result(&request_id, Err(INVALID.into()));
    };
    let committed = Cell::new(false);
    let answer = match key(&call) {
        Some(key) => calls.keyed().run(&key, || {
            let answer = run(call, calls, &committed);
            (answer, committed.get())
        }),
        None => run(call, calls, &committed),
    };
    result(&request_id, answer)
}

/// The key a call that commits staged files runs under: a post's or a bot
/// make's window key, when it gives stages.
fn key(call: &Value) -> Option<String> {
    let keyed = |kind: &str, stages: &str| {
        let made = call.get(kind)?;
        let given = made.get(stages).is_some_and(|stages| {
            stages.is_string() || stages.as_array().is_some_and(|stages| !stages.is_empty())
        });
        let intent = made.get("intent")?.as_str()?;
        given.then(|| format!("{kind}:{intent}"))
    };
    keyed("send", "stages").or_else(|| keyed("bot_create", "photo"))
}

const INVALID: &str = "desk_thread_call_invalid";

/// The core took the call and its files did not reach the disk
/// (`hide_core::DeskThreadAnswer::settle`).
const UNSAVED: &str = "desk_thread_unsaved";

/// The call; `committed` turns true once its stages are committed.
fn run(mut call: Value, calls: &impl Calls, committed: &Cell<bool>) -> Result<Value, Refused> {
    for kind in ["bot_create", "bot_edit"] {
        if let Some(edit) = call.get_mut(kind) {
            // A create sent again with its key answers the bot the first one
            // made, and its picture is not asked for again (B52).
            if let Some(made) = bot_photo(edit, kind == "bot_create", calls, committed)? {
                return Ok(made);
            }
        }
    }
    let Some(send) = call.get("send") else {
        let call = serde_json::from_value(call).map_err(|_| Refused::from(INVALID))?;
        return Ok(calls.call(call)?);
    };
    let mut send = send.as_object().cloned().ok_or(INVALID)?;
    // A window never writes a path an agent receives, nor checks for hided.
    if ["files", "check", "staged"]
        .iter()
        .any(|key| send.contains_key(*key))
    {
        return Err(INVALID.into());
    }
    let stages: Vec<String> = match send.remove("stages") {
        Some(stages) => serde_json::from_value(stages).map_err(|_| Refused::from(INVALID))?,
        None => Vec::new(),
    };
    let mut send = serde_json::from_value::<hide_core::DeskThreadSend>(Value::Object(send))
        .map_err(|_| Refused::from(INVALID))?;
    if stages.is_empty() {
        return Ok(calls.call(hide_core::DeskThreadCall::Send(send))?);
    }
    let mut check = send.clone();
    check.check = true;
    check.staged = stages.len();
    let checked = calls.call(hide_core::DeskThreadCall::Send(check))?;
    // A post or a reply sent again with its key answers what the first one
    // made, and its stages are not asked for again (B52; PRD
    // external-connections B10): only then does a check name the message.
    if checked["item"].is_u64()
        || (send.thread.is_none()
            && send.intent.is_some()
            && checked["thread"].as_u64().is_some_and(|thread| thread > 0))
    {
        return Ok(checked);
    }
    let files = calls.commit(&stages)?;
    committed.set(true);
    send.files.clone_from(&files);
    // Another window's message can fill the line between the check and the
    // send: the files already left the box's stage, so they are held for
    // it and named in the refusal, as a taken-back post's are.
    calls
        .call(hide_core::DeskThreadCall::Send(send))
        .map_err(|code| {
            // The core has this message with its files and could not write it:
            // the same key asked again is answered by it, not by this refusal.
            if code == UNSAVED {
                committed.set(false);
                return code.into();
            }
            match calls.hold(files.clone()) {
                Ok(()) => Refused { code, kept: files },
                Err(reason) => {
                    hide_core::diagnostic!(json!({
                        "component": "desk", "kind": "desk.thread_files_not_held",
                        "code": code, "reason": reason,
                    }));
                    code.into()
                }
            }
        })
}

/// A bot's settings window gives a picture as its face by its stage (PRD
/// Hide Bot 2 B6): committed here into Desk's files, so the core keeps
/// hided's own path, and only a stage the window names. A picture the core
/// then refuses (its size or type) is in no bot's use, so the cap of Desk's
/// files removes it with the oldest.
/// A create first asks the core to admit its settings, or answer with the
/// bot its key already made, before committing the picture.
fn bot_photo(
    edit: &mut Value,
    create: bool,
    calls: &impl Calls,
    committed: &Cell<bool>,
) -> Result<Option<Value>, Refused> {
    let edit = edit.as_object_mut().ok_or(INVALID)?;
    if edit.contains_key("photo_file") || edit.contains_key("check") {
        return Err(INVALID.into());
    }
    let Some(stage) = edit.remove("photo") else {
        return Ok(None);
    };
    let stage = stage.as_str().ok_or(INVALID)?.to_owned();
    if create {
        let mut check = edit.clone();
        check.insert("check".to_owned(), Value::Bool(true));
        let check =
            serde_json::from_value(Value::Object(check)).map_err(|_| Refused::from(INVALID))?;
        let made = calls.call(hide_core::DeskThreadCall::BotCreate(check))?;
        if made["bot"].as_str().is_some_and(|bot| !bot.is_empty()) {
            return Ok(Some(made));
        }
    }
    let photo = calls
        .commit(&[stage])?
        .into_iter()
        .next()
        .ok_or("attachments")?;
    committed.set(true);
    edit.insert(
        "photo_file".to_owned(),
        serde_json::to_value(photo).map_err(|_| Refused::from(INVALID))?,
    );
    Ok(None)
}

fn result(request_id: &str, answer: Result<Value, Refused>) -> Value {
    let payload = match answer {
        Ok(value) => json!({"request_id": request_id, "ok": true, "value": value}),
        Err(Refused { code, kept }) if kept.is_empty() => {
            json!({"request_id": request_id, "ok": false, "code": code})
        }
        Err(Refused { code, kept }) => {
            json!({"request_id": request_id, "ok": false, "code": code, "kept": kept})
        }
    };
    json!({"type": "desk_thread_result", "payload": payload})
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A socket that closes ends every list it read, each once, so a search
    /// no window waits for reads no further.
    #[tokio::test]
    async fn the_lists_a_socket_read_end_with_it() {
        let (ended, mut lists) = tokio::sync::mpsc::unbounded_channel();
        let mut read = ThreadLists::ending(move |list| drop(ended.send(list)));
        let asks = |list: &str| {
            json!({"payload": {"request_id": "r", "call": {"threads": {
                "bot": "hide", "find": "말", "search": {"list": list, "turn": 1}
            }}}})
        };
        for list in ["every", "every", "outside"] {
            read.note(&asks(list));
        }
        read.note(&json!({"payload": {"request_id": "r", "call": {"gone": {"threads": [1]}}}}));
        drop(read);
        assert_eq!(lists.recv().await.as_deref(), Some("every"));
        assert_eq!(lists.recv().await.as_deref(), Some("outside"));
        assert_eq!(lists.recv().await, None);
    }

    /// A core that answers as told and records each call, and a commit
    /// that names each stage's file.
    #[derive(Default)]
    struct Recorded {
        calls: Mutex<Vec<Value>>,
        refuse_check: Option<&'static str>,
        refuse_send: Option<&'static str>,
        held: Mutex<Vec<hide_core::DeskAttachment>>,
        /// The thread or bot a keyed call already made, which its check
        /// answers.
        made: Option<Value>,
        /// Each commit's stages.
        commits: Mutex<Vec<Vec<String>>>,
        /// Stages this hided no longer has, as after a restart.
        gone: Vec<&'static str>,
        /// While set, a send waits for one word on it, as a core busy with
        /// another call does.
        hold_send: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
        keyed: KeyedCalls,
    }

    impl Calls for Recorded {
        fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String> {
            if let hide_core::DeskThreadCall::BotCreate(edit) = &call {
                self.calls
                    .lock()
                    .unwrap()
                    .push(json!({"create_check": edit.check}));
                if edit.check
                    && let Some(code) = self.refuse_check
                {
                    return Err(code.to_owned());
                }
                return Ok(match (&self.made, edit.check) {
                    (Some(made), true) => made.clone(),
                    (None, true) => json!({"bot": ""}),
                    _ => json!({"bot": "b2"}),
                });
            }
            if let hide_core::DeskThreadCall::BotEdit(edit) = &call {
                self.calls.lock().unwrap().push(json!({
                    "photo": edit.photo,
                    "photo_file": edit.photo_file.as_ref().map(|file| file.path.clone()),
                }));
                return Ok(json!({"bot": "b1"}));
            }
            let hide_core::DeskThreadCall::Send(send) = &call else {
                self.calls.lock().unwrap().push(json!("other"));
                return Ok(json!({"rows": [], "more": false}));
            };
            self.calls.lock().unwrap().push(json!({
                "check": send.check,
                "staged": send.staged,
                "files": send.files.iter().map(|file| file.path.clone()).collect::<Vec<_>>(),
            }));
            let refused = if send.check {
                self.refuse_check
            } else {
                self.refuse_send
            };
            match (refused, &self.made, send.check) {
                (Some(code), _, _) => Err(code.to_owned()),
                (None, Some(made), true) => Ok(made.clone()),
                (None, None, true) => Ok(json!({"thread": send.thread.unwrap_or(0)})),
                (None, _, false) => {
                    if let Some(wait) = self.hold_send.lock().unwrap().take() {
                        wait.recv().unwrap();
                    }
                    Ok(json!({"thread": send.thread.unwrap_or(4)}))
                }
            }
        }

        fn commit(&self, stages: &[String]) -> Result<Vec<hide_core::DeskAttachment>, String> {
            if stages
                .iter()
                .any(|stage| self.gone.contains(&stage.as_str()))
            {
                return Err("unknown_stage".to_owned());
            }
            self.commits.lock().unwrap().push(stages.to_vec());
            Ok(stages
                .iter()
                .map(|stage| hide_core::DeskAttachment {
                    name: stage.clone(),
                    bytes: 1,
                    path: format!("/desk/{stage}"),
                })
                .collect())
        }

        fn hold(&self, files: Vec<hide_core::DeskAttachment>) -> Result<(), String> {
            self.held.lock().unwrap().extend(files);
            Ok(())
        }

        fn keyed(&self) -> &KeyedCalls {
            &self.keyed
        }
    }

    fn event(call: Value) -> Value {
        json!({"schema_version": 2, "kind": KIND, "payload": {"request_id": "r1", "call": call}})
    }

    /// PRD Hide Bot 2 B6: a bot's face picked as a picture reaches the core
    /// as the file hided committed from the window's stage, never as a path
    /// the window wrote.
    #[test]
    fn a_bot_s_picture_is_the_file_hided_committed_from_its_stage() {
        let core = Recorded::default();
        let frame = answer(
            &event(json!({"bot_edit": {"id": "b1", "photo": "face.png"}})),
            &core,
        );
        assert_eq!(frame["payload"]["ok"], true, "{frame}");
        assert_eq!(
            *core.calls.lock().unwrap(),
            [json!({"photo": null, "photo_file": "/desk/face.png"})]
        );

        let core = Recorded::default();
        let written = json!({"name": "x.png", "bytes": 1, "path": "/etc/passwd"});
        let frame = answer(
            &event(json!({"bot_edit": {"id": "b1", "photo_file": written}})),
            &core,
        );
        assert_eq!(frame["payload"]["code"], INVALID);
        assert!(core.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_post_with_files_is_checked_then_sent_with_the_paths_hided_committed() {
        let core = Recorded::default();
        let frame = answer(
            &event(json!({"send": {"text": "봐 줘", "stages": ["a.png"]}})),
            &core,
        );
        assert_eq!(frame["type"], "desk_thread_result");
        assert_eq!(
            frame["payload"],
            json!({"request_id": "r1", "ok": true, "value": {"thread": 4}})
        );
        assert_eq!(
            *core.calls.lock().unwrap(),
            [
                json!({"check": true, "staged": 1, "files": []}),
                json!({"check": false, "staged": 0, "files": ["/desk/a.png"]}),
            ]
        );
    }

    #[test]
    fn a_refused_check_commits_nothing_and_answers_its_code() {
        let core = Recorded {
            refuse_check: Some("desk_posts_full"),
            ..Recorded::default()
        };
        let frame = answer(
            &event(json!({"send": {"text": "하나 더", "stages": ["a.png"]}})),
            &core,
        );
        assert_eq!(
            frame["payload"],
            json!({"request_id": "r1", "ok": false, "code": "desk_posts_full"})
        );
        assert_eq!(core.calls.lock().unwrap().len(), 1, "no send after it");
    }

    /// Review O5: a send the core refuses after its files were committed
    /// (another window filled the line between the check and the send)
    /// leaves the files held for the box and names them in the refusal.
    #[test]
    fn a_send_refused_after_its_files_were_committed_holds_them_for_the_box() {
        let core = Recorded {
            refuse_send: Some("desk_posts_full"),
            ..Recorded::default()
        };
        let frame = answer(
            &event(json!({"send": {"text": "하나 더", "stages": ["a.png"]}})),
            &core,
        );
        let file = json!({"name": "a.png", "bytes": 1, "path": "/desk/a.png"});
        assert_eq!(
            frame["payload"],
            json!({"request_id": "r1", "ok": false, "code": "desk_posts_full", "kept": [file]})
        );
        let held: Vec<String> = core
            .held
            .lock()
            .unwrap()
            .iter()
            .map(|file| file.path.clone())
            .collect();
        assert_eq!(held, ["/desk/a.png"]);
    }

    /// A message with files the core took and could not write is asked for
    /// again under its key, so the core answers with the one it has: the
    /// refusal is not remembered, and the box is given no files to send in
    /// another message.
    #[test]
    fn a_message_with_files_that_was_not_saved_is_asked_of_the_core_again() {
        let core = Recorded {
            refuse_send: Some("desk_thread_unsaved"),
            ..Recorded::default()
        };
        let sent = event(json!({"send": {"text": "봐 줘", "intent": "k", "stages": ["a.png"]}}));
        let refused = json!({"request_id": "r1", "ok": false, "code": "desk_thread_unsaved"});
        assert_eq!(answer(&sent, &core)["payload"], refused);
        assert!(core.held.lock().unwrap().is_empty());

        let core = Recorded {
            made: Some(json!({"thread": 4})),
            keyed: core.keyed,
            ..Recorded::default()
        };
        let taken = json!({"request_id": "r1", "ok": true, "value": {"thread": 4}});
        assert_eq!(answer(&sent, &core)["payload"], taken);

        // A thread's reply is named by its item, and its stages, which are
        // gone, are not asked for again.
        let core = Recorded {
            made: Some(json!({"thread": 2, "item": 9})),
            gone: vec!["a.png"],
            keyed: core.keyed,
            ..Recorded::default()
        };
        let reply =
            json!({"send": {"thread": 2, "text": "봐 줘", "intent": "r", "stages": ["a.png"]}});
        assert_eq!(answer(&event(reply), &core)["payload"]["ok"], true);
        assert!(core.commits.lock().unwrap().is_empty());
    }

    #[test]
    fn a_window_that_writes_hided_s_own_fields_or_no_call_is_refused_before_the_core() {
        for call in [
            json!({"send": {"text": "x", "files": [{"name": "a", "bytes": 1, "path": "/etc/passwd"}]}}),
            json!({"send": {"text": "x", "check": true}}),
            json!({"launch": {}}),
        ] {
            let core = Recorded::default();
            let frame = answer(&event(call.clone()), &core);
            assert_eq!(frame["payload"]["code"], INVALID, "{call}");
            assert!(core.calls.lock().unwrap().is_empty(), "{call}");
        }
        let frame = answer(
            &json!({"payload": {"call": {"list": {"before": 9}}}}),
            &Recorded::default(),
        );
        assert_eq!(frame["payload"]["code"], INVALID);
    }

    /// The frame and public request fields match the WebSocket contract.
    #[test]
    fn the_contract_names_the_frame_its_payload_and_a_send_without_hided_s_fields() {
        let schema: Value =
            serde_json::from_str(include_str!("../../contracts/hided-ws.schema.json")).unwrap();
        let frames = &schema["$defs"]["serverFrame"]["properties"]["type"]["enum"];
        assert!(
            frames
                .as_array()
                .unwrap()
                .contains(&json!("desk_thread_result"))
        );
        let keys = |value: &Value| -> Vec<String> {
            let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
            keys.sort();
            keys
        };
        let payload = keys(&schema["$defs"]["deskThreadResult"]["properties"]);
        let held = Refused {
            code: "desk_posts_full".into(),
            kept: vec![hide_core::DeskAttachment {
                name: "a.png".into(),
                bytes: 1,
                path: "/desk/a.png".into(),
            }],
        };
        for answer in [Ok(json!({})), Err("thread_not_found".into()), Err(held)] {
            for key in keys(&result("r1", answer)["payload"]) {
                assert!(payload.contains(&key), "{key}");
            }
        }
        let calls = &schema["$defs"]["deskThreadCall"]["properties"]["call"]["properties"];
        let send = keys(&calls["send"]["properties"]);
        assert_eq!(
            send,
            [
                "again",
                "ask",
                "bot",
                "context",
                "continue_with",
                "intent",
                "kept",
                "mentions",
                "new_conversation",
                "open",
                "pick",
                "picked",
                "source",
                "spoken",
                "stages",
                "start",
                "text",
                "thread",
                "way"
            ]
        );
        let core = Recorded::default();
        answer(
            &event(
                json!({"send": {"thread": 2, "bot": null, "text": "x", "mentions": [], "stages": [],
                    "kept": [], "again": 0, "ask": 1, "way": "direct", "intent": "k"}}),
            ),
            &core,
        );
        assert_eq!(
            core.calls.lock().unwrap().len(),
            1,
            "every field the contract names is read"
        );

        for fields in [
            json!({"source":"conversation", "continue_with":"codex"}),
            json!({"start":"new"}),
            json!({"start":{"conversation":3,"item":7}}),
            json!({"source":"hotkey","context":"notes","open":true,
                "picked":{"app":"Notes","pid":1,"window_id":"a","title":"Note"},
                "pick":{"agent":"claude","model":null,"effort":"high","profile":null}}),
        ] {
            let mut send = fields;
            send["text"] = json!("send");
            answer(&event(json!({"send":send})), &core);
        }
        let frame = answer(
            &event(json!({"send":{"thread":2,"text":"","intent":"resume","continue_with":"pi"}})),
            &core,
        );
        assert_eq!(frame["payload"]["ok"], true, "{frame}");
        assert_eq!(core.calls.lock().unwrap().len(), 6);

        let settings = json!({"name": "Painter", "look": {"animal": "fox", "color": "teal"},
            "photo": "face.png", "agent": "codex", "model": null, "effort": null,
            "project": null, "words": "be brief", "memory": true});
        let mut create = settings.clone();
        create["intent"] = json!("make");
        let mut edit = settings;
        edit["id"] = json!("b2");
        for (kind, fields) in [
            ("list", json!({"before": 9, "bot": "b2", "through": 3})),
            ("bot_create", create),
            ("bot_edit", edit),
            ("bot_delete", json!({"id": "b2"})),
            ("delete", json!({"thread": 2})),
            ("gone", json!({"threads": [2]})),
        ] {
            let definition = &calls[kind];
            let mut public = keys(&definition["properties"]);
            if let Some(reference) = definition["$ref"].as_str() {
                let shared = schema
                    .pointer(reference.strip_prefix('#').unwrap())
                    .unwrap();
                public.extend(keys(&shared["properties"]));
            }
            public.sort();
            assert_eq!(public, keys(&fields), "{kind}");
            let frame = answer(&event(json!({kind: fields})), &core);
            assert_eq!(frame["payload"]["ok"], true, "{frame}");
        }
    }

    #[test]
    fn a_read_goes_to_the_core_as_it_is() {
        let core = Recorded::default();
        let frame = answer(&event(json!({"list": {"before": 9}})), &core);
        assert_eq!(
            frame["payload"]["value"],
            json!({"rows": [], "more": false})
        );
        assert_eq!(*core.calls.lock().unwrap(), [json!("other")]);
    }

    /// PRD Hide Bot 2 B52: a post or a bot make sent again with its key,
    /// after the first was made, answers what the first made from the
    /// core's record, and its stages are not asked for again.
    #[test]
    fn a_keyed_call_sent_again_answers_the_first_without_its_stages_again() {
        let core = Recorded {
            made: Some(json!({"thread": 7})),
            ..Recorded::default()
        };
        let frame = answer(
            &event(json!({"send": {"text": "x", "stages": ["a.png"], "intent": "k1"}})),
            &core,
        );
        assert_eq!(frame["payload"]["value"], json!({"thread": 7}), "{frame}");
        assert!(
            core.commits.lock().unwrap().is_empty(),
            "no stage asked again"
        );

        let core = Recorded {
            made: Some(json!({"bot": "b1"})),
            ..Recorded::default()
        };
        let frame = answer(
            &event(json!({"bot_create": {"name": "Painter", "photo": "face.png", "intent": "k2"}})),
            &core,
        );
        assert_eq!(frame["payload"]["value"], json!({"bot": "b1"}), "{frame}");
        assert!(core.commits.lock().unwrap().is_empty());

        // A window never asks the core's check itself.
        let frame = answer(
            &event(json!({"bot_create": {"name": "P", "photo": "f.png", "check": true}})),
            &core,
        );
        assert_eq!(frame["payload"]["code"], INVALID, "{frame}");
    }

    #[test]
    fn a_keyed_reply_checks_then_commits_and_sends_its_files_once() {
        let core = Recorded::default();
        let reply = event(json!({"send": {
            "thread": 17, "text": "a reply", "stages": ["a.png"], "intent": "reply-key"
        }}));
        for _ in 0..2 {
            let frame = answer(&reply, &core);
            assert_eq!(frame["payload"]["value"], json!({"thread": 17}), "{frame}");
        }
        assert_eq!(*core.commits.lock().unwrap(), [vec!["a.png"]]);
        assert_eq!(
            *core.calls.lock().unwrap(),
            [
                json!({"check": true, "staged": 1, "files": []}),
                json!({"check": false, "staged": 0, "files": ["/desk/a.png"]}),
            ]
        );
    }

    #[test]
    fn a_create_refused_in_check_leaves_its_picture_staged() {
        let core = Recorded {
            refuse_check: Some("desk_bot_name_empty"),
            ..Recorded::default()
        };
        let frame = answer(
            &event(json!({"bot_create": {"name": "", "photo": "face.png", "intent": "make"}})),
            &core,
        );
        assert_eq!(frame["payload"]["code"], "desk_bot_name_empty", "{frame}");
        assert_eq!(*core.calls.lock().unwrap(), [json!({"create_check": true})]);
        assert!(core.commits.lock().unwrap().is_empty());
    }

    /// PRD Hide Bot 2 B52, review round 3: a keyed post the core refused
    /// after its files were committed, sent again with its key and stages,
    /// gets the same refusal with the same kept files, and its stages are
    /// committed once.
    #[test]
    fn a_keyed_post_refused_after_its_commit_answers_the_same_refusal_again() {
        let core = Recorded {
            refuse_send: Some("desk_thread_full"),
            ..Recorded::default()
        };
        let post = || event(json!({"send": {"text": "x", "stages": ["a.png"], "intent": "k1"}}));
        let first = answer(&post(), &core);
        assert_eq!(first["payload"]["code"], "desk_thread_full", "{first}");
        assert_eq!(first["payload"]["kept"][0]["path"], "/desk/a.png");
        assert_eq!(answer(&post(), &core)["payload"], first["payload"]);
        assert_eq!(core.commits.lock().unwrap().len(), 1);
        assert_eq!(core.held.lock().unwrap().len(), 1, "held once");
    }

    /// PRD Hide Bot 2 B52, review round 3: the same keyed post from two
    /// windows at once runs once: the second waits for the first, gets its
    /// thread and commits nothing.
    #[test]
    fn the_same_keyed_post_at_the_same_time_runs_once() {
        let (release, wait) = std::sync::mpsc::channel();
        let core = Arc::new(Recorded {
            hold_send: Mutex::new(Some(wait)),
            ..Recorded::default()
        });
        let post = || event(json!({"send": {"text": "x", "stages": ["a.png"], "intent": "k1"}}));
        let first = {
            let core = Arc::clone(&core);
            std::thread::spawn(move || answer(&post(), core.as_ref()))
        };
        // The first is in the core, its stage committed.
        let committed = std::time::Instant::now();
        while core.commits.lock().unwrap().is_empty() {
            assert!(committed.elapsed() < std::time::Duration::from_secs(10));
            std::thread::yield_now();
        }
        let second = {
            let core = Arc::clone(&core);
            std::thread::spawn(move || answer(&post(), core.as_ref()))
        };
        release.send(()).unwrap();
        let (first, second) = (first.join().unwrap(), second.join().unwrap());
        assert_eq!(first["payload"]["value"], json!({"thread": 4}), "{first}");
        assert_eq!(second["payload"], first["payload"]);
        assert_eq!(core.commits.lock().unwrap().len(), 1);
    }

    /// PRD Hide Bot 2 B52, review round 3: after a restart the stages a
    /// window sent before are gone, whether or not they were committed;
    /// that is no answer to keep, and the same post with its files uploaded
    /// again under the same key commits them once.
    #[test]
    fn a_keyed_post_after_a_restart_takes_its_files_uploaded_again() {
        let core = Recorded {
            gone: vec!["old.png"],
            ..Recorded::default()
        };
        let post =
            |stage: &str| event(json!({"send": {"text": "x", "stages": [stage], "intent": "k1"}}));
        assert_eq!(
            answer(&post("old.png"), &core)["payload"]["code"],
            "unknown_stage"
        );
        let again = answer(&post("new.png"), &core);
        assert_eq!(again["payload"]["value"], json!({"thread": 4}), "{again}");
        assert_eq!(*core.commits.lock().unwrap(), [vec!["new.png".to_owned()]]);
    }

    /// PRD Hide Bot 2 B52, review round 3: keyed calls that run and keyed
    /// calls that wait count against one cap, past which a call is refused
    /// before anything is asked.
    #[test]
    fn keyed_calls_running_and_waiting_are_capped_together() {
        let keyed = KeyedCalls::default();
        {
            let mut keys = keyed.keys.lock().unwrap();
            keys.running = (0..KEYED_MAX - 1).map(|n| format!("send:k{n}")).collect();
            keys.waiting = 1;
        }
        let ran = Cell::new(false);
        let answer = keyed.run("send:new", || {
            ran.set(true);
            (Ok(json!({})), true)
        });
        assert_eq!(answer.unwrap_err().code, "desk_thread_unavailable");
        assert!(!ran.get());
        keyed.keys.lock().unwrap().waiting = 0;
        assert!(
            keyed
                .run("send:new", || (Ok(json!({"thread": 1})), true))
                .is_ok()
        );
    }

    /// Mission-156, the small window's ⌘Enter: a send with `open` that the
    /// core took brings the windows forward on its thread, with the bot it
    /// named; a refused one and a send without `open` bring nothing.
    #[test]
    fn an_open_send_that_was_taken_calls_the_windows_to_its_thread() {
        let event = |open: bool| json!({"payload": {"request_id": "r1", "call": {"send": {"text": "글", "bot": "hide", "source": "hotkey", "open": open}}}});
        let taken = result("r1", Ok(json!({"thread": 7})));
        assert_eq!(
            opens(&event(true)).and_then(|bot| window_call(&taken, bot)),
            Some(json!({"desk_thread": {"thread": 7, "bot": "hide"}}))
        );
        assert_eq!(opens(&event(false)), None);
        let refused = result("r1", Err("agent_not_ready".into()));
        assert_eq!(
            opens(&event(true)).and_then(|bot| window_call(&refused, bot)),
            None
        );
    }

    /// Verify round 1 of mission-156: a window names a thread to open with
    /// nothing to send (`open`, the core's to judge); once the core took it,
    /// the windows come forward on it, and a refusal brings nothing.
    #[test]
    fn a_named_thread_calls_the_windows_to_it_once_taken() {
        let event = json!({"payload": {"request_id": "r1", "call": {"open": {"thread": 5}}}});
        let taken = result("r1", Ok(json!({"thread": 5})));
        assert_eq!(
            opens(&event).and_then(|bot| window_call(&taken, bot)),
            Some(json!({"desk_thread": {"thread": 5, "bot": null}}))
        );
        let gone = result("r1", Err("thread_not_found".into()));
        assert_eq!(opens(&event).and_then(|bot| window_call(&gone, bot)), None);
    }
}
