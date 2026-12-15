//! An outside connection's talk with Hide Bot (PRD external-connections
//! B6-B15, D-27, D-30, D-31): `hide bot send|reply`, whose files on this
//! machine are copied into Hide Bot's files as a window's upload is, and
//! `hide bot read --wait`, which reads the thread again as Hide moves until
//! one of the wait's ends holds. The core holds the connection to what its
//! kind lets it (`Core::desk_thread_talk`, `Core::desk_thread_command`).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use hide_core::{DESK_CONNECTION_IN_FLIGHT, DESK_WAIT_MS, DeskThreadCommand, DeskWaitEnd};
use serde_json::{Value, json};
use tokio::sync::{broadcast, watch};

use crate::attachments::Attachments;
use crate::core::CoreHandle;
use crate::desk_thread_call::KeyedCalls;
use crate::server::LocalSeat;

/// The waits each connection holds open (`read --wait`), at most
/// [`DESK_CONNECTION_IN_FLIGHT`] each (D-30, D-36 #15) and [`WAITS_MAX`]
/// in all: a wait holds a worker of hided and its socket for up to ten
/// minutes, and counts here, not among this machine's places for windows
/// and commands (`MAX_CLIENTS`).
#[derive(Default)]
pub struct Waits {
    held: Mutex<HashMap<String, usize>>,
}

/// What the daemon keeps of the connections' talk with Hide Bot: their
/// waits and the copies their reads made of devices' reply files.
#[derive(Default)]
pub struct Talk {
    pub waits: Waits,
    copies: DeviceCopies,
}

/// The copies a connection's reads made of devices' reply files, each by
/// the file and the stamp it had when copied: the same unchanged file read
/// again answers the same copy instead of a new one (review round 1, O2),
/// at most [`COPIES_KEPT`], the oldest first out.
#[derive(Default)]
struct DeviceCopies(Mutex<std::collections::VecDeque<(CopyKey, String)>>);

#[derive(Clone, Debug, Eq, PartialEq)]
struct CopyKey {
    device: String,
    root: String,
    path: String,
    stamp: hide_node_link::bytes::FileStamp,
}

/// As many copies as Hide Bot's files keep.
const COPIES_KEPT: usize = 64;

impl DeviceCopies {
    /// The copy of `key`, while it is still in Hide Bot's files.
    fn of(&self, key: &CopyKey) -> Option<String> {
        let copies = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        copies
            .iter()
            .rev()
            .find(|(kept, _)| kept == key)
            .map(|(_, path)| path.clone())
            .filter(|path| std::path::Path::new(path).is_file())
    }

    fn keep(&self, key: CopyKey, path: String) {
        let mut copies = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        copies.retain(|(kept, _)| *kept != key);
        if copies.len() >= COPIES_KEPT {
            copies.pop_front();
        }
        copies.push_back((key, path));
    }
}

/// The waits every connection holds together, at most: as many as the
/// connections a Hide keeps (`hide_core::access::MAX_CONNECTIONS`).
const WAITS_MAX: usize = hide_core::access::MAX_CONNECTIONS;

/// One wait's place, given back however the wait ends.
struct Held<'a> {
    waits: &'a Waits,
    caller: String,
}

impl Waits {
    /// A wait of `caller`, counted against its connection: the same
    /// connection run from another folder is the same connection, its
    /// caller id naming the folder as well (review round 2).
    fn take(&self, caller: &str) -> Result<Held<'_>, String> {
        let connection = match hide_core::workspace_control::Caller::parse(caller) {
            hide_core::workspace_control::Caller::Access { connection, .. } => {
                if hide_core::access::is_local(connection) {
                    hide_core::access::LOCAL
                } else {
                    connection
                }
            }
            _ => caller,
        };
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if held.values().sum::<usize>() >= WAITS_MAX {
            hide_core::diagnostic!(json!({
                "component": "desk_talk",
                "kind": "waits.full",
                "connection": connection,
            }));
            return Err(hide_core::access::IN_FLIGHT.to_owned());
        }
        let count = held.entry(connection.to_owned()).or_default();
        if *count >= DESK_CONNECTION_IN_FLIGHT {
            return Err(hide_core::access::IN_FLIGHT.to_owned());
        }
        *count += 1;
        Ok(Held {
            waits: self,
            caller: connection.to_owned(),
        })
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut held = self
            .waits
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = held.get_mut(&self.caller) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.caller);
            }
        }
    }
}

/// Reads again at most this often while a wait goes on, however often Hide
/// announces a change: a turn's words move it many times a second.
const WAIT_READ_EVERY: Duration = Duration::from_millis(250);

