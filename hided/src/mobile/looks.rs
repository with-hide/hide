//! What a phone looks at (PRD mobile-companion-ui D-06 to D-10, D-15, D-16):
//! the Views the agent of an open detail opened that are still open, and the
//! content of one of them.
//!
//! The phone never names a path. It names a View by its id, as the list
//! frame gave it, and this file finds the View among the Views the core says
//! that agent has open now (`Core::agent_looks`); a View that is not there,
//! another agent's View and a request that carries any field beyond the id
//! are refused and recorded as `scope.refused`. The bytes come through the
//! readers the desktop's `file_bytes` uses, over this Mac's boundary or a
//! device's helper (`server::send_file_bytes`,
//! `server::stream_device_file_bytes`), so a path is confined to a checkout
//! the same way for both. A diff is a list of changed file names and line
//! counts, and the changed lines of one file of it are a read of their own,
//! which the phone asks by the file's place in the list it was sent
//! ([`SentList`], [`open_code`]); a page's screen is the picture the desktop
//! app shows of it now (`page_shot.rs`), sent as an image beside its address,
//! the machine that took it and when; an HTML file of a checkout is sent as
//! one document with the files it names folded in (`html_look.rs`), which the
//! phone draws itself; a PDF is sent as its bytes to a phone that says it
//! draws one ([`Reads`]).
//!
//! A file outside every checkout that an agent opened has only its grant in
//! the core (`outside_open.rs`), so the bytes are read by that grant, now,
//! each time the phone opens the View, whether the desktop window is open or
//! not (`OutsideFiles::read`), and nothing is copied. A grant no longer held
//! and a file gone or swapped for something else are each answered as their
//! own state, as a checkout file that is gone is; one the operator clicked
//! is the window's alone, and is read while one is open.
//!
//! Content leaves as JSON text, so bytes travel as base64 chunks of one relay
//! frame each (`CHUNK`). A transfer is paced by the phone and never by a
//! timer, through the connection's one ledger (`pace.rs`): with every other
//! message for a phone that confirms every message, else by `look_ack` alone.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::ws::Message;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hide_core::workspace_control::ExternalKind;
use hide_core::{
    ChangedFile, ChangedFileFailure, ChangedFileStatus, ChangedLines, DisplayKind, LookChange,
    LookChanges, LookView, LookViews,
};
use hide_node_link::git::DiffNotice;
use hide_relay_protocol::noise::CHUNK_DATA;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::Mobile;
use super::html_look::{self, Place};
use super::look_budget::LookBudget;
use super::pace::{self, Pace, Part};
use super::page_shot;
use super::projection::{AgentKey, PhoneMissions};
use super::prs::FileAsk;
use super::public_page::opens_on_the_internet;
use crate::server;

/// The most a text document sends: the first 1 MiB, then "the rest is on the
/// Mac" (D-10).
pub const TEXT_CAP: u64 = 1024 * 1024;
/// The largest image, folded page or PDF a phone is sent (D-10). It bounds
/// what a phone holds and one View takes of the relay's day; how large a file
/// may be to open on the desktop is another rule (`contracts/outside-kinds.json`
/// for one outside every project), so a larger file opens there and is only
/// named here.
pub const IMAGE_CAP: u64 = 10 * 1024 * 1024;
/// A `look_chunk` frame's text beside its base64: its type, a request id of
/// at most 64 characters (`request`), a sequence number and the JSON around
/// them.
const CHUNK_FRAME_EXTRA: usize = 160;
/// Raw bytes in one chunk: the most whose frame is one relay frame, in whole
/// three-byte groups, so the phone joins the chunks' base64 as one text.
const CHUNK: usize = (CHUNK_DATA - CHUNK_FRAME_EXTRA) / 4 * 3;
const _: () = assert!(CHUNK.is_multiple_of(3));
const _: () = assert!(CHUNK.div_ceil(3) * 4 + CHUNK_FRAME_EXTRA <= CHUNK_DATA);
/// The most a frame of a View takes on the relay beside its base64: the JSON
/// around it, a page's address in its head, and what each envelope adds.
const FRAME_EXTRA: usize = 2048;
/// Changed files a list names; the totals still count every file.
const CHANGE_FILES: usize = 200;
/// Characters of a name, an address or a folder one frame carries, so the
/// list of 64 Views stays under one relay message.
const NAME_CHARS: usize = 200;
const URL_CHARS: usize = 500;
/// The bytes of the longest address a phone is offered to open itself, which
/// it must get whole; a longer one is cut as any other and keeps its picture.
const OPEN_URL_BYTES: usize = 2000;

/// What a phone says in its first frame that it draws beyond what every
/// bundle does. An older bundle says nothing and is told of each View what
/// it was told before.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Reads {
    /// A PDF, from its bytes. Else it is named, as `other`.
    pub pdf: bool,
}

/// How a phone treats a View, from what the list already knows of it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shown {
    /// A diff: the list of changed files.
    Changes,
    /// A page the desktop host draws.
    Page,
    /// An HTML file of a checkout, which the phone draws itself from the
    /// page and the files beside it (`html_look`), however it was opened.
    Html,
    /// A document drawn from its text.
    Document,
    Image,
    Pdf,
    /// Named, never read: a video, a board, a PDF on a phone that draws none.
    NameOnly,
}

impl Shown {
    pub fn of(view: &LookView, reads: Reads) -> Self {
        if html_path(view).is_some() {
            return Self::Html;
        }
        let shown = match view.kind {
            DisplayKind::Diff => Self::Changes,
            DisplayKind::Browser => Self::Page,
            // An outside file is shown as the window's grant decided to show
            // it: its page, its image, its PDF or its text; a video is named.
            DisplayKind::External => match view.external.as_ref().map(|file| file.kind) {
                Some(ExternalKind::Html) => Self::Html,
                Some(ExternalKind::Image) => Self::Image,
                Some(ExternalKind::Text) => Self::Document,
                Some(ExternalKind::Pdf) => Self::Pdf,
                Some(ExternalKind::Video) | None => Self::NameOnly,
            },
            // A card has no opener, so no agent's list holds one.
            DisplayKind::Card => Self::NameOnly,
            // The table of outputs decides: an image and a PDF are drawn, a
            // video and a board are named (reading a movie to find that out
            // would cost the day's relay budget), anything else is read as
            // text.
            DisplayKind::File => match view.output {
                Some("image") => Self::Image,
                Some("pdf") => Self::Pdf,
                Some("video" | "board") => Self::NameOnly,
                _ => Self::Document,
            },
        };
        match shown {
            Self::Pdf if !reads.pdf => Self::NameOnly,
            shown => shown,
        }
    }

    /// The word the list frame carries.
    fn word(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::Page => "page",
            Self::Html => "html",
            Self::Document => "doc",
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::NameOnly => "other",
        }
    }
}

/// The wire path of the HTML file a View shows, when it shows one inside its
/// checkout: a file View of an HTML file, or a page View whose address is
/// such a file. The desktop's rule for which file is HTML decides.
fn html_path(view: &LookView) -> Option<String> {
    let path = match view.kind {
        DisplayKind::File => view.path.clone(),
        DisplayKind::Browser => hide_platform::path::from_file_url(view.url.as_deref()?)?.0,
        DisplayKind::Diff | DisplayKind::External | DisplayKind::Card => return None,
    };
    let name = std::path::Path::new(hide_platform::path::wire_name(&path));
    let html = hide_host::document::language_for(name).as_deref() == Some("html");
    (html && Place::of(&view.checkout_path, &path).is_some()).then_some(path)
}

fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// Whose Views a phone reads: the agent of a pane it was shown, or a Hide
/// Bot thread's, what its sessions and its bot made (mission-135,
/// `Core::thread_looks`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Scope {
    Agent(AgentKey),
    Thread(u64),
}

impl Scope {
    /// How a frame names it: the device and the pane, or the thread.
    fn named(&self, frame: &mut Value) {
        match self {
            Self::Agent(key) => {
                frame["device_id"] = json!(key.device_id);
                frame["pane_id"] = json!(key.pane_id);
            }
            Self::Thread(thread) => frame["thread"] = json!(thread),
        }
    }
}

/// What a phone calls a View: its tab's name on the desktop, but a diff by
/// its file alone. That tab says which side it compares in the desktop's own
/// English, and the phone says what a View is in its own words, by its kind.
fn name(view: &LookView) -> &str {
    match view.kind {
        DisplayKind::Diff => hide_platform::path::wire_name(&view.path),
        _ => &view.label,
    }
}

/// The list frame for `scope`: one row per View, with no path. A page whose
/// address a phone may open itself says so (`public`) and has it whole.
pub fn list_frame(scope: &Scope, looks: &LookViews, reads: Reads) -> Value {
    let views: Vec<Value> = looks
        .views
        .iter()
        .map(|view| {
            let shown = Shown::of(view, reads);
            let mut row = json!({
                "id": view.display_id,
                "kind": shown.word(),
                "name": cut(name(view), NAME_CHARS),
                "unseen": view.unseen,
                "at": view.at_unix_ms,
            });
            if let Some(opened) = view.opened_at_unix_ms {
                row["opened"] = json!(opened);
            }
            // Its name says nothing of where it is, so the phone says it.
            if view.external.is_some() {
                row["outside"] = json!(true);
            }
            // A local page's address is its path, which a phone never gets.
            if let Some(url) = view.url.as_ref().filter(|_| shown != Shown::Html) {
                let public = shown == Shown::Page
                    && url.len() <= OPEN_URL_BYTES
                    && opens_on_the_internet(url);
                if public {
                    row["url"] = json!(url);
                    row["public"] = json!(true);
                } else {
                    row["url"] = json!(cut(url, URL_CHARS));
                }
            }
            row
        })
        .collect();
    let mut frame = json!({"type": "looks", "views": views, "omitted": looks.omitted});
    scope.named(&mut frame);
    frame
}

/// What a `look_open` may carry, and nothing else: a pane's device and id,
/// or a Hide Bot thread's number, beside the View's id.
const OPEN_FIELDS: [&str; 6] = [
    "type",
    "request_id",
    "device_id",
    "pane_id",
    "thread",
    "view_id",
];

/// A request for one View's content, checked for shape.
#[derive(Debug, Eq, PartialEq)]
pub struct Request<'a> {
    pub request_id: &'a str,
    pub view_id: &'a str,
}

/// Why a request was refused before the core was asked.
#[derive(Debug, Eq, PartialEq)]
pub enum Malformed {
    /// It named something other than a View id: a path, a root, anything the
    /// phone has no business naming (D-16).
    Beyond(String),
    Invalid,
}

/// Reads `look_open` and `look_seen`: a request id (for the first), the
/// agent, and the View's id.
pub fn request(message: &Value) -> Result<Request<'_>, Malformed> {
    let Some(fields) = message.as_object() else {
        return Err(Malformed::Invalid);
    };
    let allowed = |name: &str| OPEN_FIELDS.contains(&name);
    if let Some(name) = fields.keys().find(|name| !allowed(name)) {
        return Err(Malformed::Beyond(name.chars().take(32).collect()));
    }
    let view_id = message
        .get("view_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty() && id.len() <= 128)
        .ok_or(Malformed::Invalid)?;
    let request_id = message
        .get("request_id")
        .and_then(Value::as_str)
        .filter(|id| valid_request_id(id))
        .unwrap_or("");
    Ok(Request {
        request_id,
        view_id,
    })
}

/// What a `look_code` may carry, and nothing else: what a `look_open` does,
/// the change list it read and the file's place in it.
const CODE_FIELDS: [&str; 8] = [
    "type",
    "request_id",
    "device_id",
    "pane_id",
    "thread",
    "view_id",
    "list",
    "file",
];

/// A request for the changed lines of one file of a change list, by the list
/// (the request that read it) and the file's place in it, never by a path.
#[derive(Debug, Eq, PartialEq)]
pub struct CodeRequest<'a> {
    pub list: &'a str,
    pub file: usize,
}

/// Reads the part of a `look_code` that `look_open` does not have; the rest
/// is answered as the `look_open` it then is, for [`request`] to read.
pub fn code_request(message: &Value) -> Result<(CodeRequest<'_>, Value), Malformed> {
    let Some(fields) = message.as_object() else {
        return Err(Malformed::Invalid);
    };
    if let Some(name) = fields
        .keys()
        .find(|name| !CODE_FIELDS.contains(&name.as_str()))
    {
        return Err(Malformed::Beyond(name.chars().take(32).collect()));
    }
    let list = message
        .get("list")
        .and_then(Value::as_str)
        .filter(|id| valid_request_id(id))
        .ok_or(Malformed::Invalid)?;
    let file = message
        .get("file")
        .and_then(Value::as_u64)
        .and_then(|file| usize::try_from(file).ok())
        .ok_or(Malformed::Invalid)?;
    let mut view = message.clone();
    if let Some(fields) = view.as_object_mut() {
        fields.remove("list");
        fields.remove("file");
    }
    Ok((CodeRequest { list, file }, view))
}

