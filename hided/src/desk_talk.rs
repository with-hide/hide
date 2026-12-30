//! An outside connection's talk with Hide Bot (PRD external-connections
//! B6-B15, D-27, D-30, D-31): `hide bot send|reply`, whose files on this
//! machine are copied into Hide Bot's files as a window's upload is, and
//! `hide bot read --wait`, which reads the thread again as Hide moves until
//! one of the wait's ends holds. The core holds the connection to what its
//! kind lets it (`Core::desk_thread_talk`, `Core::desk_thread_command`).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use hide_core::agent_state::phone::{PhoneThreadList, PhoneThreadPage};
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
/// switched off, or `longest` passed (D-31; [`Road`] says how long); `ended`
/// says which.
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
    longest: Duration,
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
        Instant::now() + longest,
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
fn send(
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

/// Which road a connection's command came by: what it sets is how long its
/// read may wait, whether it takes files, and what of the answer leaves this
/// machine. Everything else, what the connection may do at all, the core
/// decides once for both (`Core::desk_thread_command`, `desk_thread_talk`).
pub enum Road {
    /// A command on this machine, over loopback: its read waits up to
    /// [`DESK_WAIT_MS`] and its reply files come as paths of this machine
    /// (B8, B15). `seat` is the socket's place among this machine's
    /// clients, given up once a wait is admitted.
    Local {
        left: watch::Receiver<bool>,
        seat: Option<LocalSeat>,
    },
    /// A command from another computer through Hide's relay (mission-157):
    /// it sends no files (D7), its read waits up to [`RELAY_WAIT_MS`] (D6),
    /// and what it reads leaves as a phone's page and rows do.
    Relay { left: watch::Receiver<bool> },
}

/// The longest a read through the relay waits: the wait holds one of the
/// room's four seats, which phones need too (mission-157 D6).
const RELAY_WAIT_MS: u64 = hide_relay_protocol::bot::RELAY_WAIT_MAX_MS;

/// A file sent through the relay (mission-157 D7).
pub const FILES_UNSUPPORTED: &str = "bot_files_unsupported";

/// A connection's command with Hide Bot (`hide bot list|send|reply|read`),
/// by either road: the one entry the loopback server and the relay door both
/// call, so only what [`Road`] changes differs between them.
pub fn talk(
    core: &CoreHandle,
    (attachments, keyed, talk): (&Attachments, &KeyedCalls, &Talk),
    (device, caller): (&str, &str),
    command: DeskThreadCommand,
    road: Road,
) -> Result<Value, String> {
    let relay = matches!(road, Road::Relay { .. });
    match command {
        DeskThreadCommand::Send { ref files, .. } | DeskThreadCommand::Reply { ref files, .. }
            if relay && !files.is_empty() =>
        {
            Err(FILES_UNSUPPORTED.to_owned())
        }
        DeskThreadCommand::Send { .. } | DeskThreadCommand::Reply { .. } => {
            send(core, attachments, keyed, caller, command)
        }
        DeskThreadCommand::Read { wait, after, .. } => {
            let (left, seat, longest) = match road {
                Road::Local { left, seat } => (left, seat, DESK_WAIT_MS),
                Road::Relay { left } => (left, None, RELAY_WAIT_MS),
            };
            let page = if wait {
                read_waiting(
                    core,
                    &talk.waits,
                    (device, caller),
                    command,
                    (left, seat),
                    Duration::from_millis(longest),
                )?
            } else {
                core.desk_thread_command(device, caller, command)?
            };
            if relay {
                return outside_page(page, after.is_some());
            }
            let mut page = page;
            if matches!(
                hide_core::workspace_control::Caller::parse(caller),
                hide_core::workspace_control::Caller::Access { .. }
            ) {
                local_files(core, (attachments, &talk.copies), &mut page);
            }
            Ok(page)
        }
        DeskThreadCommand::List { bot: Some(_), .. } if relay => {
            let list = core.desk_thread_command(device, caller, command)?;
            serde_json::to_value(PhoneThreadList::of_wire(list).map_err(|_| UNAVAILABLE)?)
                .map_err(|_| UNAVAILABLE.to_owned())
        }
        command => core.desk_thread_command(device, caller, command),
    }
}

/// The refusal for a page the core answered that is not one.
const UNAVAILABLE: &str = "desk_thread_unavailable";

/// A page as it leaves this machine for another computer: the page a phone
/// is sent (`PhoneThreadPage`), the one whitelist of what of a thread goes
/// out (no path, no file but its name, no tool call, letter body or session
/// record), cut to one relay frame with `more` and the oldest items first,
/// with the wait's end when it has one. Words the operator or the bot wrote
/// go as they are, a path typed in them included.
fn outside_page(page: Value, forward: bool) -> Result<Value, String> {
    let ended = page.get("ended").filter(|ended| !ended.is_null()).cloned();
    // A wait the connection or Hide Bot ended carries no page (B27, B29).
    if page.get("row").is_none_or(Value::is_null) {
        return ended
            .map(|ended| json!({ "ended": ended }))
            .ok_or_else(|| UNAVAILABLE.to_owned());
    }
    let mut out =
        serde_json::to_value(PhoneThreadPage::project(page, forward).map_err(|_| UNAVAILABLE)?)
            .map_err(|_| UNAVAILABLE.to_owned())?;
    if let Some(ended) = ended {
        out["ended"] = ended;
    }
    Ok(out)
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

/// Each reply's files of `page`, as a local [`talk`] read gives them.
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
        "too_many_files" => "A message carries at most 64 files; send the rest in another reply",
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

    /// The page itself is the phone's (`PhoneThreadPage`), whose own tests
    /// say what of a thread it keeps; what a wait's end adds is said here.
    #[test]
    fn a_wait_that_ended_without_a_page_leaves_this_machine_as_its_end_alone() {
        assert_eq!(
            outside_page(json!({"ended": DeskWaitEnd::BotDeleted}), false).unwrap(),
            json!({"ended": DeskWaitEnd::BotDeleted})
        );
        assert_eq!(outside_page(json!({}), false).unwrap_err(), UNAVAILABLE);
    }
}