/// `hide thread|bot read --wait` by `caller`: the read, once the thread
/// says why the wait ends, the connection or its bot ended, Hide Bot was
/// switched off, or [`DESK_WAIT_MS`] passed (D-31); `ended` says which.
/// The caller's socket owns it: `left` turning true, as that socket closes,
/// ends it and gives its slot back (review round 1, O1). `seat` is the
/// socket's place among this machine's clients, given up once the wait is
/// admitted: a wait the caps refuse keeps it while it lives.
fn read_waiting(
    core: &CoreHandle,
    waits: &Waits,
    (device, caller): (&str, &str),
    command: DeskThreadCommand,
    (left, seat): (watch::Receiver<bool>, Option<LocalSeat>),
) -> Result<Value, String> {
    let _held = waits.take(caller)?;
    // Admitted: the wait is held to the waits' own caps now, not to one of
    // this machine's places.
    drop(seat);
    let changes = core.notify.subscribe();
    let mut last = command.clone();
    if let DeskThreadCommand::Read { wait, .. } = &mut last {
        *wait = false;
    }
    wait_for_end(
        || core.desk_thread_command(device, caller, command.clone()),
        || core.desk_thread_command(device, caller, last),
        (changes, left),
        Instant::now() + Duration::from_millis(DESK_WAIT_MS),
    )
}

/// The wait itself: `read` again on each change Hide announces, until its
/// page says why the wait ends or a refusal ends the connection, and at
/// `deadline` the thread as `last` reads it, marked as timed out. The first
/// read's refusal is the command's own; once it waits, a refusal that ends
/// the connection ends the wait instead, and so does its caller leaving.
fn wait_for_end(
    mut read: impl FnMut() -> Result<Value, String>,
    last: impl FnOnce() -> Result<Value, String>,
    (mut changes, mut left): (broadcast::Receiver<()>, watch::Receiver<bool>),
    deadline: Instant,
) -> Result<Value, String> {
    // Its own timer, made and awaited on this runtime, so the wait needs no
    // other runtime around the blocking thread it holds.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "desk_thread_unavailable".to_owned())?;
    let mut waited = false;
    loop {
        let read_at = Instant::now();
        let page = match read() {
            Ok(page) => page,
            Err(code) if waited => {
                return ended_by(&code)
                    .map(|ended| json!({ "ended": ended }))
                    .ok_or(code);
            }
            Err(code) => return Err(code),
        };
        waited = true;
        if !page["ended"].is_null() {
            return Ok(page);
        }
        let left_for = deadline.saturating_duration_since(Instant::now());
        if left_for.is_zero() {
            return timed_out(last);
        }
        let changed = runtime.block_on(async {
            tokio::select! {
                changed = tokio::time::timeout(left_for, changes.recv()) => Some(changed),
                // A sender gone is a caller gone too.
                _ = left.wait_for(|left| *left) => None,
            }
        });
        match changed {
            None => return Ok(json!({ "ended": DeskWaitEnd::Disconnected })),
            Some(Err(_)) => return timed_out(last),
            Some(Ok(Ok(()) | Err(broadcast::error::RecvError::Lagged(_)))) => {}
            Some(Ok(Err(broadcast::error::RecvError::Closed))) => {
                return Err("desk_thread_unavailable".to_owned());
            }
        }
        // The changes that land meanwhile are read together by the next
        // read, which holds its rate under a stream of a turn's words.
        let next = (read_at + WAIT_READ_EVERY).min(deadline);
        runtime.block_on(async { tokio::time::sleep_until(next.into()).await });
    }
}

/// The thread as `last` reads it when the wait ran out.
fn timed_out(last: impl FnOnce() -> Result<Value, String>) -> Result<Value, String> {
    let mut page = last()?;
    page["ended"] = json!(DeskWaitEnd::Timeout);
    Ok(page)
}

/// The end a refusal of the connection is (B27, B29, B30); none for any
/// other refusal, which the wait answers as it is.
fn ended_by(code: &str) -> Option<DeskWaitEnd> {
    match code {
        "access_bot_deleted" => Some(DeskWaitEnd::BotDeleted),
        "access_bot_off" => Some(DeskWaitEnd::HideBotOff),
        "access_revoked" | "access_reapprove" | "access_unavailable" | "credential_expired" => {
            Some(DeskWaitEnd::Disconnected)
        }
        _ => None,
    }
}

/// `hide bot send|reply` by `caller` (B6, B7, B14): its files are staged
/// from their paths on this machine, then the post or reply goes as a
/// window's does. A file that cannot be read, or one past a message's caps,
/// refuses the message, and nothing is sent.
pub fn send(
    core: &CoreHandle,
    attachments: &Attachments,
    keyed: &KeyedCalls,
    caller: &str,
    command: DeskThreadCommand,
) -> Result<Value, String> {
    let (thread, bot, text, files, intent, from) = match command {
        DeskThreadCommand::Send {
            bot,
            text,
            files,
            intent,
            from,
        } => (None, bot, text, files, intent, from),
        DeskThreadCommand::Reply {
            thread,
            text,
            files,
            intent,
            from,
        } => (Some(thread), None, text, files, intent, from),
        _ => return Err("invalid_request".to_owned()),
    };
    // Only an outside connection posts here; anyone else is refused before
    // a file of theirs is read (review round 1, m1).
    if !matches!(
        hide_core::workspace_control::Caller::parse(caller),
        hide_core::workspace_control::Caller::Access { .. }
    ) {
        return Err("invalid_request".to_owned());
    }
    if files.len() > crate::attachments::MAX_FILES {
        return Err("too_many_files".to_owned());
    }
    let mut stages = Vec::new();
    for file in &files {
        let path = std::path::Path::new(file);
        let staged = if path.is_absolute() {
            attachments.stage_file(path)
        } else {
            Err("file_not_absolute")
        };
        match staged {
            Ok(stage) => stages.push(stage),
            Err(code) => {
                for stage in &stages {
                    attachments.discard(stage);
                }
                return Err(code.to_owned());
            }
        }
    }
    let mut send = json!({ "text": text });
    if let Some(thread) = thread {
        send["thread"] = json!(thread);
    }
    if let Some(bot) = bot {
        send["bot"] = json!(bot);
    }
    if let Some(intent) = intent {
        send["intent"] = json!(intent);
    }
    if !stages.is_empty() {
        send["stages"] = json!(stages);
    }
    crate::desk_thread_call::talk(core, attachments, keyed, caller, send, from)
}