/// The change list a connection sent last, as the phone may name its files:
/// by the request that read it and each file's place. The paths stay here. A
/// newer list replaces it, and it ends with the connection; a file asked of
/// any other list is answered `list_changed`, and the phone reads the list
/// again.
#[derive(Debug, Default)]
pub struct SentList {
    request_id: String,
    /// The change the list was read of; none before a list was sent.
    of: Option<Change>,
    paths: Vec<String>,
}

/// Which change a diff View shows. A View's id alone does not say: each
/// checkout numbers its own, so two checkouts' Views share one.
#[derive(Debug, Eq, PartialEq)]
struct Change {
    device_id: String,
    checkout_path: String,
    display_id: String,
    committed: bool,
}

impl Change {
    /// The change `view` shows; none for a View of anything else.
    fn of(view: &LookView) -> Option<Self> {
        (view.kind == DisplayKind::Diff).then(|| Self {
            device_id: view.device_id.clone(),
            checkout_path: view.checkout_path.clone(),
            display_id: view.display_id.clone(),
            committed: view.committed.unwrap_or(false),
        })
    }
}

impl SentList {
    /// The path of the file `request` names, when its list is this one and
    /// `view`, as it stands now, shows the change the list was read of.
    fn path(&self, request: &CodeRequest<'_>, view: &LookView) -> Option<&String> {
        let of = self.of.as_ref()?;
        (self.request_id == request.list && Change::of(view).as_ref() == Some(of))
            .then(|| self.paths.get(request.file))
            .flatten()
    }
}

/// One connection's last sent list, shared with the task that reads one.
pub type Lists = Arc<Mutex<SentList>>;

/// What a `still_open` may carry, and nothing else.
const STILL_FIELDS: [&str; 3] = ["type", "request_id", "still"];

/// A request for a kept picture of a done mission step (mission-136), by the
/// name the phone's mission frame carries (`PhonePicture::still`).
#[derive(Debug, Eq, PartialEq)]
pub struct StillRequest<'a> {
    pub request_id: &'a str,
    pub still: &'a str,
}

/// Reads `still_open`: a request id and a picture's name, the core's shape
/// of one (`valid_still_name`), so it never names a path.
pub fn still_request(message: &Value) -> Result<StillRequest<'_>, Malformed> {
    let Some(fields) = message.as_object() else {
        return Err(Malformed::Invalid);
    };
    if let Some(name) = fields
        .keys()
        .find(|name| !STILL_FIELDS.contains(&name.as_str()))
    {
        return Err(Malformed::Beyond(name.chars().take(32).collect()));
    }
    let still = message
        .get("still")
        .and_then(Value::as_str)
        .filter(|name| hide_core::valid_still_name(name))
        .ok_or(Malformed::Invalid)?;
    let request_id = message
        .get("request_id")
        .and_then(Value::as_str)
        .filter(|id| valid_request_id(id))
        .ok_or(Malformed::Invalid)?;
    Ok(StillRequest { request_id, still })
}

/// What a `still_open` for a sent picture may carry, and nothing else.
const SENT_FIELDS: [&str; 3] = ["type", "request_id", "sent"];

/// A request for a file the operator sent (mission-135 phone-files, a
/// picture; tray-phone, any other file), by the name Hide kept it under on
/// this computer. A device's pane has no
/// conversation on the phone and Hide Bot's files are the core's, so a
/// phone never names another machine's.
#[derive(Debug, Eq, PartialEq)]
pub struct SentRequest<'a> {
    pub request_id: &'a str,
    pub name: &'a str,
}

/// Reads a `still_open` that names `sent`: a request id and a file's name
/// in the shape Hide gives a sent file (`sent_name`), never a path.
pub fn sent_request(message: &Value) -> Result<SentRequest<'_>, Malformed> {
    use hide_node_link::attachments::sent_name;
    let Some(fields) = message.as_object() else {
        return Err(Malformed::Invalid);
    };
    if let Some(name) = fields
        .keys()
        .find(|name| !SENT_FIELDS.contains(&name.as_str()))
    {
        return Err(Malformed::Beyond(name.chars().take(32).collect()));
    }
    let name = message
        .get("sent")
        .and_then(Value::as_str)
        .filter(|name| sent_name(name))
        .ok_or(Malformed::Invalid)?;
    let request_id = message
        .get("request_id")
        .and_then(Value::as_str)
        .filter(|id| valid_request_id(id))
        .ok_or(Malformed::Invalid)?;
    Ok(SentRequest { request_id, name })
}

/// Reads a `still_open` that names `picture`: a request id and the name a
/// message of the open conversation was sent with, a token's hex digits.
pub fn picture_request(message: &Value) -> Result<(&str, &str), Malformed> {
    let fields = message.as_object().ok_or(Malformed::Invalid)?;
    if let Some(name) = fields
        .keys()
        .find(|name| !["type", "request_id", "picture"].contains(&name.as_str()))
    {
        return Err(Malformed::Beyond(name.chars().take(32).collect()));
    }
    let word = |field: &str| message.get(field).and_then(Value::as_str);
    let name = word("picture")
        .filter(|name| name.len() == 24 && name.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or(Malformed::Invalid)?;
    let request_id = word("request_id")
        .filter(|id| valid_request_id(id))
        .ok_or(Malformed::Invalid)?;
    Ok((request_id, name))
}

/// The kept pictures a mission frame lists on its steps: a connection keeps
/// the set of the frame it last sent, and a phone reads only a picture that
/// frame showed it, never one a name could guess or another connection saw.
pub fn picture_names(missions: &PhoneMissions) -> HashSet<String> {
    missions
        .items
        .iter()
        .flat_map(|mission| &mission.nodes)
        .flat_map(|node| &node.pictures)
        .map(|picture| picture.still.clone())
        .collect()
}

fn valid_request_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A View the phone may ask about, found among the Views the core lists for
/// the agent now. `None` is a View that is closed, never was, or is another
/// agent's.
pub fn find(looks: &LookViews, view_id: &str) -> Option<LookView> {
    looks
        .views
        .iter()
        .find(|view| view.display_id == view_id)
        .cloned()
}

/// Where a connection's View content goes, and what holds it.
#[derive(Clone)]
pub struct Outlet {
    /// The connection's frames of View content, apart from every other
    /// frame, so its loop takes one only while nothing else is there to send.
    pub frames: mpsc::Sender<Value>,
    pub pace: Arc<Pace>,
    /// The Views' share of the relay's day, for a phone that came over the
    /// relay; none on the direct road.
    pub budget: Option<Arc<LookBudget>>,
}

impl Outlet {
    /// Hands over an answer that is no content. The connection may be gone.
    async fn answer(&self, frame: Value) {
        let _ = self.frames.send(frame).await;
    }

    /// Whether content of `bytes` relay bytes may go now; else the phone is
    /// answered with when it will fit.
    async fn admits(&self, request_id: &str, view_id: &str, bytes: u64) -> bool {
        let Some(Err(opens_at)) = self
            .budget
            .as_ref()
            .map(|budget| budget.room_for(super::now_ms(), bytes))
        else {
            return true;
        };
        hide_core::diagnostic!(json!({
            "component": "mobile_phone", "kind": "look.budget_spent",
            "bytes": bytes, "opens_at": opens_at,
        }));
        // An older bundle reads the state it does not know as a failed read.
        let mut frame = result(request_id, view_id, "budget_spent");
        frame["opens_at"] = json!(opens_at);
        self.answer(frame).await;
        false
    }
}

/// The most `size` bytes of content take on the relay, in `chunks`.
fn relay_bytes(size: usize, chunks: usize) -> u64 {
    (size.div_ceil(3) * 4 + (chunks + 2) * FRAME_EXTRA) as u64
}

/// A transfer in progress; it ends with the detail or with the next request.
pub struct Transfer {
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Transfer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn result(request_id: &str, view_id: &str, state: &str) -> Value {
    json!({"type": "look_result", "request_id": request_id, "view_id": view_id, "state": state})
}

/// Starts sending `view`'s content. The answer arrives as frames: a
/// `look_result` for everything that is not bytes, else a `look_head`, its
/// `look_chunk`s and a `look_end`.
pub fn open(
    mobile: &Arc<Mobile>,
    outlet: &Outlet,
    request_id: &str,
    view: LookView,
    reads: Reads,
    lists: &Lists,
) -> Transfer {
    outlet.pace.begin(request_id);
    let (mobile, outlet, lists) = (Arc::clone(mobile), outlet.clone(), Arc::clone(lists));
    let id = request_id.to_owned();
    let task = tokio::spawn(async move {
        send(&mobile, &id, &view, reads, &lists, &outlet).await;
    });
    Transfer { task }
}

/// Starts sending the changed lines of one file of the change list
/// `request` names, as [`open`] sends a View: the read a window's diff View
/// makes (`PreparedChanges::read_diff`), so a file of a connected device's
/// checkout is read there, as a `look_head` of mode `diff`, its chunks and a
/// `look_end`. The text is the unified diff from its first hunk on, which
/// holds the line numbers and no name, up to the host's cap for a diff
/// (`MAX_DIFF_BYTES`), its last whole line, and `truncated` when cut there.
/// A file with no line to show (a rename, a mode) is an empty one; a binary
/// file is a `look_result` `binary`, and a list or a file that is not the
/// one sent any more is `list_changed`.
pub fn open_code(
    mobile: &Arc<Mobile>,
    outlet: &Outlet,
    request_id: &str,
    view: LookView,
    request: &CodeRequest<'_>,
    lists: &Lists,
) -> Transfer {
    outlet.pace.begin(request_id);
    let (mobile, outlet) = (Arc::clone(mobile), outlet.clone());
    let id = request_id.to_owned();
    let path = lists
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .path(request, &view)
        .cloned();
    let task = tokio::spawn(async move {
        let code = match path {
            Some(path) => code(&mobile, &view, path).await,
            None => Err("list_changed"),
        };
        match code {
            Ok(read) => send_read(&id, &view.display_id, "diff", read, &outlet).await,
            Err(state) => {
                outlet.answer(result(&id, &view.display_id, state)).await;
            }
        }
    });
    Transfer { task }
}

/// Starts sending the changed lines of one file of a pull request, asked of
/// the pull request's host off the core's thread (`Core::prepare_pr_file`),
/// as [`open_code`] sends a file of a View's change: a `look_head` of mode
/// `diff` whose `view_id` is the pull request's key, its chunks and a
/// `look_end`. What the host says of the file (`change`: its status, the path
/// it was renamed from, whether it is generated) is on the head, and on the
/// `look_result` of a file with no lines to send: `binary`, or `too_large`
/// for one whose lines the host left out or that a read does not reach. `head_moved` is a pull request at
/// another commit, `not_found` a file it no longer changes, and any other
/// failed read `unavailable`, its reason in the diagnostic log. The computer
/// asks a host for one file at a time, whichever phone wants it.
pub fn open_pr_file(
    mobile: &Arc<Mobile>,
    outlet: &Outlet,
    request_id: &str,
    ask: FileAsk,
) -> Transfer {
    outlet.pace.begin(request_id);
    let (core, outlet) = (Arc::clone(mobile.core()), outlet.clone());
    let turn = Arc::clone(mobile.pr_file_turn());
    let id = request_id.to_owned();
    let task = tokio::spawn(async move {
        let (key, generated) = (ask.key.clone(), ask.generated);
        // The turn goes with the read: one replaced here still runs its
        // host's program to its end.
        let Ok(turn) = turn.acquire_owned().await else {
            return;
        };
        let read = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            core.prepare_pr_file(ask.project, ask.number, ask.head, ask.path)
                .map_err(ChangedFileFailure::Unread)
                .and_then(hide_core::PreparedPrFile::read)
        })
        .await
        .unwrap_or_else(|error| Err(ChangedFileFailure::Unread(error.to_string())));
        match pr_file(read, generated, &key) {
            Ok(read) => send_read(&id, &key, "diff", read, &outlet).await,
            Err((state, change)) => {
                let mut frame = result(&id, &key, state);
                if let Some(change) = change {
                    frame["change"] = change;
                }
                outlet.answer(frame).await;
            }
        }
    });
    Transfer { task }
}

/// What a pull request's file read sends: its lines, or the `look_result`
/// state with what the host said of the file.
fn pr_file(
    read: Result<ChangedFile, ChangedFileFailure>,
    generated: bool,
    key: &str,
) -> Result<Read, (&'static str, Option<Value>)> {
    let file = read.map_err(|failure| {
        let state = match failure {
            ChangedFileFailure::HeadMoved => "head_moved",
            ChangedFileFailure::Gone => "not_found",
            ChangedFileFailure::PastReach => "too_large",
            ChangedFileFailure::Unread(reason) => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "pr_file.unread",
                    "pr": key, "reason": reason,
                }));
                "unavailable"
            }
        };
        (state, None)
    })?;
    let change = json!({
        "status": file.status, "previous": file.previous,
        "generated": generated || file.generated,
    });
    match file.lines {
        ChangedLines::Hunks { text, cut } => {
            let total = text.len() as u64;
            Ok(Read {
                cut,
                change: Some(change),
                ..Read::file(text.into_bytes(), total)
            })
        }
        ChangedLines::Binary => Err(("binary", Some(change))),
        ChangedLines::LeftOut => Err(("too_large", Some(change))),
    }
}