/// A relay bot connection's read (mission-157 D6, D7): bounded to `max_wait`
/// when waiting, never copies files on this machine, and scrubs this machine's
/// filesystem paths from the returned page.
pub fn read_remote(
    core: &CoreHandle,
    waits: &Waits,
    (device, caller): (&str, &str),
    command: DeskThreadCommand,
    left: watch::Receiver<bool>,
    max_wait: Duration,
) -> Result<Value, String> {
    let mut page = match command {
        DeskThreadCommand::Read { wait: true, .. } => {
            let _held = waits.take(caller)?;
            let changes = core.notify.subscribe();
            let mut last = command.clone();
            if let DeskThreadCommand::Read { wait, .. } = &mut last {
                *wait = false;
            }
            wait_for_end(
                || core.desk_thread_command(device, caller, command.clone()),
                || core.desk_thread_command(device, caller, last),
                (changes, left),
                Instant::now() + max_wait,
            )?
        }
        command => core.desk_thread_command(device, caller, command)?,
    };
    scrub_read_paths(&mut page);
    Ok(page)
}

fn scrub_attachment_paths(container: &mut Value) {
    if let Some(attachments) = container
        .get_mut("attachments")
        .and_then(Value::as_array_mut)
    {
        for attachment in attachments {
            if let Some(object) = attachment.as_object_mut() {
                object.remove("path");
            }
        }
    }
}

fn scrub_project_text(value: &mut Value, known: &[(String, String)]) {
    let Some(mut body) = value.as_str().map(str::to_owned) else {
        return;
    };
    for (id, name) in known {
        body = body.replace(&format!("@project({id} {name})"), &format!("@{name}"));
    }
    let mut out = String::with_capacity(body.len());
    let mut rest = body.as_str();
    while let Some(pos) = rest.find("@project(") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + "@project(".len()..];
        let Some(end) = after.find(')') else {
            out.push_str(&rest[pos..]);
            rest = "";
            break;
        };
        let inner = &after[..end];
        if let Some((_, name)) = inner.rsplit_once(' ')
            && !name.is_empty()
        {
            out.push('@');
            out.push_str(name);
        } else {
            out.push_str(&rest[pos..pos + "@project(".len() + end + 1]);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    *value = json!(out);
}

/// Removes this machine's filesystem paths from a thread list before sending it
/// to a remote bot connection over the relay (mission-157 D7).
pub(crate) fn scrub_list_paths(list: &mut Value) {
    let Some(threads) = list.get_mut("threads").and_then(Value::as_array_mut) else {
        return;
    };
    for row in threads {
        scrub_attachment_paths(row);
        let mut known = Vec::new();
        if let Some(projects) = row.get_mut("projects").and_then(Value::as_array_mut) {
            for project in projects {
                if let (Some(id), Some(label)) = (
                    project.get("id").and_then(Value::as_str).map(str::to_owned),
                    project
                        .get("label")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                ) {
                    known.push((id, label.clone()));
                    if let Some(object) = project.as_object_mut() {
                        object.insert("id".to_owned(), json!(label));
                    }
                }
            }
        }
        for field in ["text", "title", "working_line", "summary"] {
            if let Some(value) = row.get_mut(field) {
                scrub_project_text(value, &known);
            }
        }
        if let Some(preview) = row.get_mut("preview") {
            for field in ["text", "line"] {
                if let Some(value) = preview.get_mut(field) {
                    scrub_project_text(value, &known);
                }
            }
        }
    }
}

/// Removes this machine's filesystem paths from a thread page before sending it
/// to a remote bot connection over the relay (mission-157 D7).
pub(crate) fn scrub_read_paths(page: &mut Value) {
    fn scrub_message(container: &mut Value) {
        scrub_attachment_paths(container);
        let mut project_mentions = Vec::new();
        if let Some(mentions) = container.get_mut("mentions").and_then(Value::as_array_mut) {
            for mention in mentions {
                if mention.get("kind").and_then(Value::as_str) == Some("project")
                    && let (Some(id), Some(name)) = (
                        mention.get("id").and_then(Value::as_str).map(str::to_owned),
                        mention
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                    )
                {
                    project_mentions.push((id, name.clone()));
                    if let Some(object) = mention.as_object_mut() {
                        object.insert("id".to_owned(), json!(name));
                    }
                }
            }
        }
        if let Some(text) = container.get_mut("text") {
            scrub_project_text(text, &project_mentions);
        }
    }
    fn scrub_card_outputs(card: &mut Value) {
        if let Some(outputs) = card.get_mut("outputs").and_then(Value::as_array_mut) {
            for output in outputs {
                if let Some(object) = output.as_object_mut() {
                    object.remove("checkout");
                    object.remove("path");
                    object.remove("thumb");
                }
            }
        }
    }
    if let Some(head) = page.get_mut("head") {
        scrub_message(head);
    }
    if let Some(queued) = page.get_mut("queued").and_then(Value::as_array_mut) {
        for message in queued {
            scrub_message(message);
        }
    }
    if let Some(items) = page.get_mut("items").and_then(Value::as_array_mut) {
        for item in items {
            scrub_message(item);
            if let Some(files) = item.get_mut("files").and_then(Value::as_array_mut) {
                for file in files {
                    let name = file
                        .get("path")
                        .and_then(Value::as_str)
                        .or_else(|| file.get("name").and_then(Value::as_str))
                        .map(|path| path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned())
                        .unwrap_or_default();
                    *file = json!({ "name": name, "error": "bot_files_unsupported" });
                }
            }
        }
    }
    if let Some(records) = page.get_mut("records").and_then(Value::as_array_mut) {
        for record in records {
            if let Some(object) = record.as_object_mut() {
                object.remove("cwd");
                object.remove("path");
            }
        }
    }
    if let Some(cards) = page.get_mut("cards").and_then(Value::as_array_mut) {
        for card in cards {
            scrub_card_outputs(card);
        }
    }
    if let Some(spawned) = page.get_mut("spawned").and_then(Value::as_array_mut) {
        for tab in spawned {
            if let Some(card) = tab.get_mut("card") {
                scrub_card_outputs(card);
            }
        }
    }
}

/// A connection's read (B8, B15): the files its replies carry, each as a
/// path of this machine, a file on another machine copied into Hide Bot's
/// files first, under a message's caps. A file that could not come says why
/// in its place, and the rest of the page comes as it is.
pub fn read(
    core: &CoreHandle,
    (attachments, talk): (&Attachments, &Talk),
    (device, caller): (&str, &str),
    command: DeskThreadCommand,
    (left, seat): (watch::Receiver<bool>, Option<LocalSeat>),
) -> Result<Value, String> {
    let mut page = match command {
        DeskThreadCommand::Read { wait: true, .. } => {
            read_waiting(core, &talk.waits, (device, caller), command, (left, seat))?
        }
        command => core.desk_thread_command(device, caller, command)?,
    };
    if matches!(
        hide_core::workspace_control::Caller::parse(caller),
        hide_core::workspace_control::Caller::Access { .. }
    ) {
        local_files(core, (attachments, &talk.copies), &mut page);
    }
    Ok(page)
}

/// Where a page's reply files come from: this machine's node, and another
/// device's node through its link.
trait Devices {
    fn node(&self) -> &str;
    fn link(
        &self,
        device: &str,
    ) -> Result<std::sync::Arc<dyn hide_core::node_access::NodeLink>, String>;
    fn in_use(&self) -> Result<Vec<String>, String>;
}

impl Devices for CoreHandle {
    fn node(&self) -> &str {
        CoreHandle::node(self).as_str()
    }

    fn link(
        &self,
        device: &str,
    ) -> Result<std::sync::Arc<dyn hide_core::node_access::NodeLink>, String> {
        self.node_link(device)
    }

    fn in_use(&self) -> Result<Vec<String>, String> {
        self.desk_files_in_use()
    }
}

/// Each reply's files of `page`, as [`read`] gives them.
fn local_files(
    core: &dyn Devices,
    (attachments, copies): (&Attachments, &DeviceCopies),
    page: &mut Value,
) {
    let items = page
        .get_mut("items")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten();
    for files in items.filter_map(|item| item.get_mut("files").and_then(Value::as_array_mut)) {
        for file in files {
            *file = match serde_json::from_value::<hide_core::DeskReplyFile>(file.clone()) {
                Ok(carried) => local_file(core, (attachments, copies), &carried),
                Err(_) => json!({ "error": "file_unavailable" }),
            };
        }
    }
}

fn local_file(
    core: &dyn Devices,
    (attachments, copies): (&Attachments, &DeviceCopies),
    file: &hide_core::DeskReplyFile,
) -> Value {
    let name = file
        .path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&file.path)
        .to_owned();
    if file.device == core.node() {
        return json!({ "name": name, "path": file.path });
    }
    match copy_from_device(core, (attachments, copies), file, &name) {
        Ok(path) => json!({ "name": name, "path": path }),
        Err(code) => json!({ "name": name, "device": file.device, "error": code }),
    }
}