/// Starts sending the kept picture `still`, as `open` sends a View: the
/// desktop's reader of the page stills folder (`PageStills::open`) under the
/// image cap, then a `look_head` of mode `image` whose `view_id` is the
/// picture's name, its chunks and a `look_end`; a picture no longer kept is
/// a `look_result` `not_found`. It is the connection's one transfer, so it
/// replaces a View in flight and the next `look_open` or `still_open`
/// replaces it.
pub fn open_still(
    mobile: &Arc<Mobile>,
    outlet: &Outlet,
    request_id: &str,
    still: &str,
) -> Transfer {
    outlet.pace.begin(request_id);
    let (mobile, outlet) = (Arc::clone(mobile), outlet.clone());
    let (id, still) = (request_id.to_owned(), still.to_owned());
    let task = tokio::spawn(async move {
        let opened = mobile.page_stills().open(&still);
        match read_still(&id, &still, "still", opened, IMAGE_CAP, true).await {
            Ok(read) => send_read(&id, &still, "image", read, &outlet).await,
            Err(state) => {
                outlet.answer(result(&id, &still, state)).await;
            }
        }
    });
    Transfer { task }
}

/// Starts sending a file the operator sent, under the name it asked by, from
/// Hide's own folders of sent files and nothing else: a picture as
/// [`open_still`] sends a kept one (`Attachments::open_sent`, the desktop's
/// reader of a sent picture), any other file as a View of a document is
/// sent (`Attachments::open_sent_file`), its text or Markdown, its first
/// `TEXT_CAP` bytes and said cut when it is longer, or a `look_result`
/// `other` when it is not text, as a PDF View is named. A file not kept any more is a `look_result` `not_found`.
pub fn open_sent(mobile: &Arc<Mobile>, outlet: &Outlet, request: &SentRequest<'_>) -> Transfer {
    outlet.pace.begin(request.request_id);
    let (mobile, outlet) = (Arc::clone(mobile), outlet.clone());
    let (id, name) = (request.request_id.to_owned(), request.name.to_owned());
    let task = tokio::spawn(async move {
        let picture = hide_node_link::attachments::picture_name(&name);
        let (opened, cap) = if picture {
            (mobile.attachments().open_sent(&name), IMAGE_CAP)
        } else {
            (mobile.attachments().open_sent_file(&name), TEXT_CAP)
        };
        match read_still(&id, &name, "sent", opened, cap, picture).await {
            Ok(read) if picture => send_read(&id, &name, "image", read, &outlet).await,
            Ok(read) if !is_text(&read.bytes) => {
                outlet.answer(result(&id, &name, "other")).await;
            }
            Ok(read) => send_read(&id, &name, text_mode(&name), read, &outlet).await,
            Err(state) => {
                outlet.answer(result(&id, &name, state)).await;
            }
        }
    });
    Transfer { task }
}

/// Starts sending a picture of the operator's own that only the open
/// conversation's record holds, such as one pasted into the agent's own
/// input, by the name its message was sent with (`Transcript::picture`).
pub fn open_picture(
    mobile: &Arc<Mobile>,
    outlet: &Outlet,
    (request_id, name): (&str, &str),
    pane_id: &str,
) -> Transfer {
    outlet.pace.begin(request_id);
    let (mobile, outlet) = (Arc::clone(mobile), outlet.clone());
    let (id, name, pane_id) = (request_id.to_owned(), name.to_owned(), pane_id.to_owned());
    let task = tokio::spawn(async move {
        let wanted = name.clone();
        let read =
            tokio::task::spawn_blocking(move || super::phone::picture(&mobile, &pane_id, &wanted))
                .await
                .unwrap_or(None);
        match read {
            Some(bytes) if bytes.len() as u64 > IMAGE_CAP => {
                outlet.answer(result(&id, &name, "too_large")).await;
            }
            Some(bytes) => {
                let total = bytes.len() as u64;
                send_read(&id, &name, "image", Read::file(bytes, total), &outlet).await;
            }
            None => outlet.answer(result(&id, &name, "not_found")).await,
        }
    });
    Transfer { task }
}

/// Reads the file named `still` that `opened` opened, a kept picture
/// (`kind` `still`) or a sent file (`sent`), through the frames the desktop's
/// `file_bytes` read of it sends (`send_opened_file_bytes`): a picture
/// (`whole`) refused past `cap`, as a View's image is, any other file its
/// first `cap` bytes, as a View's document is, its head then saying it was
/// cut. The error is the `look_result` state to answer.
async fn read_still(
    request_id: &str,
    still: &str,
    kind: &str,
    opened: server::OpenedFile,
    cap: u64,
    whole: bool,
) -> Result<Read, &'static str> {
    let event = json!({
        "schema_version": 2, "kind": "file_bytes",
        "payload": {"request_id": request_id, "path": still, kind: true, "offset": 0, "length": cap},
    });
    let (sink, frames) = mpsc::channel::<Message>(2);
    let reading = tokio::spawn(async move {
        let mut sink = sink;
        let _ = server::send_opened_file_bytes(&mut sink, &event, opened).await;
    });
    let outcome = collect(frames, still, cap, whole).await;
    reading.abort();
    let (bytes, total) = outcome?;
    Ok(Read::file(bytes, total))
}

async fn send(
    mobile: &Arc<Mobile>,
    request_id: &str,
    view: &LookView,
    reads: Reads,
    lists: &Lists,
    outlet: &Outlet,
) {
    let shown = Shown::of(view, reads);
    let answer = match shown {
        Shown::Changes => {
            let path = view.path.clone();
            match read_changes(mobile, view, move |prepared| prepared.read(&path)).await {
                Ok(changes) => return send_list(request_id, view, &changes, lists, outlet).await,
                Err(state) => result(request_id, &view.display_id, state),
            }
        }
        Shown::Page => match page_shot::take(mobile, view, IMAGE_CAP).await {
            Ok(shot) => {
                let read = Read {
                    total: shot.jpeg.len() as u64,
                    bytes: shot.jpeg,
                    cut: false,
                    page: Some(PageFacts {
                        url: cut(view.url.as_deref().unwrap_or(""), URL_CHARS),
                        taken_unix_ms: shot.taken_unix_ms,
                        device_id: shot.device_id,
                    }),
                    change: None,
                };
                return chunks(request_id, view, shown, read, outlet).await;
            }
            // The address is what the phone has when the picture cannot be
            // taken (B21), with why when the operator can act on it; every
            // reason is in the diagnostic log.
            Err(reason) => {
                let mut frame = result(request_id, &view.display_id, "page");
                frame["url"] = json!(cut(view.url.as_deref().unwrap_or(""), URL_CHARS));
                if let Some(reason) = page_reason(&reason) {
                    frame["reason"] = json!(reason);
                }
                frame
            }
        },
        Shown::NameOnly => result(request_id, &view.display_id, "other"),
        Shown::Html => match html_page(mobile, request_id, view).await {
            Ok(read) => return chunks(request_id, view, shown, read, outlet).await,
            Err(state) => result(request_id, &view.display_id, state),
        },
        Shown::Document | Shown::Image | Shown::Pdf => {
            // A text is its first part; an image or a PDF is whole or not sent.
            let whole = shown != Shown::Document;
            let cap = if whole { IMAGE_CAP } else { TEXT_CAP };
            let read = match &view.external {
                Some(file) => read_outside(mobile, view, file, None, cap, whole).await,
                None => read(mobile, request_id, view, &view.path, cap, whole).await,
            };
            match read {
                Ok(read) => return chunks(request_id, view, shown, read, outlet).await,
                Err(state) => result(request_id, &view.display_id, state),
            }
        }
    };
    outlet.answer(answer).await;
}

/// The files a list of `changes` names, the first [`CHANGE_FILES`], and the
/// place among them of the file the View was opened on, which the phone
/// unfolds. That file is always one of them: past the cap it takes the last
/// place.
fn listed(changes: &LookChanges) -> (Vec<&LookChange>, Option<usize>) {
    let mut listed: Vec<&LookChange> = changes.files.iter().take(CHANGE_FILES).collect();
    let opened = changes.opened.map(|at| {
        if at < CHANGE_FILES {
            return at;
        }
        listed[CHANGE_FILES - 1] = &changes.files[at];
        CHANGE_FILES - 1
    });
    (listed, opened)
}

/// Sends the change list of the View's checkout: names, statuses and line
/// counts, content as a View's bytes are, and which file the View was opened
/// on (`opened`, its place, null once it is not in the change). What it names
/// is kept once it goes, so the phone may ask for a file's lines.
async fn send_list(
    request_id: &str,
    view: &LookView,
    changes: &LookChanges,
    lists: &Lists,
    outlet: &Outlet,
) {
    let (listed, opened) = listed(changes);
    let mut frame = changes_frame(request_id, &view.display_id, &changes.files, &listed);
    frame["opened"] = json!(opened);
    let size = frame.to_string().len();
    let bytes = (size + pace::envelopes(size) * FRAME_EXTRA) as u64;
    if !outlet.admits(request_id, &view.display_id, bytes).await {
        return;
    }
    *lists.lock().unwrap_or_else(PoisonError::into_inner) = SentList {
        request_id: request_id.to_owned(),
        of: Change::of(view),
        paths: listed.iter().map(|file| file.path.clone()).collect(),
    };
    outlet.answer(frame).await;
}

/// The changed lines of `path`, a file the View's change list named, as
/// [`open_code`] sends them.
async fn code(mobile: &Arc<Mobile>, view: &LookView, path: String) -> Result<Read, &'static str> {
    let diff = read_changes(mobile, view, move |prepared| prepared.read_diff(&path)).await?;
    let cut = match diff.notice {
        None => false,
        Some(DiffNotice::Truncated { .. }) => true,
        // Committed, taken back or moved away since the list was read.
        Some(
            DiffNotice::NoUncommittedChanges
            | DiffNotice::NoBranchChanges
            | DiffNotice::NoBase
            | DiffNotice::Outside { .. },
        ) => return Err("list_changed"),
        Some(DiffNotice::Unreadable) => return Err("unavailable"),
    };
    let lines = hunks(&diff.text, cut).ok_or("binary")?;
    Ok(Read {
        cut,
        ..Read::file(lines.as_bytes().to_vec(), lines.len() as u64)
    })
}

/// The hunks of a unified diff: its text from the first hunk's header on, up
/// to its last whole line when `cut`; empty for a diff that has none, and
/// `None` for one Git took of a binary file.
fn hunks(text: &str, cut: bool) -> Option<&str> {
    let at = if text.starts_with("@@ ") {
        Some(0)
    } else {
        text.find("\n@@ ").map(|at| at + 1)
    };
    let Some(at) = at else {
        let binary = text
            .lines()
            .any(|line| line.starts_with("Binary files ") || line == "GIT binary patch");
        return (!binary).then_some("");
    };
    let hunks = &text[at..];
    let end = if cut {
        hunks.rfind('\n').map_or(0, |end| end + 1)
    } else {
        hunks.len()
    };
    Some(&hunks[..end])
}

/// Runs `read` on the View's checkout. The core answers which root and host
/// to read on its owner thread; the Git read runs here, on the blocking pool.
/// The error is the `look_result` state to answer.
async fn read_changes<T: Send + 'static>(
    mobile: &Arc<Mobile>,
    view: &LookView,
    read: impl FnOnce(hide_core::PreparedChanges) -> Result<T, String> + Send + 'static,
) -> Result<T, &'static str> {
    let core = Arc::clone(mobile.core());
    let (device, checkout) = (view.device_id.clone(), view.checkout_path.clone());
    let committed = view.committed.unwrap_or(false);
    let read = tokio::task::spawn_blocking(move || {
        core.prepare_checkout_changes(&device, &checkout, committed)
            .and_then(read)
    })
    .await;
    match read {
        Ok(Ok(read)) => Ok(read),
        Ok(Err(reason)) => {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "look.changes_unavailable",
                "view_id": view.display_id, "reason": reason,
            }));
            Err(if reason.starts_with("link.") {
                "device_unreachable"
            } else {
                "unavailable"
            })
        }
        Err(error) => {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "look.changes_failed",
                "view_id": view.display_id, "message": error.to_string(),
            }));
            Err("unavailable")
        }
    }
}