/// A device's file read whole through its node link, as a View's page reads
/// a checkout's file there (`browser_routes`), and kept in Hide Bot's files
/// on this machine: its path here.
fn copy_from_device(
    core: &dyn Devices,
    (attachments, copies): (&Attachments, &DeviceCopies),
    file: &hide_core::DeskReplyFile,
    name: &str,
) -> Result<String, &'static str> {
    let link = core.link(&file.device).map_err(|_| "device_unavailable")?;
    let in_use = || core.in_use().map_err(|_| DEVICE_FILE);
    copy_from_link(link.as_ref(), (attachments, copies), file, name, in_use)
}

/// A reply's file another machine could not hand over whole.
const DEVICE_FILE: &str = "device_file_unavailable";

/// The copy here of a device's file: the one a read already made while
/// the file is unchanged, else a new one, read whole.
fn copy_from_link(
    link: &dyn hide_core::node_access::NodeLink,
    (attachments, copies): (&Attachments, &DeviceCopies),
    file: &hide_core::DeskReplyFile,
    name: &str,
    in_use: impl FnOnce() -> Result<Vec<String>, &'static str>,
) -> Result<String, &'static str> {
    let relative = hide_platform::path::wire_relative(&file.root, &file.path)
        .map_err(|_| DEVICE_FILE)?
        .to_string();
    let mut bytes = Vec::new();
    let mut stamp = None;
    loop {
        let range = hide_core::node_access::read_bytes(
            link,
            &file.root,
            &relative,
            bytes.len() as u64,
            hide_host::bytes::MAX_RANGE,
        )
        .map_err(|_| "device_unavailable")?;
        if range.total > crate::attachments::MAX_FILE_BYTES {
            return Err("too_large");
        }
        if stamp.as_ref().is_some_and(|old| old != &range.file) {
            return Err("device_file_changed");
        }
        if stamp.is_none()
            && let Some(path) = copies.of(&key_of(file, &range.file))
        {
            return Ok(path);
        }
        stamp = Some(range.file.clone());
        let chunk = range.bytes().map_err(|_| DEVICE_FILE)?;
        if chunk.is_empty() && (bytes.len() as u64) < range.total {
            return Err(DEVICE_FILE);
        }
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 >= range.total {
            break;
        }
    }
    let in_use = in_use()?;
    let stage = attachments.stage_bytes(name, &bytes)?;
    let kept = attachments.commit_named(std::slice::from_ref(&stage), &in_use);
    if kept.is_err() {
        attachments.discard(&stage);
    }
    let path = kept?
        .into_iter()
        .next()
        .map(|kept| kept.path)
        .ok_or(DEVICE_FILE)?;
    if let Some(stamp) = stamp {
        copies.keep(key_of(file, &stamp), path.clone());
    }
    Ok(path)
}

fn key_of(file: &hide_core::DeskReplyFile, stamp: &hide_node_link::bytes::FileStamp) -> CopyKey {
    CopyKey {
        device: file.device.clone(),
        root: file.root.clone(),
        path: file.path.clone(),
        stamp: stamp.clone(),
    }
}