/// The `look_changes` frame: the status and counts of each file of `listed`,
/// its lines a read of their own ([`open_code`]), and the totals of every
/// file of `files`. The desktop's list shows no number for a file Git does
/// not track yet, and neither does this one; a file is `binary` only when Git
/// tracks it and could not count it.
fn changes_frame(
    request_id: &str,
    view_id: &str,
    files: &[LookChange],
    listed: &[&LookChange],
) -> Value {
    let sum = |side: fn(&LookChange) -> Option<u32>| {
        files
            .iter()
            .map(|file| u64::from(side(file).unwrap_or(0)))
            .sum::<u64>()
    };
    let rows: Vec<Value> = listed
        .iter()
        .map(|file| {
            let binary = file.added.is_none()
                && file.removed.is_none()
                && file.status != ChangedFileStatus::Untracked;
            json!({
                "path": cut(&file.path, URL_CHARS),
                "status": file.status,
                "added": file.added,
                "removed": file.removed,
                "binary": binary,
            })
        })
        .collect();
    json!({
        "type": "look_changes", "request_id": request_id, "view_id": view_id,
        "files": rows, "count": files.len(),
        "added": sum(|file| file.added), "removed": sum(|file| file.removed),
    })
}

/// What the file readers answered: the bytes up to the cap and the file's
/// size, which says whether the cap cut it.
struct Read {
    bytes: Vec<u8>,
    total: u64,
    /// The bytes are the first part of something whose size is not known.
    cut: bool,
    /// What a page's picture carries beside its bytes; absent for a file.
    page: Option<PageFacts>,
    /// What a pull request's host says of the file beside its lines.
    change: Option<Value>,
}

impl Read {
    fn file(bytes: Vec<u8>, total: u64) -> Self {
        Self {
            bytes,
            total,
            cut: false,
            page: None,
            change: None,
        }
    }
}

/// A page's picture is the page as of a moment, on one machine's desktop.
struct PageFacts {
    url: String,
    taken_unix_ms: u64,
    device_id: String,
}

/// Reads `path` of the View's checkout up to `cap` bytes through the
/// desktop's readers. The error is the `look_result` state to answer.
async fn read(
    mobile: &Arc<Mobile>,
    request_id: &str,
    view: &LookView,
    path: &str,
    cap: u64,
    refuse_past_cap: bool,
) -> Result<Read, &'static str> {
    if view.device_id != mobile.node().as_str() {
        // A device that is not linked has nothing to read, which the phone
        // words as that and not as a read that failed (B26).
        let (core, device) = (Arc::clone(mobile.core()), view.device_id.clone());
        let linked = tokio::task::spawn_blocking(move || core.node_link(&device).map(|_| ())).await;
        if let Some(state) = link_state(linked.unwrap_or(Ok(())), &view.display_id) {
            return Err(state);
        }
    }
    let event = json!({
        "schema_version": 2, "kind": "file_bytes",
        "payload": {
            "request_id": request_id, "device_id": view.device_id,
            "root": view.checkout_path, "path": path,
            "offset": 0, "length": cap,
        },
    });
    let (sink, frames) = mpsc::channel::<Message>(2);
    let (boundary, roots) = (mobile.boundary(), mobile.roots());
    let reading = if view.device_id == mobile.node().as_str() {
        let mut sink = sink;
        tokio::spawn(async move {
            let _ = server::send_file_bytes(&mut sink, &boundary, &roots, &event).await;
        })
    } else {
        let (core, device) = (Arc::clone(mobile.core()), view.device_id.clone());
        tokio::spawn(async move {
            let _ =
                server::stream_device_file_bytes(sink, core, boundary, roots, device, event).await;
        })
    };
    let outcome = collect(frames, &view.display_id, cap, refuse_past_cap).await;
    reading.abort();
    let (bytes, total) = outcome?;
    Ok(Read::file(bytes, total))
}

/// Joins the frames a `file_bytes` reader sends into the bytes up to `cap`
/// and the file's size, refused past `cap` when `refuse_past_cap`; `id`
/// names what is read in the diagnostic of a refusal. The error is the
/// `look_result` state to answer.
async fn collect(
    mut frames: mpsc::Receiver<Message>,
    id: &str,
    cap: u64,
    refuse_past_cap: bool,
) -> Result<(Vec<u8>, u64), &'static str> {
    let mut bytes = Vec::new();
    let mut total = 0_u64;
    let outcome = loop {
        let Some(message) = frames.recv().await else {
            // The reader ended without saying it was done: a lost read.
            break Err("failed");
        };
        match message {
            Message::Binary(frame) => {
                let Some((header, data)) = server::split_bytes_frame(&frame) else {
                    break Err("failed");
                };
                total = header.get("total").and_then(Value::as_u64).unwrap_or(0);
                if refuse_past_cap && total > cap {
                    // An image past its cap is named, not sent (B18).
                    break Err("too_large");
                }
                bytes.extend_from_slice(data);
                if header.get("eof").and_then(Value::as_bool).unwrap_or(false) {
                    break Ok(());
                }
            }
            Message::Text(text) => {
                let reason = refusal_reason(&text);
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "look.read_refused",
                    "view_id": id, "reason": reason,
                }));
                break Err(refusal_state(&reason));
            }
            _ => break Err("failed"),
        }
    };
    outcome.map(|()| (bytes, total))
}

/// An HTML file with the files of its checkout that it names folded in
/// (`html_look`): the page is read whole up to the image cap, then each named
/// file, then what its stylesheets name, while they fit under that cap and
/// `MAX_FILES`. A file that is missing, outside the checkout or past either
/// limit stays as its address and draws as missing; how many is logged.
async fn html_page(
    mobile: &Arc<Mobile>,
    request_id: &str,
    view: &LookView,
) -> Result<Read, &'static str> {
    let origin = match &view.external {
        // An outside page's files are the ones in its folder, which its
        // grant covers; the page is that folder's root.
        Some(file) => Origin::Outside(file),
        None => {
            let path = html_path(view).ok_or("failed")?;
            Origin::Checkout(Place::of(&view.checkout_path, &path).ok_or("failed")?)
        }
    };
    let page = origin
        .read(mobile, request_id, view, None, IMAGE_CAP)
        .await?;
    let text = String::from_utf8(page.bytes).map_err(|_| "other")?;
    let page_dir = match &origin {
        Origin::Checkout(place) => place.page.parent().unwrap_or_default(),
        Origin::Outside(_) => hide_platform::path::RelPath::default(),
    };
    let mut budget = IMAGE_CAP.saturating_sub(text.len() as u64);
    let mut read_files: Vec<(hide_platform::path::RelPath, Vec<u8>)> = Vec::new();
    let mut left = 0_usize;
    let mut level = html_look::wanted(&text, &page_dir, false);
    for depth in 1..=html_look::MAX_DEPTH {
        let mut next = Vec::new();
        for file in level {
            if read_files.iter().any(|(read, _)| *read == file) {
                continue;
            }
            // Base64 is four bytes for every three.
            let room = budget / 4 * 3;
            if read_files.len() >= html_look::MAX_FILES || room == 0 {
                left += 1;
                continue;
            }
            let Ok(bytes) = origin
                .read(mobile, request_id, view, Some(&file), room)
                .await
                .map(|read| read.bytes)
            else {
                left += 1;
                continue;
            };
            budget = budget.saturating_sub((bytes.len() as u64).div_ceil(3) * 4);
            if html_look::is_stylesheet(&file)
                && depth < html_look::MAX_DEPTH
                && let Ok(css) = std::str::from_utf8(&bytes)
            {
                let dir = file.parent().unwrap_or_default();
                next.extend(html_look::wanted(css, &dir, true));
            }
            read_files.push((file, bytes));
        }
        level = next;
    }
    if left > 0 {
        hide_core::diagnostic!(json!({
            "component": "mobile_phone", "kind": "look.html_files_left",
            "view_id": view.display_id, "count": left,
        }));
    }
    let folded = html_look::data_addresses(&read_files);
    let document = html_look::fold(&text, &page_dir, false, &folded);
    // A file named many times is folded in at each place it is named.
    if document.len() as u64 > IMAGE_CAP {
        return Err("too_large");
    }
    let total = document.len() as u64;
    Ok(Read::file(document.into_bytes(), total))
}

/// Where an HTML page and the files it names are read from.
enum Origin<'a> {
    /// A file of the View's checkout, through the desktop's file readers.
    Checkout(Place),
    /// A file outside every checkout, by its grant.
    Outside(&'a hide_core::ExternalFile),
}

impl Origin<'_> {
    /// The page (`file` absent) or one file it names, refused past `cap`.
    async fn read(
        &self,
        mobile: &Arc<Mobile>,
        request_id: &str,
        view: &LookView,
        file: Option<&hide_platform::path::RelPath>,
        cap: u64,
    ) -> Result<Read, &'static str> {
        match self {
            Self::Checkout(place) => {
                let path = place.wire(file.unwrap_or(&place.page));
                read(mobile, request_id, view, &path, cap, true).await
            }
            Self::Outside(page) => {
                let file = file.map(hide_platform::path::RelPath::as_str);
                read_outside(mobile, view, page, file, cap, true).await
            }
        }
    }
}

/// Reads the outside file the View shows, now, or with `file` one in its
/// folder. The error is the `look_result` state to answer, and why is logged.
async fn read_outside(
    mobile: &Arc<Mobile>,
    view: &LookView,
    shown: &hide_core::ExternalFile,
    file: Option<&str>,
    cap: u64,
    refuse_past_cap: bool,
) -> Result<Read, &'static str> {
    let files = Arc::clone(mobile.outside_files());
    let (grant, agent_opened) = (shown.grant.clone(), shown.agent_opened);
    let file = file.map(str::to_owned);
    let answer =
        tokio::task::spawn_blocking(move || files.read(&grant, agent_opened, file.as_deref(), cap))
            .await;
    let reason = match answer {
        Ok(Ok(read)) => {
            if refuse_past_cap && read.total > cap {
                return Err("too_large");
            }
            return Ok(Read::file(read.bytes, read.total));
        }
        Ok(Err(reason)) => reason,
        Err(_) => "worker_lost".to_owned(),
    };
    hide_core::diagnostic!(json!({
        "component": "mobile_phone", "kind": "look.outside_read_refused",
        "view_id": view.display_id, "reason": reason,
    }));
    Err(outside_state(&reason))
}

/// The `look_result` state for why an outside file could not be read: its
/// grant is no longer held, the file is gone, it was swapped for a link or
/// something its viewer does not show, or it is the desktop window's alone to
/// read and none is open. The phone shows each as its reason with nothing to
/// retry; anything else is a read that failed.
fn outside_state(reason: &str) -> &'static str {
    match reason {
        "grant_gone" => "grant_expired",
        // A reason is `OutsideFiles::read`'s, or the window's own where the
        // window read it (desktop/src/main/externalFiles.ts, `readPart`).
        "ENOENT" | "ENOTDIR" | "missing" => "not_found",
        "not_physical" | "not_a_file" | "changed" => "file_replaced",
        "outside_file_no_window" => "no_window",
        "too_large" => "too_large",
        _ => "failed",
    }
}

/// The reason a phone is told for a page whose picture could not be taken,
/// when the operator can act on it: no desktop app is open, the window
/// showing it is on another computer, or the app holds no drawn page for it
/// (it let the page go, or the page drew nothing yet). Every other reason is
/// in the log alone.
fn page_reason(reason: &str) -> Option<&'static str> {
    match reason {
        "no_window" => Some("no_window"),
        "window_elsewhere" => Some("window_elsewhere"),
        "not_loaded" | "not_drawn" => Some("not_drawn"),
        _ => None,
    }
}

/// The `look_result` state for a device whose link could not be had: it is
/// `device_unreachable`, and why goes to the log (B26). A link that is up says
/// nothing.
fn link_state(link: Result<(), String>, view_id: &str) -> Option<&'static str> {
    let reason = link.err()?;
    hide_core::diagnostic!(json!({
        "component": "mobile_phone", "kind": "look.device_unreachable",
        "view_id": view_id, "reason": reason,
    }));
    Some("device_unreachable")
}

/// Why the readers' text frame (`path_refused`, `file_bytes_error`) refused
/// a read.
fn refusal_reason(text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|frame| {
            frame
                .pointer("/payload/reason")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

/// The `look_result` state for why the readers refused a file: one that is
/// gone since the View opened is `not_found`, one outside every checkout this
/// Mac reads is `outside_roots`, and the phone shows either as its reason with
/// nothing to retry; any other refusal is a read that failed.
fn refusal_state(reason: &str) -> &'static str {
    match reason {
        "too_large" => "too_large",
        "not_found" => "not_found",
        "outside_checkout" | "outside_home" => "outside_roots",
        _ => "failed",
    }
}

/// Whether the bytes of a text document are text: UTF-8, allowing the cut at
/// the end that the cap makes.
fn is_text(bytes: &[u8]) -> bool {
    if bytes.contains(&0) {
        return false;
    }
    match std::str::from_utf8(bytes) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none() && error.valid_up_to() + 4 > bytes.len(),
    }
}

/// Whether the bytes are a PDF's, whose header its readers look for in the
/// first kilobyte.
fn is_pdf(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    head.windows(5).any(|window| window == b"%PDF-")
}

/// Sends the head, the chunks and the end of one read, paced by the phone.
async fn chunks(request_id: &str, view: &LookView, shown: Shown, read: Read, outlet: &Outlet) {
    let id = &view.display_id;
    let other = match shown {
        Shown::Document => !is_text(&read.bytes),
        Shown::Pdf => !is_pdf(&read.bytes),
        _ => false,
    };
    if other {
        outlet.answer(result(request_id, id, "other")).await;
        return;
    }
    let mode = match shown {
        Shown::Image => "image",
        Shown::Pdf => "pdf",
        Shown::Page => "page",
        Shown::Html => "html",
        _ => text_mode(file_name(view)),
    };
    send_read(request_id, id, mode, read, outlet).await;
}

/// How a document named `name` is drawn: Markdown by the desktop's own rule
/// for what a Markdown file is, so the two draw alike, else plain text.
fn text_mode(name: &str) -> &'static str {
    if hide_host::document::language_for(std::path::Path::new(name)).as_deref() == Some("markdown")
    {
        "markdown"
    } else {
        "text"
    }
}

/// Sends the head of mode `mode`, the chunks and the end of one read of
/// `id` (a View's id, or a kept picture's name), paced by the phone.
async fn send_read(request_id: &str, id: &str, mode: &str, read: Read, outlet: &Outlet) {
    let size = read.bytes.len();
    let count = size.div_ceil(CHUNK);
    if !outlet
        .admits(request_id, id, relay_bytes(size, count))
        .await
    {
        return;
    }
    let (pace, frames) = (&outlet.pace, &outlet.frames);
    let mut head = json!({
        "type": "look_head", "request_id": request_id, "view_id": id, "mode": mode,
        "size": size, "total": read.total.max(size as u64),
        "truncated": read.cut || read.total > size as u64,
        "chunks": count,
    });
    if let Some(page) = &read.page {
        head["url"] = json!(page.url);
        head["taken_at"] = json!(page.taken_unix_ms);
        head["taken_by"] = json!(page.device_id);
    }
    if let Some(change) = read.change {
        head["change"] = change;
    }
    if !pace.send(request_id, Part::Head, head, frames).await {
        return;
    }
    for (seq, bytes) in read.bytes.chunks(CHUNK).enumerate() {
        let frame = json!({
            "type": "look_chunk", "request_id": request_id, "seq": seq,
            "data": STANDARD.encode(bytes),
        });
        if !pace.send(request_id, Part::Chunk, frame, frames).await {
            return;
        }
    }
    let end = json!({"type": "look_end", "request_id": request_id, "view_id": id});
    pace.send(request_id, Part::End, end, frames).await;
}

/// Whether `frame` carries what a View shows, which the Views' share of the
/// relay's day counts (`look_budget.rs`); a `look_result`, which says why
/// there is nothing to show, is not one.
pub fn is_content(frame: &Value) -> bool {
    matches!(
        frame.get("type").and_then(Value::as_str),
        Some("look_head" | "look_chunk" | "look_end" | "look_changes")
    )
}

/// The name of the file a View shows: an outside file's name as its grant
/// gave it, else its path's last name.
fn file_name(view: &LookView) -> &str {
    match &view.external {
        Some(file) => &file.name,
        None => hide_platform::path::wire_name(&view.path),
    }
}