/// What a refusal of a connection's talk says to do next.
pub fn next_action(code: &str) -> &'static str {
    match code {
        "file_unreadable" => {
            "Give the path of a file on this machine that this account can read, or send without it"
        }
        "file_not_absolute" => "Give each --file as an absolute path on this machine",
        "too_large" | "batch_too_large" => {
            "A file is at most 20 MiB and a message's files 40 MiB together; send fewer or smaller files"
        }
        "too_many_files" => "A message carries at most 8 files; send the rest in another reply",
        "desk_full" => {
            "Hide Bot's files are full of ones it still has to send; send again once its threads have gone on"
        }
        "desk_queued_full" => {
            "The thread's line is full; wait for its reply with hide bot read <n> --wait, then send again"
        }
        "agent_not_ready" | "no_agent" | "desk_agent_missing" => {
            "The bot's agent cannot take a message on this machine now; tell the operator, who sees why in Hide Bot"
        }
        "message_size" => "Send words of at most 64 KiB, or a file",
        code if code.starts_with("access_") => crate::pane_auth::refusal_next_action(code),
        code => crate::thread_cli::next_action(code),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use base64::Engine;
    use hide_core::node_access::{LinkAnswer, LinkError, NodeLink};
    use hide_node_link::RootIdentity;
    use hide_node_link::bytes::{FileStamp, Range};
    use hide_node_link::protocol::Call;
    use serde_json::json;

    use super::*;

    /// A device that holds one file of `size` bytes, handed in ranges,
    /// last changed at `modified`; it counts the ranges it hands.
    struct Device {
        bytes: Vec<u8>,
        size: u64,
        modified: std::sync::atomic::AtomicI64,
        ranges: std::sync::atomic::AtomicUsize,
    }

    impl Device {
        fn of(bytes: &[u8], size: u64) -> Self {
            Self {
                bytes: bytes.to_vec(),
                size,
                modified: 3.into(),
                ranges: 0.into(),
            }
        }

        fn ranges(&self) -> usize {
            self.ranges.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl NodeLink for Device {
        fn call(&self, call: Call, _timeout: Duration) -> Result<LinkAnswer, LinkError> {
            let Call::Bytes { offset, length, .. } = call else {
                return Ok(json!(null).into());
            };
            self.ranges
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let start = (offset as usize).min(self.bytes.len());
            let end = (start + length as usize)
                .min(self.bytes.len())
                .min(start + 4);
            let range = Range {
                total: self.size,
                offset,
                data: base64::engine::general_purpose::STANDARD.encode(&self.bytes[start..end]),
                file: FileStamp {
                    device: 1,
                    inode: 2,
                    modified_ns: self
                        .modified
                        .load(std::sync::atomic::Ordering::SeqCst)
                        .into(),
                },
            };
            Ok(serde_json::to_value(range).unwrap().into())
        }

        fn pinned(&self, _root: &str) -> Option<RootIdentity> {
            Some(RootIdentity {
                device: 1,
                inode: 1,
            })
        }
    }

    fn carried() -> hide_core::DeskReplyFile {
        hide_core::DeskReplyFile {
            device: "mini".into(),
            root: "/work/app".into(),
            path: "/work/app/docs/report.md".into(),
        }
    }

    /// PRD external-connections D-30: a connection holds at most
    /// [`DESK_CONNECTION_IN_FLIGHT`] waits at once, the next refused with
    /// `access_in_flight` until one ends; another connection has its own.
    #[test]
    fn a_connections_waits_past_its_cap_are_refused_until_one_ends() {
        use hide_core::workspace_control::access_caller_id;
        let waits = Waits::default();
        // The same connection's commands from two folders count together.
        let (here, there) = (
            access_caller_id("a", Some("/work/one")),
            access_caller_id("a", Some("/work/two")),
        );
        let mut held: Vec<_> = (0..DESK_CONNECTION_IN_FLIGHT)
            .map(|n| {
                waits
                    .take(if n % 2 == 0 { &here } else { &there })
                    .expect("a wait")
            })
            .collect();
        assert_eq!(
            waits.take(&access_caller_id("a", None)).err().as_deref(),
            Some(hide_core::access::IN_FLIGHT)
        );
        let other = waits
            .take(&access_caller_id("b", Some("/work/one")))
            .expect("another connection has its own");
        held.pop();
        assert!(waits.take(&here).is_ok());
        drop(other);

        // Local names and former keys share a single wait allowance.
        let local = Waits::default();
        let held: Vec<_> = (0..DESK_CONNECTION_IN_FLIGHT)
            .map(|_| {
                local
                    .take(&access_caller_id(hide_core::access::LOCAL, None))
                    .unwrap()
            })
            .collect();
        let converted = access_caller_id("operator00000000000000ff", Some("/work"));
        assert_eq!(
            local.take(&converted).err().as_deref(),
            Some(hide_core::access::IN_FLIGHT)
        );
        drop(held);
        assert!(local.take(&converted).is_ok());

        // Every connection's together stop at WAITS_MAX.
        let waits = Waits::default();
        let all: Vec<_> = (0..WAITS_MAX)
            .map(|n| {
                waits
                    .take(&access_caller_id(&format!("c{}", n % 4), None))
                    .expect("a wait")
            })
            .collect();
        assert_eq!(
            waits
                .take(&access_caller_id("fresh", None))
                .err()
                .as_deref(),
            Some(hide_core::access::IN_FLIGHT)
        );
        drop(all);
        assert!(waits.take(&access_caller_id("fresh", None)).is_ok());
    }

    /// PRD external-connections D-31, B27, B29, B30: a wait whose
    /// connection ends while it waits, by a revoke, its bot's delete or Hide
    /// Bot switched off, ends saying which; a refusal that ends nothing, or
    /// any refusal before it waited, is answered as it is; and at its
    /// deadline it answers the thread as it is then, timed out.
    #[test]
    fn a_wait_ends_when_its_connection_ends_and_when_its_time_runs_out() {
        let far = || Instant::now() + Duration::from_secs(30);
        let (_stays, left) = watch::channel(false);
        for (code, ended) in [
            ("access_revoked", Some("disconnected")),
            ("access_reapprove", Some("disconnected")),
            ("credential_expired", Some("disconnected")),
            ("access_bot_deleted", Some("bot_deleted")),
            ("access_bot_off", Some("hide_bot_off")),
            (hide_core::access::BOT_TALK_ONLY, None),
        ] {
            let (sender, changes) = broadcast::channel(4);
            sender.send(()).unwrap();
            let mut reads = vec![Ok(json!({"ended": null})), Err(code.to_owned())].into_iter();
            let answer = wait_for_end(
                || reads.next().expect("a read per change"),
                || panic!("no deadline"),
                (changes, left.clone()),
                far(),
            );
            match ended {
                Some(ended) => assert_eq!(answer, Ok(json!({"ended": ended})), "{code}"),
                None => assert_eq!(answer, Err(code.to_owned())),
            }
            // Refused before it waited, the command is refused.
            let (_sender, changes) = broadcast::channel(4);
            let answer = wait_for_end(
                || Err(code.to_owned()),
                || panic!("no deadline"),
                (changes, left.clone()),
                far(),
            );
            assert_eq!(answer, Err(code.to_owned()));
        }

        let (_sender, changes) = broadcast::channel(4);
        let answer = wait_for_end(
            || Ok(json!({"ended": null})),
            || Ok(json!({"items": [], "ended": null})),
            (changes, left.clone()),
            Instant::now() + Duration::from_millis(50),
        );
        assert_eq!(answer, Ok(json!({"items": [], "ended": "timeout"})));
    }

    /// Review round 1, O1: the caller's socket owns its wait; once it is
    /// gone the wait ends at once, not at its deadline, and so does a wait
    /// whose socket's side was dropped.
    #[test]
    fn a_wait_ends_when_its_caller_leaves() {
        let far = Instant::now() + Duration::from_secs(600);
        let (_sender, changes) = broadcast::channel::<()>(4);
        let (caller_left, left) = watch::channel(false);
        // The socket closed while the first read ran.
        caller_left.send(true).unwrap();
        let began = Instant::now();
        let answer = wait_for_end(
            || Ok(json!({"ended": null})),
            || panic!("no deadline"),
            (changes, left),
            far,
        );
        assert_eq!(answer, Ok(json!({"ended": "disconnected"})));
        assert!(began.elapsed() < Duration::from_secs(5));

        let (_sender, changes) = broadcast::channel::<()>(4);
        let (dropped, left) = watch::channel(false);
        drop(dropped);
        let answer = wait_for_end(
            || Ok(json!({"ended": null})),
            || panic!("no deadline"),
            (changes, left),
            far,
        );
        assert_eq!(answer, Ok(json!({"ended": "disconnected"})));
    }

    /// PRD external-connections B15: a reply's file on another device comes
    /// as a path in Hide Bot's files on this machine, read whole; one past a
    /// message's size cap says why instead.
    #[test]
    fn a_devices_reply_file_comes_as_a_path_of_this_machine_or_says_why_not() {
        let state = tempfile::tempdir().unwrap();
        let attachments = Attachments::new(state.path());
        let copies = DeviceCopies::default();
        let device = Device::of(b"the report, read in ranges", 26);
        let none = || Ok(Vec::new());
        let path = copy_from_link(
            &device,
            (&attachments, &copies),
            &carried(),
            "report.md",
            none,
        )
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), device.bytes);
        assert!(path.ends_with("report.md"), "{path}");
        assert!(
            std::path::Path::new(&path).starts_with(state.path()),
            "kept in Hide's own files: {path}"
        );

        let huge = Device::of(b"", crate::attachments::MAX_FILE_BYTES + 1);
        assert_eq!(
            copy_from_link(
                &huge,
                (&attachments, &copies),
                &carried(),
                "report.md",
                none
            ),
            Err("too_large")
        );
    }

    /// Review round 1, O2: the same unchanged file read again is the copy
    /// the first read made, after one range to see it is unchanged; a
    /// changed one is copied anew.
    #[test]
    fn a_devices_unchanged_file_read_again_is_the_same_copy() {
        let state = tempfile::tempdir().unwrap();
        let attachments = Attachments::new(state.path());
        let copies = DeviceCopies::default();
        let device = Device::of(b"the report, read in ranges", 26);
        let none = || Ok(Vec::new());
        let first = copy_from_link(
            &device,
            (&attachments, &copies),
            &carried(),
            "report.md",
            none,
        )
        .unwrap();
        let whole = device.ranges();
        assert!(whole > 1, "read in ranges");
        let again = copy_from_link(
            &device,
            (&attachments, &copies),
            &carried(),
            "report.md",
            none,
        )
        .unwrap();
        assert_eq!(again, first);
        assert_eq!(device.ranges(), whole + 1, "one range to see it unchanged");

        device
            .modified
            .store(4, std::sync::atomic::Ordering::SeqCst);
        let changed = copy_from_link(
            &device,
            (&attachments, &copies),
            &carried(),
            "report.md",
            none,
        )
        .unwrap();
        assert_ne!(changed, first);
        assert_eq!(device.ranges(), 2 * whole + 1, "read whole again");
    }

    /// This machine and one device, as a read's page finds them.
    struct Machines {
        device: std::sync::Arc<Device>,
    }

    impl Devices for Machines {
        fn node(&self) -> &str {
            "here"
        }

        fn link(&self, device: &str) -> Result<std::sync::Arc<dyn NodeLink>, String> {
            match device {
                "mini" => Ok(self.device.clone()),
                _ => Err("device_unavailable".into()),
            }
        }

        fn in_use(&self) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
    }

    /// Verify round 1 F3, PRD external-connections B15: a read's page
    /// gives each reply file as a path of this machine: its own file where
    /// it is, a device's as its copy here, and one whose device cannot be
    /// reached says so in its place.
    #[test]
    fn a_reads_reply_files_come_as_paths_of_this_machine() {
        let state = tempfile::tempdir().unwrap();
        let attachments = Attachments::new(state.path());
        let copies = DeviceCopies::default();
        let machines = Machines {
            device: std::sync::Arc::new(Device::of(b"the report, read in ranges", 26)),
        };
        let mut page = json!({"items": [
            {"kind": "user", "id": 1, "text": "write it"},
            {"kind": "reply", "id": 2, "text": "done", "files": [
                carried(),
                {"device": "here", "root": "/work/app", "path": "/work/app/notes.md"},
                {"device": "gone", "root": "/work/app", "path": "/work/app/plan.md"},
            ]},
        ]});
        local_files(&machines, (&attachments, &copies), &mut page);
        let files = page["items"][1]["files"].as_array().unwrap();
        let copied = files[0]["path"].as_str().unwrap();
        assert!(
            std::path::Path::new(copied).starts_with(state.path()),
            "{copied}"
        );
        assert_eq!(files[0]["name"], "report.md");
        assert_eq!(
            files[1],
            json!({"name": "notes.md", "path": "/work/app/notes.md"})
        );
        assert_eq!(
            files[2],
            json!({"name": "plan.md", "device": "gone", "error": "device_unavailable"})
        );
        assert!(page["items"][0].get("files").is_none());
    }

    #[test]
    fn remote_read_scrubs_host_filesystem_paths_and_marks_reply_files_unsupported() {
        let mut page = json!({
            "head": {
                "item": 1,
                "text": "check @project(/Users/alice/secret-app secret-app)",
                "mentions": [{"kind": "project", "id": "/Users/alice/secret-app", "name": "secret-app"}],
                "attachments": [{"name": "spec.md", "bytes": 42, "path": "/Users/alice/.hide/desk/spec.md"}],
            },
            "items": [
                {
                    "kind": "user",
                    "id": 2,
                    "text": "also look",
                    "mentions": [],
                    "attachments": [{"name": "pic.png", "bytes": 100, "path": "/Users/alice/.hide/desk/pic.png"}],
                },
                {
                    "kind": "reply",
                    "id": 3,
                    "text": "here you go",
                    "files": [
                        {"device": "here", "root": "/Users/alice/secret-app", "path": "/Users/alice/secret-app/out.md"},
                        {"device": "win", "root": "C:\\work", "path": "C:\\work\\report.txt"},
                    ],
                },
            ],
            "queued": [{
                "id": 4,
                "text": "later",
                "mentions": [],
                "attachments": [{"name": "q.txt", "bytes": 5, "path": "/Users/alice/.hide/desk/q.txt"}],
            }],
            "records": [{"pane_id": "p1", "cwd": "/Users/alice/secret-app", "path": "/Users/alice/.claude/s.jsonl"}],
            "cards": [{"id": "j1", "outputs": [{"id": "o1", "checkout": "/Users/alice/secret-app", "path": "a.png", "thumb": "/tmp/t.png", "label": "a.png"}]}],
            "spawned": [{"job_id": "j2", "card": {"id": "j2", "outputs": [{"id": "o2", "checkout": "/Users/alice/secret-app", "path": "b.png", "label": "b.png"}]}}],
        });
        scrub_read_paths(&mut page);
        let serialized = page.to_string();
        assert!(!serialized.contains("/Users/alice"), "{serialized}");
        assert!(!serialized.contains("C:\\\\work"), "{serialized}");
        assert_eq!(page["head"]["text"], "check @secret-app");
        assert_eq!(page["head"]["attachments"][0]["name"], "spec.md");
        assert!(page["head"]["attachments"][0].get("path").is_none());
        assert_eq!(
            page["items"][1]["files"],
            json!([
                {"name": "out.md", "error": "bot_files_unsupported"},
                {"name": "report.txt", "error": "bot_files_unsupported"},
            ])
        );
        assert!(page["records"][0].get("cwd").is_none());
        assert!(page["records"][0].get("path").is_none());
        assert!(page["cards"][0]["outputs"][0].get("checkout").is_none());
        assert!(page["cards"][0]["outputs"][0].get("path").is_none());
        assert!(
            page["spawned"][0]["card"]["outputs"][0]
                .get("checkout")
                .is_none()
        );
    }

    #[test]
    fn remote_list_scrubs_host_filesystem_paths_from_thread_rows() {
        let mut list = json!({
            "threads": [{
                "number": 1,
                "bot": "hide",
                "title": "Fix @project(/Users/alice/secret-app secret-app)",
                "text": "Check @project(/Users/alice/secret-app secret-app) and @project(/Users/alice/other other)",
                "attachments": [{"name": "spec.md", "bytes": 42, "path": "/Users/alice/.hide/desk/spec.md"}],
                "projects": [{"id": "/Users/alice/secret-app", "label": "secret-app", "gone": false}],
                "preview": {"kind": "text", "text": "Done in @project(/Users/alice/secret-app secret-app)"},
            }],
            "more": false,
        });
        scrub_list_paths(&mut list);
        let serialized = list.to_string();
        assert!(!serialized.contains("/Users/alice"), "{serialized}");
        assert_eq!(list["threads"][0]["title"], "Fix @secret-app");
        assert_eq!(list["threads"][0]["text"], "Check @secret-app and @other");
        assert_eq!(list["threads"][0]["attachments"][0]["name"], "spec.md");
        assert!(list["threads"][0]["attachments"][0].get("path").is_none());
        assert_eq!(list["threads"][0]["projects"][0]["id"], "secret-app");
        assert_eq!(
            list["threads"][0]["preview"]["text"],
            "Done in @secret-app"
        );
    }
}