/// The event the Desk sends when its lane shows an output: the View is seen.
/// It is the phone's too (D-15).
pub fn seen_event(view: &LookView) -> Vec<u8> {
    json!({
        "schema_version": 2, "kind": "desk_output_seen",
        "payload": {
            "device_id": view.device_id, "checkout": view.checkout_path, "id": view.display_id,
        },
    })
    .to_string()
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobile::pace::LOOK_FRAMES;
    use hide_core::agent_state::phone::FRAME_LIMIT;
    use hide_relay_protocol::frame::MAX_QUEUED_FRAMES;

    fn view(label: &str, kind: DisplayKind) -> LookView {
        LookView {
            device_id: "test-node".into(),
            checkout_path: "/repo".into(),
            display_id: "d-1".into(),
            kind,
            label: label.into(),
            path: format!("/repo/{label}"),
            url: None,
            committed: None,
            output: None,
            external: None,
            unseen: true,
            at_unix_ms: 1,
            opened_at_unix_ms: Some(1),
        }
    }

    #[test]
    fn a_view_is_shown_by_its_kind_and_the_output_table() {
        let shown = |label: &str, kind, output| {
            let mut view = view(label, kind);
            view.output = output;
            Shown::of(&view, Reads { pdf: true })
        };
        assert_eq!(
            shown("a.png", DisplayKind::File, Some("image")),
            Shown::Image
        );
        assert_eq!(
            shown("notes.md", DisplayKind::File, Some("document")),
            Shown::Document
        );
        assert_eq!(shown("main.rs", DisplayKind::File, None), Shown::Document);
        assert_eq!(
            shown("deck.pdf", DisplayKind::File, Some("pdf")),
            Shown::Pdf
        );
        assert_eq!(
            shown("clip.mov", DisplayKind::File, Some("video")),
            Shown::NameOnly
        );
        assert_eq!(shown("main.rs", DisplayKind::Diff, None), Shown::Changes);
        assert_eq!(shown("localhost", DisplayKind::Browser, None), Shown::Page);
        // A phone that does not say it draws a PDF is told its name alone.
        let mut deck = view("deck.pdf", DisplayKind::File);
        deck.output = Some("pdf");
        assert_eq!(Shown::of(&deck, Reads::default()), Shown::NameOnly);
        // An outside file is shown as its grant's viewer: a page, an image,
        // a PDF or text is drawn, a video is named.
        let outside = |kind| {
            let mut view = view("report", DisplayKind::External);
            view.external = Some(hide_core::ExternalFile {
                grant: "a".repeat(32),
                name: "report".into(),
                kind,
                agent_opened: true,
            });
            Shown::of(&view, Reads { pdf: true })
        };
        assert_eq!(outside(ExternalKind::Html), Shown::Html);
        assert_eq!(outside(ExternalKind::Image), Shown::Image);
        assert_eq!(outside(ExternalKind::Text), Shown::Document);
        assert_eq!(outside(ExternalKind::Pdf), Shown::Pdf);
        assert_eq!(outside(ExternalKind::Video), Shown::NameOnly);
        assert_eq!(shown(".env", DisplayKind::File, None), Shown::Document);
        // An HTML file of the checkout is drawn by the phone, opened as a
        // file or as a page; a web address and a file elsewhere are not.
        assert_eq!(
            shown("mock.html", DisplayKind::File, Some("document")),
            Shown::Html
        );
        assert_eq!(shown("mock.HTM", DisplayKind::File, None), Shown::Html);
        let page = |url: &str| {
            let mut view = view("", DisplayKind::Browser);
            view.path = String::new();
            view.url = Some(url.into());
            Shown::of(&view, Reads { pdf: true })
        };
        assert_eq!(page("file:///repo/design/mock.html"), Shown::Html);
        assert_eq!(page("file:///repo/design/my%20mock.html#top"), Shown::Html);
        assert_eq!(page("file:///repo/design/logo.svg"), Shown::Page);
        assert_eq!(page("file:///elsewhere/mock.html"), Shown::Page);
        assert_eq!(page("https://example.com/mock.html"), Shown::Page);
    }

    #[test]
    fn a_local_page_is_listed_without_its_address() {
        let key = AgentKey {
            device_id: "test-node".into(),
            pane_id: "w1:p1".into(),
        };
        let mut local = view("mock.html", DisplayKind::Browser);
        local.url = Some("file:///repo/mock.html".into());
        let mut web = view("site", DisplayKind::Browser);
        web.url = Some("https://example.com/".into());
        let frame = list_frame(
            &Scope::Agent(key),
            &LookViews {
                views: vec![local, web],
                omitted: 0,
            },
            Reads::default(),
        );
        assert_eq!(frame["views"][0]["kind"], "html");
        assert!(frame["views"][0].get("url").is_none());
        assert_eq!(frame["views"][1]["kind"], "page");
        assert_eq!(frame["views"][1]["url"], "https://example.com/");
    }

    #[test]
    fn the_list_names_a_view_and_never_its_path() {
        let key = AgentKey {
            device_id: "test-node".into(),
            pane_id: "w1:p1".into(),
        };
        let shown = view("notes.md", DisplayKind::File);
        let frame = list_frame(
            &Scope::Agent(key),
            &LookViews {
                views: vec![shown],
                omitted: 2,
            },
            Reads::default(),
        );
        let sent = frame.to_string();
        assert!(!sent.contains("/repo"), "{sent}");
        assert_eq!(frame["views"][0]["id"], "d-1");
        assert_eq!(frame["views"][0]["kind"], "doc");
        assert_eq!(frame["omitted"], 2);
        // By when it was opened the phone stands it under its turn's reply.
        assert_eq!(frame["views"][0]["opened"], 1);
        assert!(frame["views"][0].get("outside").is_none());
    }

    /// The desktop's tab names a diff's side in English; the phone says a
    /// View's kind in its own language, so the list names the file alone.
    #[test]
    fn a_diff_is_listed_by_its_files_name_alone() {
        let mut diff = view("discount.ts (working diff)", DisplayKind::Diff);
        diff.path = "/repo/src/checkout/discount.ts".into();
        let looks = LookViews {
            views: vec![diff],
            omitted: 0,
        };
        let frame = list_frame(&Scope::Thread(7), &looks, Reads::default());
        assert_eq!(frame["views"][0]["kind"], "changes");
        assert_eq!(frame["views"][0]["name"], "discount.ts");
    }

    /// The phone says a file is outside the project by the list's own mark,
    /// since its name says nothing of where it is.
    #[test]
    fn a_file_outside_every_checkout_is_marked_in_the_list() {
        let frame = list_frame(
            &Scope::Thread(12),
            &LookViews {
                views: vec![outside('a', "mockup.html", ExternalKind::Html)],
                omitted: 0,
            },
            Reads::default(),
        );
        assert_eq!(frame["views"][0]["outside"], true);
        assert_eq!(frame["views"][0]["kind"], "html");
    }

    /// mission-135: a Hide Bot thread's list is named by the thread alone,
    /// no pane, and names its Views as an agent's list does.
    #[test]
    fn a_threads_list_names_the_thread_and_never_a_path() {
        let frame = list_frame(
            &Scope::Thread(12),
            &LookViews {
                views: vec![view("notes.md", DisplayKind::File)],
                omitted: 0,
            },
            Reads::default(),
        );
        assert_eq!(frame["thread"], 12);
        assert!(frame.get("pane_id").is_none() && frame.get("device_id").is_none());
        assert_eq!(frame["views"][0]["id"], "d-1");
        assert!(!frame.to_string().contains("/repo"));
    }

    #[test]
    fn sixty_four_long_views_still_fit_one_relay_message() {
        let key = AgentKey {
            device_id: "d".repeat(64),
            pane_id: "p".repeat(64),
        };
        let mut long = view(&"n".repeat(4000), DisplayKind::Browser);
        long.url = Some("u".repeat(4000));
        let frame = list_frame(
            &Scope::Agent(key),
            &LookViews {
                views: vec![long; 64],
                omitted: 0,
            },
            Reads::default(),
        );
        assert!(
            frame.to_string().len() < 200 * 1024,
            "{}",
            frame.to_string().len()
        );
        // The longest address a phone is offered whole, on every row.
        let mut public = view(&"n".repeat(4000), DisplayKind::Browser);
        let start = "https://example.com/";
        public.url = Some(format!(
            "{start}{}",
            "u".repeat(OPEN_URL_BYTES - start.len())
        ));
        let frame = list_frame(
            &Scope::Thread(1),
            &LookViews {
                views: vec![public; 64],
                omitted: 0,
            },
            Reads::default(),
        );
        assert_eq!(frame["views"][63]["public"], true);
        assert!(frame.to_string().len() < FRAME_LIMIT);
    }

    /// A page the phone may open itself says so and has its address whole; a
    /// page of this machine or its network, and one too long to send whole,
    /// is never offered.
    #[test]
    fn a_page_on_the_internet_is_offered_to_the_phone_and_a_private_one_never() {
        let row = |url: String| {
            let mut page = view("site", DisplayKind::Browser);
            page.url = Some(url);
            let looks = LookViews {
                views: vec![page],
                omitted: 0,
            };
            list_frame(&Scope::Thread(1), &looks, Reads::default())["views"][0].clone()
        };
        let long = format!("https://example.com/{}", "a".repeat(1_000));
        let shown = row(long.clone());
        assert_eq!(
            (&shown["public"], &shown["url"]),
            (&json!(true), &json!(long))
        );
        for private in [
            "http://localhost:5173/".to_owned(),
            "https://192.168.0.7/".to_owned(),
            "http://example.com/".to_owned(),
            format!("https://example.com/{}", "a".repeat(OPEN_URL_BYTES)),
        ] {
            let shown = row(private);
            assert_eq!(
                (&shown["kind"], shown.get("public")),
                (&json!("page"), None)
            );
            assert!(shown["url"].as_str().unwrap().len() <= URL_CHARS);
        }
    }

    /// A file's lines are the diff from its first hunk on: no name, no index
    /// line, and a half line the cap cut is not sent as a whole one.
    #[test]
    fn a_diff_is_sent_as_its_hunks_alone() {
        let text = "diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,2 @@ fn a() {\n keep\n-old\n+new\n";
        let lines = "@@ -1,2 +1,2 @@ fn a() {\n keep\n-old\n+new\n";
        assert_eq!(hunks(text, false), Some(lines));
        assert_eq!(
            hunks(&text[..text.len() - 2], true),
            Some(&lines[..lines.len() - 5])
        );
        let renamed = "diff --git a/a b/b\nsimilarity index 100%\nrename from a\nrename to b\n";
        assert_eq!(hunks(renamed, false), Some(""));
        assert_eq!(hunks("", false), Some(""));
        let binary = "diff --git a/a.png b/a.png\nindex 1..2 100644\nBinary files a/a.png and b/a.png differ\n";
        assert_eq!(hunks(binary, false), None);
    }

    /// The phone names a file of the list it was sent by its place, never a
    /// path.
    #[test]
    fn a_file_is_named_by_its_place_in_a_list() {
        let ask = json!({
            "type": "look_code", "request_id": "r-2", "thread": 12, "view_id": "d-1",
            "list": "r-1", "file": 1,
        });
        let (code, view) = code_request(&ask).unwrap();
        assert_eq!(
            code,
            CodeRequest {
                list: "r-1",
                file: 1
            }
        );
        assert_eq!(
            request(&view),
            Ok(Request {
                request_id: "r-2",
                view_id: "d-1"
            })
        );
        let with = |name: &str, value: Value| {
            let mut ask = ask.clone();
            ask[name] = value;
            code_request(&ask).err()
        };
        assert_eq!(
            with("path", json!("/etc/passwd")),
            Some(Malformed::Beyond("path".into()))
        );
        for file in [json!("src/a.rs"), json!(-1), json!(1.5), Value::Null] {
            assert_eq!(with("file", file), Some(Malformed::Invalid));
        }
        assert_eq!(with("list", json!("../r")), Some(Malformed::Invalid));
    }

    fn diff_of(checkout: &str) -> LookView {
        let mut view = view("a.rs", DisplayKind::Diff);
        view.checkout_path = checkout.into();
        view.committed = Some(false);
        view
    }

    fn changed(paths: &[&str]) -> LookChanges {
        let files = paths
            .iter()
            .map(|path| LookChange {
                path: (*path).into(),
                status: ChangedFileStatus::Modified,
                added: Some(1),
                removed: Some(0),
            })
            .collect();
        LookChanges {
            files,
            opened: None,
        }
    }

    /// A list opens the files of the change it was read of and of nothing
    /// else: not of a View of the same id in another checkout or on another
    /// device, of the other side of the change, or of another kind.
    #[tokio::test]
    async fn a_list_opens_only_the_files_of_its_own_change() {
        let (frames, mut sent) = mpsc::channel(8);
        let (outlet, lists) = (unmetered(&frames, &paced("r-1")), Lists::default());
        let own = diff_of("/repo");
        send_list("r-1", &own, &changed(&["a.rs", ".env"]), &lists, &outlet).await;
        assert_eq!(sent_next(&mut sent).await["type"], "look_changes");
        let sent = lists.lock().unwrap();
        let ask = |list, file| CodeRequest { list, file };
        assert_eq!(sent.path(&ask("r-1", 1), &own), Some(&".env".to_owned()));
        assert_eq!(sent.path(&ask("r-1", 2), &own), None);
        assert_eq!(sent.path(&ask("r-0", 1), &own), None);

        let mut elsewhere = diff_of("/repo");
        elsewhere.device_id = "mini".into();
        let mut committed = diff_of("/repo");
        committed.committed = Some(true);
        let mut file = diff_of("/repo");
        file.kind = DisplayKind::File;
        let mut other = diff_of("/repo");
        other.display_id = "d-2".into();
        for view in [diff_of("/other"), elsewhere, committed, file, other] {
            assert_eq!(sent.path(&ask("r-1", 1), &view), None, "{view:?}");
        }
    }

    /// The list says which of its files the View was opened on, by its place:
    /// past the cap that file takes the last one and its lines are still its
    /// own, and one not in the change has none.
    #[tokio::test]
    async fn a_list_says_which_file_its_view_was_opened_on() {
        let many: Vec<String> = (0..CHANGE_FILES + 5).map(|at| format!("f{at}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let last = CHANGE_FILES - 1;
        for (at, place) in [
            (Some(2), Some(2)),
            (Some(0), Some(0)),
            (None, None),
            (Some(CHANGE_FILES + 3), Some(last)),
        ] {
            let (frames, mut sent) = mpsc::channel(8);
            let (outlet, lists) = (unmetered(&frames, &paced("r-1")), Lists::default());
            let view = diff_of("/repo");
            let changes = LookChanges {
                opened: at,
                ..changed(&many)
            };
            send_list("r-1", &view, &changes, &lists, &outlet).await;
            let frame = sent_next(&mut sent).await;
            assert_eq!(frame["opened"], json!(place), "{at:?}");
            assert_eq!(frame["count"], many.len());
            let (Some(at), Some(place)) = (at, place) else {
                continue;
            };
            assert_eq!(frame["files"][place]["path"], many[at]);
            let request = CodeRequest {
                list: "r-1",
                file: place,
            };
            let sent = lists.lock().unwrap();
            assert_eq!(
                sent.path(&request, &view).map(String::as_str),
                Some(many[at])
            );
        }
    }

    /// A list the day has no room for is not sent, so none of its files can
    /// be named; the one the phone holds still stands.
    #[tokio::test]
    async fn a_list_the_day_has_no_room_for_names_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let budget = Arc::new(LookBudget::load(dir.path().join("views.json")));
        let (frames, mut sent) = mpsc::channel(8);
        let mut outlet = unmetered(&frames, &paced("r-1"));
        outlet.budget = Some(Arc::clone(&budget));
        let (lists, view) = (Lists::default(), diff_of("/repo"));
        send_list("r-1", &view, &changed(&["a.rs"]), &lists, &outlet).await;
        assert_eq!(sent_next(&mut sent).await["type"], "look_changes");
        let _ = budget.charge(
            crate::mobile::now_ms(),
            crate::mobile::look_budget::DAY_BYTES,
        );
        send_list("r-2", &view, &changed(&["b.rs"]), &lists, &outlet).await;
        assert_eq!(sent_next(&mut sent).await["state"], "budget_spent");
        let sent = lists.lock().unwrap();
        let ask = |list| CodeRequest { list, file: 0 };
        assert_eq!(sent.path(&ask("r-2"), &view), None);
        assert_eq!(sent.path(&ask("r-1"), &view), Some(&"a.rs".to_owned()));
    }

    #[test]
    fn a_view_is_found_only_among_the_agents_open_ones() {
        let looks = LookViews {
            views: vec![view("a.md", DisplayKind::File)],
            omitted: 0,
        };
        assert!(find(&looks, "d-1").is_some());
        assert!(find(&looks, "d-2").is_none());
        assert!(find(&LookViews::default(), "d-1").is_none());
    }

    #[test]
    fn the_phone_marks_a_view_seen_with_the_event_the_desk_sends() {
        let sent: Value =
            serde_json::from_slice(&seen_event(&view("a.md", DisplayKind::File))).unwrap();
        assert_eq!(sent["kind"], "desk_output_seen");
        assert_eq!(sent["payload"]["id"], "d-1");
        assert_eq!(sent["payload"]["checkout"], "/repo");
        assert_eq!(sent["payload"]["device_id"], "test-node");
    }

    async fn sent_next(frames: &mut mpsc::Receiver<Value>) -> Value {
        tokio::time::timeout(std::time::Duration::from_secs(5), frames.recv())
            .await
            .expect("a frame within five seconds")
            .expect("the transfer is still sending")
    }

    /// Where a transfer goes on the direct road, which has no day's share.
    fn unmetered(frames: &mpsc::Sender<Value>, pace: &Arc<Pace>) -> Outlet {
        Outlet {
            frames: frames.clone(),
            pace: Arc::clone(pace),
            budget: None,
        }
    }

    /// A ledger with `request_id` as its transfer, as `open` leaves it.
    fn paced(request_id: &str) -> Arc<Pace> {
        let pace = Arc::new(Pace::default());
        pace.begin(request_id);
        pace
    }

    /// Whether a frame is waiting: with time paused, the wait ends as soon as
    /// every task is idle, so this says the transfer stopped, not that it was
    /// slow.
    async fn nothing_waiting(frames: &mut mpsc::Receiver<Value>) -> bool {
        tokio::time::timeout(std::time::Duration::from_secs(60), frames.recv())
            .await
            .is_err()
    }

    /// Spawns the transfer of `bytes` under `request_id` on `pace`.
    fn transfer(
        pace: &Arc<Pace>,
        request_id: &str,
        bytes: Vec<u8>,
        frames: &mpsc::Sender<Value>,
    ) -> tokio::task::JoinHandle<()> {
        let (pace, frames, request_id) = (Arc::clone(pace), frames.clone(), request_id.to_owned());
        tokio::spawn(async move {
            let total = bytes.len() as u64;
            let read = Read::file(bytes, total);
            let looked = view("photo.png", DisplayKind::File);
            chunks(
                &request_id,
                &looked,
                Shown::Image,
                read,
                &unmetered(&frames, &pace),
            )
            .await;
        })
    }

    /// Every way a pull request's file can be answered has its own word, and
    /// what the host says of the file goes with its lines and without them.
    #[tokio::test]
    async fn a_pull_requests_file_is_sent_as_a_changes_lines_or_says_why_there_are_none() {
        let file = |status, lines| {
            Ok(ChangedFile {
                status,
                previous: (status == ChangedFileStatus::Renamed).then(|| "src/old.rs".to_owned()),
                generated: false,
                lines,
            })
        };
        let hunks = ChangedLines::Hunks {
            text: "@@ -1 +1 @@\n-a\n+b\n".to_owned(),
            cut: true,
        };
        let read = pr_file(file(ChangedFileStatus::Renamed, hunks), true, "w1#1")
            .unwrap_or_else(|(state, _)| panic!("{state}"));
        let (frames, mut sent) = mpsc::channel(8);
        let pace = paced("r-1");
        send_read("r-1", "w1#1", "diff", read, &unmetered(&frames, &pace)).await;
        let head = sent_next(&mut sent).await;
        assert_eq!(
            (&head["mode"], &head["view_id"], &head["truncated"]),
            (&json!("diff"), &json!("w1#1"), &json!(true))
        );
        assert_eq!(
            head["change"],
            json!({"status": "renamed", "previous": "src/old.rs", "generated": true})
        );
        let state = |read| pr_file(read, false, "w1#1").err().expect("no lines");
        let plain =
            |status: &str| Some(json!({"status": status, "previous": null, "generated": false}));
        assert_eq!(
            state(file(ChangedFileStatus::Added, ChangedLines::Binary)),
            ("binary", plain("added"))
        );
        assert_eq!(
            state(file(ChangedFileStatus::Deleted, ChangedLines::LeftOut)),
            ("too_large", plain("deleted"))
        );
        for (failure, word) in [
            (ChangedFileFailure::HeadMoved, "head_moved"),
            (ChangedFileFailure::Gone, "not_found"),
            (ChangedFileFailure::PastReach, "too_large"),
            (ChangedFileFailure::Unread("offline".into()), "unavailable"),
        ] {
            assert_eq!(state(Err(failure)), (word, None));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn chunks_go_out_only_as_far_as_the_phone_confirmed() {
        let looked = view("notes.md", DisplayKind::File);
        let bytes = vec![b'a'; CHUNK * 6 + 10];
        let total = bytes.len() as u64 + 5;
        let (frames, mut sent) = mpsc::channel(64);
        let pace = paced("r-1");
        let paced_here = Arc::clone(&pace);
        let task = tokio::spawn(async move {
            let read = Read::file(bytes, total);
            chunks(
                "r-1",
                &looked,
                Shown::Document,
                read,
                &unmetered(&frames, &paced_here),
            )
            .await;
        });
        let head = sent_next(&mut sent).await;
        assert_eq!(head["type"], "look_head");
        assert_eq!(head["mode"], "markdown");
        assert_eq!(head["chunks"], 7);
        assert_eq!(head["truncated"], true);
        // The head and the chunks after it fill the ledger.
        for seq in 0..LOOK_FRAMES - 1 {
            let chunk = sent_next(&mut sent).await;
            assert_eq!(
                (chunk["type"].as_str(), chunk["seq"].as_u64()),
                (Some("look_chunk"), Some(seq))
            );
        }
        // The next waits for the phone: a timer never releases it, nor a
        // confirmation of a chunk that was not sent or of another request.
        assert!(
            nothing_waiting(&mut sent).await,
            "a chunk left past the ledger"
        );
        pace.look_ack("r-1", 6);
        pace.look_ack("r-0", 0);
        assert!(
            nothing_waiting(&mut sent).await,
            "an ack of nothing sent made room"
        );
        // Chunk 0 confirmed: it and the head have left, so two more go.
        pace.look_ack("r-1", 0);
        assert_eq!(sent_next(&mut sent).await["seq"], LOOK_FRAMES - 1);
        assert_eq!(sent_next(&mut sent).await["seq"], LOOK_FRAMES);
        assert!(nothing_waiting(&mut sent).await);
        for seq in LOOK_FRAMES..=6 {
            pace.look_ack("r-1", seq);
        }
        let mut rest = Vec::new();
        while let Ok(frame) =
            tokio::time::timeout(std::time::Duration::from_secs(1), sent.recv()).await
        {
            let frame = frame.expect("the transfer is still sending");
            if let Some(seq) = frame["seq"].as_u64() {
                pace.look_ack("r-1", seq);
            }
            rest.push(frame);
            if rest.last().is_some_and(|frame| frame["type"] == "look_end") {
                break;
            }
        }
        let seqs: Vec<u64> = rest
            .iter()
            .filter_map(|frame| frame["seq"].as_u64())
            .collect();
        assert_eq!(seqs, (LOOK_FRAMES + 1..7).collect::<Vec<_>>());
        let end = rest.last().unwrap();
        assert_eq!(
            (end["type"].as_str(), end["view_id"].as_str()),
            (Some("look_end"), Some("d-1"))
        );
        task.await.unwrap();
    }

    /// The relay frames a phone that reads nothing is left with after it
    /// opened `opens` Views, each replacing the last (`closed_between`: the
    /// detail closed in between, which ends the transfer before the next
    /// begins), counted as the relay counts them by sealing each frame in a
    /// real session.
    async fn queued_after(opens: usize, closed_between: bool) -> usize {
        use hide_relay_protocol::noise::{NoiseKeypair, Session};
        let key = NoiseKeypair::generate().unwrap();
        let mut phone = Session::initiator(&key.public_key(), 7).unwrap();
        let mut device = Session::responder(&key, 7).unwrap();
        device
            .read_handshake(&phone.write_handshake().unwrap())
            .unwrap();
        phone
            .read_handshake(&device.write_handshake().unwrap())
            .unwrap();

        // One ledger for the connection's life, as `phone.rs` keeps it.
        let pace = Arc::new(Pace::default());
        let (frames, mut sent) = mpsc::channel(64);
        let mut queued = 0;
        let mut running: Option<tokio::task::JoinHandle<()>> = None;
        for open in 0..opens {
            // The longest request id a phone may send, and the largest image.
            let request_id = format!("{open:0>64}");
            if closed_between && let Some(task) = running.take() {
                task.abort();
            }
            pace.begin(&request_id);
            if let Some(task) = running.take() {
                task.abort();
            }
            running = Some(transfer(
                &pace,
                &request_id,
                vec![0x89; IMAGE_CAP as usize],
                &frames,
            ));
            while let Ok(Some(frame)) =
                tokio::time::timeout(std::time::Duration::from_secs(60), sent.recv()).await
            {
                let relay_frames = device.send_message(frame.to_string().as_bytes()).unwrap();
                if frame["type"] == "look_chunk" {
                    assert_eq!(relay_frames.len(), 1, "a chunk is one relay frame");
                }
                queued += relay_frames.len();
            }
            assert!(
                !running.as_ref().unwrap().is_finished(),
                "the transfer waits for the phone"
            );
        }
        running.unwrap().abort();
        queued
    }

    /// A phone that reads nothing confirms nothing: every View frame sent sits
    /// in the relay's queue for it, and the relay drops a phone whose queue
    /// fills. One View leaves room for the largest frame the phone is sent
    /// beside it; each View opened before anything arrived adds only its head
    /// and chunk 0, closed in between or not.
    #[tokio::test(start_paused = true)]
    async fn a_phone_that_reads_nothing_never_fills_its_relay_queue() {
        let largest_beside = FRAME_LIMIT.div_ceil(CHUNK_DATA);
        let one = queued_after(1, false).await;
        assert_eq!(one as u64, LOOK_FRAMES);
        assert!(
            one + largest_beside <= MAX_QUEUED_FRAMES,
            "{one} + {largest_beside}"
        );
        for opens in [2, 3] {
            for closed_between in [false, true] {
                let queued = queued_after(opens, closed_between).await as u64;
                assert!(
                    queued <= LOOK_FRAMES + 2 * (opens as u64 - 1),
                    "{queued} frames after {opens} opens (closed between: {closed_between})"
                );
            }
        }
        assert!(queued_after(2, false).await < MAX_QUEUED_FRAMES);
    }

    /// The ledger never waits on frames no confirmation will clear: a View
    /// with no chunk (its head and end) and the end of a finished View are
    /// never confirmed, and the View opened after them still runs to its end.
    #[tokio::test(start_paused = true)]
    async fn a_view_after_unconfirmed_frames_still_finishes() {
        let pace = Arc::new(Pace::default());
        let (frames, mut sent) = mpsc::channel(64);
        // A finished View whose chunk was confirmed, its end not.
        pace.begin("r-1");
        let first = transfer(&pace, "r-1", vec![1; 10], &frames);
        assert_eq!(sent_next(&mut sent).await["type"], "look_head");
        assert_eq!(sent_next(&mut sent).await["seq"], 0);
        pace.look_ack("r-1", 0);
        assert_eq!(sent_next(&mut sent).await["type"], "look_end");
        first.await.unwrap();
        // An empty View: a head and an end, nothing to confirm.
        pace.begin("r-2");
        let empty = transfer(&pace, "r-2", Vec::new(), &frames);
        assert_eq!(sent_next(&mut sent).await["type"], "look_head");
        assert_eq!(sent_next(&mut sent).await["type"], "look_end");
        empty.await.unwrap();
        // The next View goes to its end, the phone confirming each chunk.
        pace.begin("r-3");
        let last = transfer(&pace, "r-3", vec![1; CHUNK * 5], &frames);
        let mut chunks = 0;
        loop {
            let frame = sent_next(&mut sent).await;
            if let Some(seq) = frame["seq"].as_u64() {
                pace.look_ack("r-3", seq);
                chunks += 1;
            }
            if frame["type"] == "look_end" {
                break;
            }
        }
        assert_eq!(chunks, 5);
        last.await.unwrap();
    }

    /// A file deleted since its View opened, and one outside every checkout,
    /// are answered with their reason, which the phone shows with nothing to
    /// retry; the readers' answer is what `read` turns into the state.
    #[tokio::test]
    async fn a_file_gone_or_outside_every_checkout_is_answered_with_its_reason() {
        let home = tempfile::tempdir().unwrap();
        let checkout = home.path().join("checkout");
        std::fs::create_dir(&checkout).unwrap();
        std::fs::write(checkout.join("notes.md"), "# notes").unwrap();
        std::fs::write(home.path().join("secret.md"), "no").unwrap();
        let boundary = crate::boundary::Boundary::new(home.path()).unwrap();
        boundary.set_roots(vec![crate::boundary::Root {
            workspace_id: "w1".to_owned(),
            checkout_id: "c1".to_owned(),
            path: checkout.clone(),
        }]);
        let wire = |path: std::path::PathBuf| hide_platform::path::to_wire_lossy(&path);
        for (path, state) in [
            (wire(checkout.join("gone.md")), "not_found"),
            (wire(home.path().join("secret.md")), "outside_roots"),
        ] {
            let event = json!({"payload": {"request_id": "r-1", "path": path, "offset": 0, "length": TEXT_CAP}});
            let (mut sink, mut answers) = mpsc::channel::<Message>(2);
            server::send_opened_file_bytes(&mut sink, &event, boundary.open_file(&path))
                .await
                .unwrap();
            let Some(Message::Text(text)) = answers.recv().await else {
                panic!("{path}: no refusal");
            };
            assert_eq!(
                refusal_state(&refusal_reason(&text)),
                state,
                "{path}: {text}"
            );
        }
    }

    /// A device's helper judges its own paths: its refusals reach the phone
    /// as the same reasons this Mac's boundary gives, and anything else it
    /// answers is a read that failed.
    #[test]
    fn a_devices_refusal_reads_as_this_macs() {
        use hide_core::node_access::LinkError;
        use hide_node_link::{ErrorCode, HostError};
        let state = |error: LinkError| {
            refusal_state(
                server::device_refusal(&error).map_or("read_failed", |refusal| refusal.code()),
            )
        };
        let refused = |code| LinkError::Refused(HostError::new(code, "refused"));
        assert_eq!(state(refused(ErrorCode::NotFound)), "not_found");
        assert_eq!(state(refused(ErrorCode::OutsideRoot)), "outside_roots");
        assert_eq!(state(refused(ErrorCode::InvalidPath)), "outside_roots");
        for code in [
            ErrorCode::PermissionDenied,
            ErrorCode::RootReplaced,
            ErrorCode::Io,
        ] {
            assert_eq!(state(refused(code)), "failed", "{code:?}");
        }
        assert_eq!(state(LinkError::Busy), "failed");
        assert_eq!(state(LinkError::NotConnected("gone".to_owned())), "failed");
    }

    #[tokio::test]
    async fn a_document_is_drawn_as_markdown_by_the_desktops_own_rule() {
        for (name, mode) in [
            ("a.md", "markdown"),
            ("a.markdown", "markdown"),
            ("a.mdown", "markdown"),
            ("a.mdx", "text"),
            ("a.txt", "text"),
        ] {
            let looked = view(name, DisplayKind::File);
            let (frames, mut sent) = mpsc::channel(8);
            let read = Read::file(b"# title".to_vec(), 7);
            chunks(
                "r-3",
                &looked,
                Shown::Document,
                read,
                &unmetered(&frames, &paced("r-3")),
            )
            .await;
            assert_eq!(sent_next(&mut sent).await["mode"], mode, "{name}");
        }
    }

    /// B20: the picture of a page leaves as chunks like an image, and its head
    /// says the address, when it was taken and by which machine's desktop.
    #[tokio::test]
    async fn a_pages_picture_is_sent_with_its_address_time_and_machine() {
        let looked = view("localhost", DisplayKind::Browser);
        let (frames, mut sent) = mpsc::channel(8);
        let read = Read {
            bytes: vec![0xff, 0xd8, 0xff, 0xe0, 1, 2, 3],
            total: 7,
            cut: false,
            page: Some(PageFacts {
                url: "http://localhost:5173/".to_owned(),
                taken_unix_ms: 1_700_000_000_000,
                device_id: "mac-1".to_owned(),
            }),
            change: None,
        };
        chunks(
            "r-5",
            &looked,
            Shown::Page,
            read,
            &unmetered(&frames, &paced("r-5")),
        )
        .await;
        let head = sent_next(&mut sent).await;
        assert_eq!(head["type"], "look_head");
        assert_eq!(head["mode"], "page");
        assert_eq!(head["url"], "http://localhost:5173/");
        assert_eq!(head["taken_at"], 1_700_000_000_000_u64);
        assert_eq!(head["taken_by"], "mac-1");
        assert_eq!(head["size"], 7);
        assert_eq!(sent_next(&mut sent).await["type"], "look_chunk");
        assert_eq!(sent_next(&mut sent).await["type"], "look_end");
    }

    fn change(path: &str, status: ChangedFileStatus, counts: Option<(u32, u32)>) -> LookChange {
        LookChange {
            path: path.to_owned(),
            status,
            added: counts.map(|counts| counts.0),
            removed: counts.map(|counts| counts.1),
        }
    }

    /// B14: the desktop's list shows no number for a file Git does not track
    /// yet, so the phone shows `새 파일` alone; `binary` is only for a tracked
    /// file Git could not count.
    #[test]
    fn an_untracked_file_has_no_counts_and_is_no_binary() {
        use ChangedFileStatus::{Modified, Untracked};
        let files = [
            change("src/old.rs", Modified, Some((6, 2))),
            change("src/fresh.ts", Untracked, None),
            change("assets/logo.png", Modified, None),
        ];
        let frame = changes_frame("r-1", "d-1", &files, &files.iter().collect::<Vec<_>>());
        let rows: Vec<(&str, Value, Value, bool)> = frame["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["path"].as_str().unwrap(),
                    row["added"].clone(),
                    row["removed"].clone(),
                    row["binary"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("src/old.rs", json!(6), json!(2), false),
                ("src/fresh.ts", Value::Null, Value::Null, false),
                ("assets/logo.png", Value::Null, Value::Null, true),
            ]
        );
        assert_eq!(
            (frame["added"].as_u64(), frame["removed"].as_u64()),
            (Some(6), Some(2))
        );
        assert_eq!(frame["count"], 3);
    }

    /// B26: a device whose link could not be had is unreachable, not a read
    /// that failed; a linked one says nothing.
    #[test]
    fn a_device_without_a_link_is_unreachable_and_a_linked_one_is_not() {
        assert_eq!(link_state(Ok(()), "d-1"), None);
        assert_eq!(
            link_state(Err("The device helper is not ready".to_owned()), "d-1"),
            Some("device_unreachable")
        );
    }

    #[tokio::test]
    async fn a_document_that_is_not_text_is_named_and_never_sent() {
        let looked = view("notes.txt", DisplayKind::File);
        let (frames, mut sent) = mpsc::channel(8);
        let read = Read::file(vec![0x50, 0x4b, 0, 3, 4], 5);
        chunks(
            "r-2",
            &looked,
            Shown::Document,
            read,
            &unmetered(&frames, &paced("r-2")),
        )
        .await;
        let answer = sent_next(&mut sent).await;
        assert_eq!(
            (answer["type"].as_str(), answer["state"].as_str()),
            (Some("look_result"), Some("other"))
        );
        assert!(sent.try_recv().is_err(), "nothing follows the answer");
    }

    /// An agent's View of a file outside every checkout: the core's grant
    /// for it and its name, never a path.
    fn outside(grant: char, name: &str, kind: ExternalKind) -> LookView {
        let mut looked = view(name, DisplayKind::External);
        looked.path = String::new();
        looked.external = Some(hide_core::ExternalFile {
            grant: grant.to_string().repeat(32),
            name: name.to_owned(),
            kind,
            agent_opened: true,
        });
        looked
    }

    /// The frames the phone is sent for one `look_open` of `looked`, the
    /// phone confirming each chunk, up to the last.
    async fn answered(mobile: &Arc<Mobile>, looked: LookView) -> Vec<Value> {
        let pace = Arc::new(Pace::default());
        let (frames, mut sent) = mpsc::channel(64);
        let _transfer = open(
            mobile,
            &unmetered(&frames, &pace),
            "r-1",
            looked,
            Reads::default(),
            &Lists::default(),
        );
        let mut got = Vec::new();
        loop {
            let frame = sent_next(&mut sent).await;
            if let Some(seq) = frame["seq"].as_u64() {
                pace.look_ack("r-1", seq);
            }
            let last = matches!(frame["type"].as_str(), Some("look_end" | "look_result"));
            got.push(frame);
            if last {
                return got;
            }
        }
    }

    /// The page reasons a phone is told are the three the operator can act
    /// on, each the host's or the browser control's own word, and no other.
    #[test]
    fn a_page_is_told_only_the_reasons_the_operator_can_act_on() {
        for (reason, told) in [
            ("no_window", Some("no_window")),
            ("window_elsewhere", Some("window_elsewhere")),
            ("not_drawn", Some("not_drawn")),
            ("not_loaded", Some("not_drawn")),
            ("capture_timeout", None),
            ("browser_control_busy", None),
            ("display_closed", None),
        ] {
            assert_eq!(page_reason(reason), told, "{reason}");
        }
    }

    /// mission-135 phone-files: a sent picture is named in the shape Hide
    /// gives a sent file on this computer, and nothing else rides along: no
    /// device, no path, no other kind of name.
    #[test]
    fn a_sent_request_names_a_file_in_the_shape_hide_keeps_it_under() {
        let stored = "01234567-0123-4123-8123-0123456789ab-0-shot.png";
        let ask = |sent: &str| json!({"type": "still_open", "request_id": "s-1", "sent": sent});
        let read = |message: &Value| sent_request(message).map(|request| request.name.to_owned());
        assert_eq!(read(&ask(stored)), Ok(stored.to_owned()));
        // tray-phone: a sent file that is not a picture is named the same way.
        let notes = "01234567-0123-4123-8123-0123456789ab-notes.md";
        assert_eq!(read(&ask(notes)), Ok(notes.to_owned()));
        let mut on_device = ask(stored);
        on_device["device_id"] = json!("studio");
        assert_eq!(
            read(&on_device),
            Err(Malformed::Beyond("device_id".to_owned()))
        );
        for refused in [
            "hide-01234567-0123-4123-8123-0123456789ab-0.png",
            "/etc/01234567-0123-4123-8123-0123456789ab-0-shot.png",
            "01234567-0123-4123-8123-0123456789ab-0-../shot.png",
            "shot.png",
        ] {
            assert_eq!(read(&ask(refused)), Err(Malformed::Invalid), "{refused}");
        }
    }

    /// mission-136 c1: a `still_open` names a request and a picture by the
    /// core's shape of a name, and nothing a path could ride in; a phone may
    /// read only a picture its mission frame lists on a step
    /// (`picture_names`; the request itself, in `phone.rs`).
    #[test]
    fn a_still_request_names_a_listed_picture_and_nothing_a_path_could_ride_in() {
        let name = "0123456789abcdef0123456789abcdef";
        let ask = json!({"type": "still_open", "request_id": "s-1", "still": name});
        assert_eq!(
            still_request(&ask),
            Ok(StillRequest {
                request_id: "s-1",
                still: name
            })
        );
        for field in ["path", "root", "device_id"] {
            let mut beyond = ask.clone();
            beyond[field] = json!("/etc/passwd");
            assert_eq!(
                still_request(&beyond),
                Err(Malformed::Beyond(field.to_owned()))
            );
        }
        for still in ["../index.json", "0123456789ABCDEF0123456789ABCDEF", "abc"] {
            let mut wrong = ask.clone();
            wrong["still"] = json!(still);
            assert_eq!(still_request(&wrong), Err(Malformed::Invalid), "{still}");
        }
        let mut no_id = ask.clone();
        no_id.as_object_mut().unwrap().remove("request_id");
        assert_eq!(still_request(&no_id), Err(Malformed::Invalid));

        let rest = json!({
            "navigator": {"agents": []},
            "missions": {"items": [{
                "id": "m1", "title": "mission", "device_id": "local", "status": "running",
                "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude", "present": true, "takes_answers": true},
                "created_at_unix_ms": 1,
                "nodes": [{"key": "a", "title": "step", "kind": "change", "status": "done",
                           "views": [{"label": "index.html", "still": name}]}],
            }]},
        });
        let missions = PhoneMissions::project(
            &rest,
            "local",
            &super::super::projection::project(&rest, "local"),
        );
        assert_eq!(picture_names(&missions), HashSet::from([name.to_owned()]));
        assert!(picture_names(&PhoneMissions::default()).is_empty());
    }

    /// mission-136 c1: a kept picture reaches the phone along a View's own
    /// transfer, a `look_head` of mode `image` under the picture's name, its
    /// chunks paced by the phone's `look_ack` and a `look_end`, read by the
    /// desktop's reader of the page stills folder; a picture no longer kept
    /// is answered `not_found`, which the phone draws as no picture.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_kept_picture_reaches_the_phone_paced_and_one_no_longer_kept_reads_not_found() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let folder = hide_kit::layout::page_stills_dir(&directory.path().join("state"));
        std::fs::create_dir_all(&folder).unwrap();
        let name = "0123456789abcdef0123456789abcdef";
        let jpeg: Vec<u8> = (0..CHUNK + 7).map(|at| (at % 251) as u8).collect();
        std::fs::write(folder.join(format!("{name}.jpg")), &jpeg).unwrap();

        let pace = Arc::new(Pace::default());
        let (frames, mut sent) = mpsc::channel(64);
        let _transfer = open_still(&mobile, &unmetered(&frames, &pace), "s-1", name);
        let head = sent_next(&mut sent).await;
        assert_eq!(
            (
                &head["type"],
                &head["view_id"],
                &head["mode"],
                &head["chunks"],
                &head["truncated"]
            ),
            (
                &json!("look_head"),
                &json!(name),
                &json!("image"),
                &json!(2),
                &json!(false)
            )
        );
        let mut joined = Vec::new();
        loop {
            let frame = sent_next(&mut sent).await;
            if frame["type"] == "look_end" {
                assert_eq!(frame["view_id"], name);
                break;
            }
            assert_eq!(frame["request_id"], "s-1");
            joined.extend(STANDARD.decode(frame["data"].as_str().unwrap()).unwrap());
            pace.look_ack("s-1", frame["seq"].as_u64().unwrap());
        }
        assert_eq!(joined, jpeg);

        let gone = "f".repeat(32);
        let _transfer = open_still(&mobile, &unmetered(&frames, &pace), "s-2", &gone);
        assert_eq!(
            sent_next(&mut sent).await,
            json!({"type": "look_result", "request_id": "s-2", "view_id": gone, "state": "not_found"})
        );
    }

    /// Doop 10, mission-177: a file outside every checkout that an agent
    /// opened is read with no desktop window open, now, on each open, and
    /// drawn like any other file; an HTML page has the files of its folder
    /// that it names folded in. A file gone or swapped for something else,
    /// and one the operator clicked, which only an open window reads, are
    /// each answered with their reason and no content. A page still needs a window to take
    /// its picture.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_agents_outside_file_is_read_with_no_window_open() {
        use crate::outside_files::tests::hold;
        const PNG: &[u8] = b"\x89PNG\r\n\x1a\nimage";
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let answer = |frames: &[Value]| {
            assert_eq!(frames.len(), 1, "content went out: {frames:?}");
            frames[0]["state"].clone()
        };
        let place = tempfile::tempdir().unwrap();
        let put = |name: &str, bytes: &[u8]| {
            let path = place.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        std::fs::create_dir(place.path().join("art")).unwrap();
        put("art/logo.png", PNG);
        let shot = put("shot.png", PNG);
        let notes = put("notes.md", b"# notes");
        let mock = put(
            "mock.html",
            b"<img src=\"art/logo.png\"><img src=\"gone.png\">",
        );
        let files = mobile.outside_files();
        hold(files, 'a', &shot, ExternalKind::Image);
        hold(files, 'b', &notes, ExternalKind::Text);
        hold(files, 'c', &mock, ExternalKind::Html);

        let frames = answered(&mobile, outside('a', "shot.png", ExternalKind::Image)).await;
        assert_eq!(frames[0]["mode"], "image");
        assert_eq!(frames[0]["total"], PNG.len());
        assert_eq!(
            STANDARD
                .decode(frames[1]["data"].as_str().unwrap())
                .unwrap(),
            PNG
        );
        assert_eq!(frames.last().unwrap()["type"], "look_end");
        // Each open reads again: nothing was kept from the first.
        put("shot.png", b"\x89PNG again");
        let frames = answered(&mobile, outside('a', "shot.png", ExternalKind::Image)).await;
        assert_eq!(frames[0]["total"], 10);

        let frames = answered(&mobile, outside('b', "notes.md", ExternalKind::Text)).await;
        assert_eq!(frames[0]["mode"], "markdown");

        let frames = answered(&mobile, outside('c', "mock.html", ExternalKind::Html)).await;
        assert_eq!(frames[0]["mode"], "html");
        let document: String = frames
            .iter()
            .filter_map(|frame| frame["data"].as_str())
            .map(|data| String::from_utf8(STANDARD.decode(data).unwrap()).unwrap())
            .collect();
        assert!(document.contains("data:image/png;base64,"), "{document}");
        // A file its folder does not have stays as its address.
        assert!(document.contains("src=\"gone.png\""), "{document}");

        put("notes.md", b"\x7fELF\x02\x01");
        let looked = || outside('b', "notes.md", ExternalKind::Text);
        assert_eq!(answer(&answered(&mobile, looked()).await), "file_replaced");
        std::fs::remove_file(&notes).unwrap();
        assert_eq!(answer(&answered(&mobile, looked()).await), "not_found");
        std::fs::File::create(&shot)
            .unwrap()
            .set_len(IMAGE_CAP + 1)
            .unwrap();
        let looked = outside('a', "shot.png", ExternalKind::Image);
        assert_eq!(answer(&answered(&mobile, looked).await), "too_large");

        // The operator clicked the very page the agent opened, in another
        // agent's terminal: the same grant, and still the window's to read.
        let mut clicked = outside('c', "mock.html", ExternalKind::Html);
        clicked.external.as_mut().unwrap().agent_opened = false;
        assert_eq!(answer(&answered(&mobile, clicked).await), "no_window");

        let mut page = view("landing", DisplayKind::Browser);
        page.url = Some("https://example.com/".into());
        let frames = answered(&mobile, page).await;
        assert_eq!(frames[0]["state"], "page");
        assert_eq!(frames[0]["reason"], "no_window");
        assert_eq!(frames[0]["url"], "https://example.com/");
    }

    /// Every reason a read can give is a state the phone words.
    #[test]
    fn an_outside_files_reason_becomes_the_state_the_phone_words() {
        for (reason, state) in [
            ("grant_gone", "grant_expired"),
            ("missing", "not_found"),
            ("ENOENT", "not_found"),
            ("not_physical", "file_replaced"),
            ("not_a_file", "file_replaced"),
            ("changed", "file_replaced"),
            ("outside_file_no_window", "no_window"),
            ("no_answer", "failed"),
            ("read_failed", "failed"),
        ] {
            assert_eq!(outside_state(reason), state, "{reason}");
        }
    }
}
