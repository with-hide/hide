//! Where the outside files an agent of this machine opened lie, for the
//! screens that are not this machine's desktop window: a phone and another
//! machine's view of this one read them here, whether a window is open or
//! not (docs/browser-displays/file-boundary.md, Outside pages).
//!
//! hided sees an agent's path once, on its way to the window that grants the
//! file (`outside_open.rs`). Once the core has opened the View as that
//! agent's, the grant's file is held here: in this process's memory alone,
//! for as long as such a View is open. It is in no store, no log, no frame a
//! screen gets and never in the core, which knows the grant. A restart of
//! hided forgets every place, and closes those tabs as before. A file the
//! operator clicked has no place here: it is only the window's to read, while
//! one is open.
//!
//! With no desktop window open and a phone paired to see it, hided grants
//! the file itself (`OutsideFiles::grant`), by the window's rule and for the
//! same file the same grant. A window takes every place over when it attaches
//! (`OutsideFiles::places`, the answer to its registration), before it tells
//! the core which files it holds, so the tabs go on in it as ones asleep.
//!
//! A first open and every read after it judge the file by one rule, the
//! window's (`externalRoute` in `desktop/src/main/externalFiles.ts`): both
//! read `contracts/outside-kinds.json` and are held equal by the cases of
//! `contracts/outside-judgement.json`. A read judges it on the very handle
//! the bytes come from: a link at its path or above it, a folder, a program,
//! another kind or a file gone gives its reason and no byte.
//!
//! macOS may refuse this process a folder it lets the desktop app read
//! (Downloads, Desktop, Documents), or hold the read while it asks. Then the
//! window that granted the file reads it, as it reads a clicked one.

use std::collections::HashMap;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hide_core::workspace_control::ExternalKind;
use hide_platform::fs::identity::canonical;
use hide_platform::fs::{is_link_refusal, open_physical};
use hide_platform::path::RelPath;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Notify, Semaphore};

use crate::browser_control::{BrowserControl, OutsideBytes};

/// What a file's name and size decide of where it opens
/// (`contracts/outside-kinds.json`), which the desktop window reads too.
#[derive(Deserialize)]
struct Kinds {
    max_file_bytes: u64,
    image: Vec<String>,
    video: Vec<String>,
    audio: Vec<String>,
    installer: Vec<String>,
}
static KINDS: LazyLock<Kinds> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../contracts/outside-kinds.json"))
        .expect("the build's own table of outside files")
});
/// Whether a lower-case extension names a video or a sound.
pub(crate) fn is_media(extension: &str) -> bool {
    let holds = |list: &[String]| list.iter().any(|one| one == extension);
    holds(&KINDS.video) || holds(&KINDS.audio)
}

/// How much of a file tells a program, a PDF and text apart.
const HEAD_BYTES: usize = 8192;
/// How long a read may take before its file cannot be read: a folder on a
/// network that went away, or a question macOS is asking, answers never.
const READ_WAIT: Duration = Duration::from_secs(8);
/// Reads at once. What it counts is the threads reading, one that outlived
/// `READ_WAIT` included until the system answers it, so a folder that never
/// answers holds this many and no more. The routes ask four at once
/// (`MAX_OUTSIDE_READS`) and each phone one; past it the window is asked.
const MAX_READS: usize = 8;
/// How often closed Views' places are forgotten, while any is held.
const FORGET_EVERY: Duration = Duration::from_secs(2);
/// Places held at once, as many as the window remembers
/// (`MAX_REMEMBERED_FILES`): what it counts is the open Views on an outside
/// file, which each agent's open of a new one adds. Once hided's own grant
/// opened past it, the one granted longest ago is forgotten and its tab
/// closes, as the window does (`Opening::placed`); an open is refused only
/// while this many others are under way, since none of those can go.
const MAX_PLACES: usize = 320;

/// An outside file as first judged: its physical path, and its viewer.
#[derive(Clone)]
struct Held {
    real: PathBuf,
    kind: ExternalKind,
    /// When it was granted last, in Unix ms: the oldest is forgotten first.
    at: u64,
    /// hided granted it, so its tab stands on this place alone until a window
    /// takes it over, whoever opened it; a window's own grant is held only
    /// for an agent's View.
    here: bool,
    /// Opens of it whose View the core has not placed yet (`Opening`).
    opening: usize,
    /// Whether the core placed a View on it: a place none ever stood on goes
    /// with the open that made it.
    placed: bool,
}

/// Why a file was not read here.
#[derive(Debug, Eq, PartialEq)]
enum Unread {
    /// The file itself, by the window's own words for it.
    Because(&'static str),
    /// The View is not an agent's open, or its file has no place here: the
    /// window's file alone.
    NotHeld,
    /// macOS keeps the folder from this process.
    NotAllowed,
    /// No answer in time, or as many reads as may be are waiting for one.
    NoAnswer,
}

/// Why hided did not grant a file: a reason an agent reads
/// (`outside_open::refusal`), or a window that attached meanwhile, whose file
/// it is to grant.
#[derive(Debug, Eq, PartialEq)]
pub enum NotGranted {
    Because(&'static str),
    WindowCame,
}

/// A file hided granted: what the core opens it by.
pub struct Granted {
    pub grant: String,
    pub name: String,
    pub kind: ExternalKind,
    /// Keeps the place until the open is over, whether or not the core took
    /// it.
    pub opening: Opening,
}

/// An open under way: its place stays though the core names no View of it
/// yet, and a window that attaches meanwhile is told of it.
pub struct Opening {
    files: Arc<OutsideFiles>,
    grant: String,
}

impl Opening {
    /// The core placed the View, so its place stands with it; answers the
    /// grants forgotten to make room for it, whose tabs are to close. An
    /// open the core refused never gets here, and costs no tab its file.
    /// It waits out an answer of the core asked before the View was there,
    /// which would drop the place of a View that just opened: its tab lost
    /// its file, and the next open made a second one (with-hide/hide#4290).
    pub fn placed(self) -> Vec<String> {
        let _settling = self.files.settle();
        let mut held = self.files.held();
        if let Some(held) = held.get_mut(&self.grant) {
            held.placed = true;
        }
        let mut idle: Vec<(u64, String)> = held
            .iter()
            .filter(|(_, held)| held.opening == 0)
            .map(|(grant, held)| (held.at, grant.clone()))
            .collect();
        idle.sort_unstable();
        idle.truncate(held.len().saturating_sub(MAX_PLACES));
        let forgot: Vec<String> = idle.into_iter().map(|(_, grant)| grant).collect();
        held.retain(|grant, _| !forgot.contains(grant));
        drop(held);
        forgot
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        let mut places = self.files.held();
        if let Some(held) = places.get_mut(&self.grant) {
            held.opening -= 1;
            if held.opening == 0 && !held.placed {
                places.remove(&self.grant);
            }
        }
    }
}

pub struct OutsideFiles {
    windows: Arc<BrowserControl>,
    /// The places, by grant: never more than the Views on outside files and
    /// the opens under way, since each change keeps the core's list of those
    /// alone. The window bounds that list at `MAX_REMEMBERED_FILES`, past
    /// which it forgets the file seen longest ago and the core closes its
    /// tab; hided's own grants hold to `MAX_PLACES`.
    held: Mutex<HashMap<String, Held>>,
    /// Held while the core is asked which Views are open and its answer is
    /// applied, so no answer from before a View opened drops its place, and
    /// no read waits for the core.
    settling: Mutex<()>,
    /// Told of a place held, for `follow`, which rests while there is none.
    placed: Notify,
    reads: Arc<Semaphore>,
}

impl OutsideFiles {
    pub fn new(windows: Arc<BrowserControl>) -> Self {
        Self {
            windows,
            held: Mutex::default(),
            settling: Mutex::default(),
            placed: Notify::new(),
            reads: Arc::new(Semaphore::new(MAX_READS)),
        }
    }

    fn held(&self) -> MutexGuard<'_, HashMap<String, Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn settle(&self) -> MutexGuard<'_, ()> {
        self.settling.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps where the file a window granted lies once its View opened, if an
    /// agent's open is what opened it: `live` names the grants of the open
    /// Views now and whether an agent opened each
    /// (`CoreHandle::outside_grants`), and every place without its View goes.
    pub fn hold(
        &self,
        grant: String,
        real: PathBuf,
        kind: ExternalKind,
        live: impl FnOnce() -> HashMap<String, bool>,
    ) {
        let _settling = self.settle();
        let live = live();
        let mut held = self.held();
        let (here, opening) = held
            .get(&grant)
            .map_or((false, 0), |held| (held.here, held.opening));
        held.insert(
            grant,
            Held {
                real,
                kind,
                at: crate::mobile::now_ms(),
                here,
                opening,
                placed: true,
            },
        );
        keep_open(&mut held, &live);
        drop(held);
        self.placed.notify_one();
    }

    /// Forgets every place whose View `live` no longer names, and answers
    /// whether any is left.
    fn forget_closed(&self, live: impl FnOnce() -> HashMap<String, bool>) -> bool {
        let _settling = self.settle();
        if self.held().is_empty() {
            return false;
        }
        let live = live();
        let mut held = self.held();
        keep_open(&mut held, &live);
        !held.is_empty()
    }

    /// Grants the file at `path` (wire spelling), or its page, with no
    /// desktop window to: judged as the window judges an agent's open
    /// (`agentOpen` in `desktop/src/main/externalFiles.ts`), and the grant it
    /// has already when the same file is held in the same viewer. `window`
    /// says whether one is attached, asked again as the grant is made, under
    /// the lock a window's `places` takes: so a grant is either in what an
    /// attaching window is told or left to that window.
    pub fn grant(
        self: &Arc<Self>,
        path: &str,
        page: bool,
        window: impl Fn() -> bool,
    ) -> Result<Granted, NotGranted> {
        let native = hide_platform::path::from_wire(path)
            .map_err(|_| NotGranted::Because("invalid_path"))?;
        let (real, kind) = self
            .on_a_thread(move || Ok(judge_first(&native, page)))
            .unwrap_or(Err("file_unavailable"))
            .map_err(NotGranted::Because)?;
        // A window takes it over by its wire spelling, so it has one.
        let name = hide_platform::path::to_wire(&real)
            .map(|wire| hide_platform::path::wire_name(&wire).to_owned())
            .map_err(|_| NotGranted::Because("invalid_path"))?;
        let mut held = self.held();
        if window() {
            return Err(NotGranted::WindowCame);
        }
        let known = held
            .iter()
            .find(|(_, held)| held.real == real && held.kind == kind)
            .map(|(grant, _)| grant.clone());
        let under_way = held.values().filter(|held| held.opening > 0).count();
        if known.is_none() && under_way >= MAX_PLACES {
            return Err(NotGranted::Because("outside_files_full"));
        }
        let grant = match known {
            Some(grant) => grant,
            None => new_grant(),
        };
        let place = held.entry(grant.clone()).or_insert(Held {
            real,
            kind,
            at: 0,
            here: true,
            opening: 0,
            placed: false,
        });
        // A window's grant opened again here is hided's too from now on.
        place.here = true;
        place.at = crate::mobile::now_ms();
        place.opening += 1;
        drop(held);
        self.placed.notify_one();
        hide_core::diagnostic!(json!({
            "component": "outside_files", "kind": "granted",
            "grant": grant, "file_kind": kind,
        }));
        Ok(Granted {
            name,
            kind,
            opening: Opening {
                files: Arc::clone(self),
                grant: grant.clone(),
            },
            grant,
        })
    }

    /// Every place held now, as a desktop window that registers takes them
    /// over (`ExternalFiles.adopt` in `desktop/src/main/externalFiles.ts`):
    /// to the desktop app of this machine alone, whose tabs they are.
    pub fn places(&self) -> Vec<Value> {
        self.held()
            .iter()
            .filter_map(|(grant, held)| {
                let path = hide_platform::path::to_wire(&held.real).ok()?;
                Some(json!({"id": grant, "kind": held.kind, "path": path, "seen": held.at}))
            })
            .collect()
    }

    /// The grants held now: a tab on one stays when a window names the files
    /// it holds and does not know it, as a desktop app older than `places`
    /// does not.
    pub fn grants(&self) -> Vec<String> {
        self.held().keys().cloned().collect()
    }

    /// The first `limit` bytes of `grant`'s file, or with `file` of a file
    /// in its folder that its page names, and the file's whole size, read
    /// now, for a View an agent opened (`agent_opened`). The same file the
    /// operator clicked elsewhere has the same grant, and that View is the
    /// window's to read even while a place is held for the agent's. The reason it is not is one of the window's
    /// (`ExternalFiles.readPart`), or `outside_file_no_window` for a file only
    /// a window may read while none is open.
    pub fn read(
        &self,
        grant: &str,
        agent_opened: bool,
        file: Option<&str>,
        limit: u64,
    ) -> Result<OutsideBytes, String> {
        let held = agent_opened
            .then(|| self.held().get(grant).cloned())
            .flatten();
        let read = held.as_ref().map_or(Err(Unread::NotHeld), |held| {
            self.read_here(held, file, limit)
        });
        match read {
            Ok(read) => Ok(read),
            Err(Unread::Because(reason)) => Err(reason.to_owned()),
            Err(unread) => self.read_in_window(grant, file, limit, &unread),
        }
    }

    fn read_here(
        &self,
        held: &Held,
        file: Option<&str>,
        limit: u64,
    ) -> Result<OutsideBytes, Unread> {
        let (held, file) = (held.clone(), file.map(str::to_owned));
        self.on_a_thread(move || read_held(&held, file.as_deref(), limit))
    }

    /// Runs `work` on a thread of its own, which `READ_WAIT` does not end but
    /// which keeps its place among `MAX_READS` until it does.
    fn on_a_thread<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, Unread> + Send + 'static,
    ) -> Result<T, Unread> {
        let place = Arc::clone(&self.reads)
            .try_acquire_owned()
            .map_err(|_| Unread::NoAnswer)?;
        let (answer, answered) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("outside-read".to_owned())
            .spawn(move || {
                let _place = place;
                let _ = answer.send(work());
            })
            .map_err(|_| Unread::NoAnswer)?;
        answered
            .recv_timeout(READ_WAIT)
            .unwrap_or(Err(Unread::NoAnswer))
    }

    /// Reads through the window that granted the file: one it alone holds, or
    /// one macOS may let it read and not this process. The window judges what
    /// it read by the same cases (`ExternalFiles.readPart`).
    fn read_in_window(
        &self,
        grant: &str,
        file: Option<&str>,
        limit: u64,
        unread: &Unread,
    ) -> Result<OutsideBytes, String> {
        hide_core::diagnostic!(json!({
            "component": "outside_files", "kind": "read.asked_window",
            "grant": grant, "reason": format!("{unread:?}"),
        }));
        match self.windows.external_read(grant, file, limit) {
            Ok(Ok(read)) => Ok(read),
            Ok(Err(reason)) => Err(reason),
            // Opening the app would not make the file system answer.
            Err(("outside_file_no_window", _)) if *unread == Unread::NoAnswer => {
                Err("no_answer".to_owned())
            }
            Err((reason, _)) => Err(reason.to_owned()),
        }
    }
}

/// Forgets the places of closed Views until `shutdown`. While no place is
/// held it rests and asks the core nothing.
pub async fn follow(
    files: Arc<OutsideFiles>,
    core: Arc<crate::core::CoreHandle>,
    shutdown: crate::ending::Ending,
) {
    let mut any = false;
    loop {
        tokio::select! {
            () = shutdown.ended() => return,
            () = files.placed.notified(), if !any => {}
            () = tokio::time::sleep(FORGET_EVERY), if any => {}
        }
        let (files, core) = (Arc::clone(&files), Arc::clone(&core));
        any = tokio::task::spawn_blocking(move || files.forget_closed(|| core.outside_grants()))
            .await
            .unwrap_or(false);
    }
}

/// Keeps the places whose View is open, or is being opened: a window's grant
/// only for a View an agent opened, hided's own for any.
fn keep_open(held: &mut HashMap<String, Held>, live: &HashMap<String, bool>) {
    held.retain(|grant, held| {
        held.opening > 0 || live.get(grant).is_some_and(|agent| *agent || held.here)
    });
}

/// A grant's id, of the window's shape: 32 hex digits.
fn new_grant() -> String {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).expect("getrandom");
    hex::encode(bytes)
}

/// The physical path and the viewer of the file at `path`, for an agent's
/// first open of it as a file or, with `page`, as its page, or the refusal
/// the agent reads.
fn judge_first(path: &Path, page: bool) -> Result<(PathBuf, ExternalKind), &'static str> {
    let real = canonical(path).map_err(|error| not_opened(&error))?;
    let opened = open_physical(&real).map_err(|error| not_opened(&error))?;
    let mut head = Vec::new();
    let read = (&opened)
        .take(HEAD_BYTES as u64)
        .read_to_end(&mut head)
        .and_then(|_| opened.metadata());
    let total = read.map_err(|error| not_opened(&error))?.len();
    let kind =
        viewer_of(&real, &head, total.max(head.len() as u64), !page).ok_or("unsupported_kind")?;
    if page && kind != ExternalKind::Html {
        return Err("not_html");
    }
    Ok((real, kind))
}

/// The refusal for a file that did not open, as the window words it. One
/// macOS keeps from this process may still open for the app.
fn not_opened(error: &io::Error) -> &'static str {
    if hide_platform::privacy::kept_from_this_program(error) {
        return "outside_file_no_window";
    }
    match error.kind() {
        io::ErrorKind::NotFound => "file_missing",
        // A folder, a pipe or a device.
        io::ErrorKind::InvalidInput => "unsupported_kind",
        _ => "file_unavailable",
    }
}

fn read_held(held: &Held, file: Option<&str>, limit: u64) -> Result<OutsideBytes, Unread> {
    let opened = match file {
        None => open_physical(&held.real),
        Some(file) => open_physical(&folder_file(held, file)?),
    }
    .map_err(unread)?;
    let asked = limit.max(HEAD_BYTES as u64);
    let mut bytes = Vec::new();
    (&opened)
        .take(asked)
        .read_to_end(&mut bytes)
        .map_err(unread)?;
    // A read that reached the end has the whole file, whatever its size was
    // a moment earlier.
    let total = match bytes.len() as u64 {
        read if read < asked => read,
        read => opened.metadata().map_err(unread)?.len().max(read),
    };
    // It opens in the viewer it was granted in, or not at all.
    let head = &bytes[..bytes.len().min(HEAD_BYTES)];
    let source = held.kind != ExternalKind::Html;
    if file.is_none() && viewer_of(&held.real, head, total, source) != Some(held.kind) {
        return Err(Unread::Because("changed"));
    }
    bytes.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    Ok(OutsideBytes { bytes, total })
}

/// The physical path of `file`, which an HTML page names in its folder or
/// below, links resolved: a link that leads out of the folder is refused.
fn folder_file(held: &Held, file: &str) -> Result<PathBuf, Unread> {
    const OUTSIDE: Unread = Unread::Because("outside_folder");
    let folder = held.real.parent().ok_or(OUTSIDE)?;
    let named = RelPath::parse(file).map_err(|_| OUTSIDE)?;
    if held.kind != ExternalKind::Html || named.is_root() {
        return Err(OUTSIDE);
    }
    let named = named.to_native().map_err(|_| OUTSIDE)?;
    let real = canonical(folder.join(named)).map_err(unread)?;
    if hide_platform::path::strip_prefix(folder, &real).is_err() {
        return Err(OUTSIDE);
    }
    Ok(real)
}

fn unread(error: io::Error) -> Unread {
    if hide_platform::privacy::kept_from_this_program(&error) {
        return Unread::NotAllowed;
    }
    if is_link_refusal(&error) {
        return Unread::Because("not_physical");
    }
    Unread::Because(match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => "missing",
        io::ErrorKind::InvalidInput => "not_a_file",
        _ => "read_failed",
    })
}

/// The viewer a file opens in, by its name, its first bytes `head` and its
/// size, or none: a program, an installer, audio, one too large or another
/// binary. `source` asks for an HTML file's text. The window's rule
/// (`externalRoute`), in its order.
fn viewer_of(real: &Path, head: &[u8], total: u64, source: bool) -> Option<ExternalKind> {
    let extension = real
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let is = |list: &[String]| list.contains(&extension);
    if is(&KINDS.installer)
        || is(&KINDS.audio)
        || total > KINDS.max_file_bytes
        || crate::server::program_magic(head)
        || head.starts_with(b"MZ")
    {
        None
    } else if hide_platform::path::is_html_file(&real.to_string_lossy()) {
        Some(if source {
            ExternalKind::Text
        } else {
            ExternalKind::Html
        })
    } else if is(&KINDS.image) {
        Some(ExternalKind::Image)
    } else if head.starts_with(b"%PDF-") {
        Some(ExternalKind::Pdf)
    } else if is(&KINDS.video) {
        Some(ExternalKind::Video)
    } else {
        is_text(head, total <= head.len() as u64).then_some(ExternalKind::Text)
    }
}

/// Whether `head` reads as text: no NUL, and UTF-8 but for a character the
/// cut split at its end when the file goes on.
fn is_text(head: &[u8], whole: bool) -> bool {
    !head.contains(&0)
        && std::str::from_utf8(head)
            .map_or_else(|error| !whole && error.error_len().is_none(), |_| true)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    /// What a scripted desktop window answers `/external-read` with: the
    /// bytes and the file's size, or `ExternalFiles.readPart`'s reason.
    enum WindowRead {
        Bytes(&'static [u8], u64),
        Refused(&'static str),
    }

    /// Files a desktop window reads: a window's gateway that answers
    /// `/external-read` by `answer` for each request body.
    fn with_window(answer: fn(&Value) -> WindowRead) -> OutsideFiles {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut raw = Vec::new();
                let mut chunk = [0_u8; 1024];
                let body = loop {
                    let read = stream.read(&mut chunk).unwrap_or(0);
                    raw.extend_from_slice(&chunk[..read]);
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    if let Some((_, body)) = text.split_once("\r\n\r\n")
                        && let Ok(body) = serde_json::from_str::<Value>(body)
                    {
                        break body;
                    }
                    assert_ne!(read, 0, "the request ended before its body");
                };
                let (kind, extra, bytes) = match answer(&body) {
                    WindowRead::Bytes(bytes, total) => (
                        "application/octet-stream",
                        format!("X-Hide-Total: {total}\r\n"),
                        bytes.to_vec(),
                    ),
                    WindowRead::Refused(reason) => (
                        "application/json",
                        String::new(),
                        json!({"failure": reason}).to_string().into_bytes(),
                    ),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(&bytes);
            }
        });
        let windows = BrowserControl::default();
        windows
            .register(crate::browser_control::Registration {
                owner_pid: std::process::id() as i32,
                endpoint,
                token: "t".repeat(40),
            })
            .unwrap();
        OutsideFiles::new(Arc::new(windows))
    }

    fn no_window() -> OutsideFiles {
        OutsideFiles::new(Arc::default())
    }

    /// Holds `path` under the grant of `byte` as an agent's open does, every
    /// place held before staying.
    pub(crate) fn hold(files: &OutsideFiles, byte: char, path: &Path, kind: ExternalKind) {
        let grant = byte.to_string().repeat(32);
        let mut live: HashMap<String, bool> = files
            .held()
            .keys()
            .map(|grant| (grant.clone(), true))
            .collect();
        live.insert(grant.clone(), true);
        files.hold(grant, canonical(path).unwrap(), kind, || live);
    }

    /// The bytes of the grant of `byte` for the View of an agent's open.
    fn read(files: &OutsideFiles, byte: char, file: Option<&str>) -> Result<Vec<u8>, String> {
        files
            .read(&byte.to_string().repeat(32), true, file, 1024)
            .map(|read| read.bytes)
    }

    fn said(reason: &str) -> Result<Vec<u8>, String> {
        Err(reason.to_owned())
    }

    /// The file is read now, each time, up to the limit with its whole size.
    /// With no window open a grant no agent's open holds (a file the operator
    /// clicked) reads nothing, and neither does one whose View closed.
    #[test]
    fn an_agents_file_reads_now_while_its_view_is_open_and_no_other_does() {
        let place = tempfile::tempdir().unwrap();
        let notes = place.path().join("notes.txt");
        std::fs::write(&notes, "first").unwrap();
        let files = no_window();
        hold(&files, 'a', &notes, ExternalKind::Text);
        assert_eq!(read(&files, 'a', None), Ok(b"first".to_vec()));
        std::fs::write(&notes, "second, longer").unwrap();
        let cut = files.read(&"a".repeat(32), true, None, 6).unwrap();
        assert_eq!((cut.bytes.as_slice(), cut.total), (&b"second"[..], 14));
        assert_eq!(read(&files, 'b', None), said("outside_file_no_window"));

        // The operator clicked the same file elsewhere: one grant, and that
        // View is still the window's alone.
        assert_eq!(
            files.read(&"a".repeat(32), false, None, 1024).err(),
            Some("outside_file_no_window".to_owned())
        );

        // A View the window granted that is no agent's open holds nothing.
        files.hold(
            "c".repeat(32),
            canonical(&notes).unwrap(),
            ExternalKind::Text,
            || HashMap::from([("a".repeat(32), true), ("c".repeat(32), false)]),
        );
        assert_eq!(read(&files, 'c', None), said("outside_file_no_window"));
        assert_eq!(read(&files, 'a', None), Ok(b"second, longer".to_vec()));
        assert!(files.forget_closed(|| HashMap::from([("a".repeat(32), true)])));
        assert!(!files.forget_closed(HashMap::new));
        assert_eq!(read(&files, 'a', None), said("outside_file_no_window"));
    }

    /// A file that is gone, or became a folder, a program or another kind
    /// since the agent opened it, says why and gives nothing; put back, it
    /// reads again.
    #[test]
    fn a_file_gone_or_turned_into_something_else_gives_its_reason_and_no_byte() {
        let place = tempfile::tempdir().unwrap();
        let notes = place.path().join("notes.txt");
        std::fs::write(&notes, "words").unwrap();
        let files = no_window();
        hold(&files, 'a', &notes, ExternalKind::Text);
        std::fs::remove_file(&notes).unwrap();
        assert_eq!(read(&files, 'a', None), said("missing"));
        std::fs::create_dir(&notes).unwrap();
        assert_eq!(read(&files, 'a', None), said("not_a_file"));
        std::fs::remove_dir(&notes).unwrap();
        for changed in [&b"\x7fELF\x02\x01"[..], b"%PDF-1.7\n", b"\x01\x00\x02"] {
            std::fs::write(&notes, changed).unwrap();
            assert_eq!(read(&files, 'a', None), said("changed"), "{changed:?}");
        }
        std::fs::write(&notes, "back").unwrap();
        assert_eq!(read(&files, 'a', None), Ok(b"back".to_vec()));
    }

    /// A link swapped in at the file, or at a folder above it, is not
    /// followed: what it leads to is not what the agent opened.
    #[test]
    fn a_link_swapped_in_at_the_file_or_above_it_is_not_followed() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("out");
        let secret = place.path().join("secret");
        for at in [&folder, &secret] {
            std::fs::create_dir(at).unwrap();
        }
        let notes = folder.join("notes.txt");
        std::fs::write(&notes, "words").unwrap();
        std::fs::write(secret.join("notes.txt"), "SECRET=1").unwrap();
        let files = no_window();
        hold(&files, 'a', &notes, ExternalKind::Text);
        let link = |target: &Path, at: &Path| {
            match hide_platform::fs::link::create_link(target, at) {
                Ok(()) => true,
                // Windows makes a link only for an account that may.
                Err(error) if hide_platform::fs::link::needs_privilege(&error) => false,
                Err(error) => panic!("{error}"),
            }
        };
        std::fs::remove_file(&notes).unwrap();
        if !link(&secret.join("notes.txt"), &notes) {
            return;
        }
        assert_eq!(read(&files, 'a', None), said("not_physical"));
        hide_platform::fs::link::remove_link(&notes).unwrap();
        std::fs::remove_dir(&folder).unwrap();
        assert!(link(&secret, &folder));
        assert_eq!(read(&files, 'a', None), said("not_physical"));
    }

    /// An HTML page's own files come from its folder and below, a link
    /// counting as what it leads to; any other file has none beside it.
    #[test]
    fn a_pages_files_come_only_from_its_folder_and_below() {
        let place = tempfile::tempdir().unwrap();
        let site = place.path().join("site");
        std::fs::create_dir_all(site.join("art")).unwrap();
        std::fs::write(site.join("page.html"), "<p>page</p>").unwrap();
        std::fs::write(site.join("art/logo.png"), "png").unwrap();
        std::fs::write(site.join("notes.txt"), "notes").unwrap();
        std::fs::write(place.path().join("secret.css"), "SECRET=1").unwrap();
        let files = no_window();
        hold(&files, 'a', &site.join("page.html"), ExternalKind::Html);
        hold(&files, 'b', &site.join("notes.txt"), ExternalKind::Text);
        assert_eq!(read(&files, 'a', Some("art/logo.png")), Ok(b"png".to_vec()));
        assert_eq!(read(&files, 'a', Some("art/gone.png")), said("missing"));
        let secret = place.path().join("secret.css");
        for escape in [
            "",
            "../secret.css",
            "art/../../secret.css",
            secret.to_str().unwrap(),
        ] {
            assert_eq!(
                read(&files, 'a', Some(escape)),
                said("outside_folder"),
                "{escape}"
            );
        }
        assert_eq!(read(&files, 'b', Some("page.html")), said("outside_folder"));
        match hide_platform::fs::link::create_link(&secret, &site.join("style.css")) {
            Ok(()) => {
                assert_eq!(read(&files, 'a', Some("style.css")), said("outside_folder"));
            }
            Err(error) => assert!(hide_platform::fs::link::needs_privilege(&error), "{error}"),
        }
    }

    /// A file the operator clicked, and one macOS keeps from this process,
    /// the window that granted it reads, whose own judgement is its reason;
    /// with no window, opening the app is what helps.
    #[test]
    fn what_only_the_window_may_read_is_read_by_the_window() {
        let ask = |files: &OutsideFiles, byte: char, unread: Unread| {
            files
                .read_in_window(&byte.to_string().repeat(32), None, 1024, &unread)
                .map(|read| read.bytes)
        };
        let files = with_window(|body| match &body["grant"].as_str().unwrap()[..1] {
            "a" => WindowRead::Bytes(b"words", 5),
            _ => WindowRead::Refused("changed"),
        });
        assert_eq!(ask(&files, 'a', Unread::NotAllowed), Ok(b"words".to_vec()));
        assert_eq!(ask(&files, 'b', Unread::NotAllowed), said("changed"));
        assert_eq!(read(&files, 'a', None), Ok(b"words".to_vec()));
        assert_eq!(read(&files, 'b', None), said("changed"));
        assert_eq!(
            ask(&no_window(), 'a', Unread::NotAllowed),
            said("outside_file_no_window")
        );
    }

    /// While every read that may run waits for a file system that does not
    /// answer, a further one is the window's, or fails with no window, which
    /// opening the app would not help; once one of them ends, reads run here
    /// again.
    #[test]
    fn past_the_reads_that_may_run_the_window_reads_until_one_ends() {
        let place = tempfile::tempdir().unwrap();
        let notes = place.path().join("notes.txt");
        std::fs::write(&notes, "here").unwrap();
        for (files, past) in [
            (
                with_window(|_| WindowRead::Bytes(b"window", 6)),
                Ok(b"window".to_vec()),
            ),
            (no_window(), said("no_answer")),
        ] {
            hold(&files, 'a', &notes, ExternalKind::Text);
            let mut waiting: Vec<_> = (0..MAX_READS)
                .map(|_| Arc::clone(&files.reads).try_acquire_owned().unwrap())
                .collect();
            assert_eq!(read(&files, 'a', None), past);
            waiting.pop();
            assert_eq!(read(&files, 'a', None), Ok(b"here".to_vec()));
        }
    }

    fn case_bytes(case: &Value) -> Vec<u8> {
        let mut bytes = vec![b'a'; case["fill"].as_u64().unwrap_or(0) as usize];
        bytes.extend(
            case["bytes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap()),
        );
        bytes
    }

    /// The window's judgement and this one are one rule: both run the cases
    /// of `contracts/outside-judgement.json`, by the names and the size of
    /// `contracts/outside-kinds.json`.
    #[test]
    fn a_file_is_judged_as_the_window_judges_it() {
        let contract: Value =
            serde_json::from_str(include_str!("../../contracts/outside-judgement.json")).unwrap();
        let cases = contract["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let kind: ExternalKind = serde_json::from_value(case["kind"].clone()).unwrap();
            let bytes = case_bytes(case);
            let viewer = viewer_of(
                Path::new(case["name"].as_str().unwrap()),
                &bytes[..bytes.len().min(HEAD_BYTES)],
                bytes.len() as u64,
                kind != ExternalKind::Html,
            );
            assert_eq!(viewer == Some(kind), case["shown"], "{case}");
        }

        let place = tempfile::tempdir().unwrap();
        let opened = |name: &str, bytes: &[u8], page: bool| {
            let file = place.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            match judge_first(&file, page) {
                Ok((real, kind)) => {
                    assert_eq!(real, canonical(&file).unwrap());
                    serde_json::to_value(kind).unwrap()
                }
                Err(refused) => refused.into(),
            }
        };
        let opens = contract["opens"].as_array().unwrap();
        assert!(!opens.is_empty());
        for case in opens {
            let page = case["page"].as_bool().unwrap_or(false);
            assert_eq!(
                opened(case["name"].as_str().unwrap(), &case_bytes(case), page),
                case["answer"],
                "{case}"
            );
        }
        let table: Value =
            serde_json::from_str(include_str!("../../contracts/outside-kinds.json")).unwrap();
        assert_eq!(table["html"], json!(hide_platform::path::HTML_EXTENSIONS));
        let text: Vec<String> =
            serde_json::from_value(contract["text_extensions"].clone()).unwrap();
        for (listed, answer) in [
            (&text, "text"),
            (&KINDS.image, "image"),
            (&KINDS.video, "video"),
            (&KINDS.audio, "unsupported_kind"),
            (&KINDS.installer, "unsupported_kind"),
        ] {
            assert!(!listed.is_empty());
            for extension in listed {
                assert_eq!(
                    opened(&format!("table.{extension}"), b"words", false),
                    answer
                );
            }
        }
        let long = Path::new("long.txt");
        let most = KINDS.max_file_bytes;
        assert!(viewer_of(long, b"words", most, true).is_some());
        assert!(viewer_of(long, b"words", most + 1, true).is_none());
    }

    fn granted(files: &Arc<OutsideFiles>, path: &Path, page: bool) -> Result<Granted, NotGranted> {
        files.grant(&hide_platform::path::to_wire(path).unwrap(), page, || false)
    }

    /// With no window open hided grants the file itself: the same file has
    /// one grant in one viewer, a page and its source two, and the agent's
    /// View reads by it at once. The place outlives the open only while a
    /// View stands on it, and is handed to a window that comes meanwhile.
    #[test]
    fn hided_grants_a_file_once_and_holds_it_while_its_view_is_open() {
        let place = tempfile::tempdir().unwrap();
        let page = place.path().join("page.html");
        std::fs::write(&page, "<p>page</p>").unwrap();
        let files = Arc::new(no_window());
        let shown = granted(&files, &page, true).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(
            (shown.name.as_str(), shown.kind, shown.grant.len()),
            ("page.html", ExternalKind::Html, 32)
        );
        let again = granted(&files, &page, true).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(again.grant, shown.grant);
        let source = granted(&files, &page, false).unwrap_or_else(|why| panic!("{why:?}"));
        assert_ne!(source.grant, shown.grant);
        assert_eq!(source.kind, ExternalKind::Text);
        let bytes = |grant: &str| files.read(grant, true, None, 1024).map(|read| read.bytes);
        assert_eq!(bytes(&shown.grant), Ok(b"<p>page</p>".to_vec()));

        // While an open is under way its place stays though the core names no
        // View of it yet, and a window that attaches is told of it.
        assert!(files.forget_closed(HashMap::new));
        let real = hide_platform::path::to_wire(&canonical(&page).unwrap()).unwrap();
        let handed = files.places();
        assert_eq!(handed.len(), 2);
        for file in &handed {
            assert_eq!(file["path"], real);
        }

        // A plain shell's View keeps the place for the window to take over,
        // though nothing but an agent's View reads by it.
        let live = HashMap::from([(shown.grant.clone(), false)]);
        let grant = shown.grant.clone();
        drop((again, source));
        shown.opening.placed();
        assert!(files.forget_closed(|| live));
        assert_eq!(files.grants(), std::slice::from_ref(&grant));
        assert_eq!(
            files.read(&grant, false, None, 1024).err().as_deref(),
            Some("outside_file_no_window")
        );
        assert!(!files.forget_closed(HashMap::new));
        assert!(files.places().is_empty());
    }

    /// with-hide/hide#4290: the core is asked for the open Views, places one
    /// more, and only then does its older answer arrive. The View that opened
    /// meanwhile keeps its file, and opening it again is the same grant.
    #[test]
    fn an_answer_from_before_a_view_opened_leaves_it_its_file() {
        let place = tempfile::tempdir().unwrap();
        let page = place.path().join("page.html");
        std::fs::write(&page, "<p>page</p>").unwrap();
        let files = Arc::new(no_window());
        let shown = granted(&files, &page, true).unwrap_or_else(|why| panic!("{why:?}"));
        let (grant, opening) = (shown.grant, shown.opening);
        let (done, placed) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            assert!(files.forget_closed(|| {
                scope.spawn(move || {
                    opening.placed();
                    done.send(()).unwrap();
                });
                // Over at once where nothing holds it back; held back, it
                // ends once this answer was applied.
                let _ = placed.recv_timeout(Duration::from_millis(200));
                HashMap::new()
            }));
        });
        assert_eq!(files.grants(), std::slice::from_ref(&grant));
        let again = granted(&files, &page, true).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(again.grant, grant);
    }

    /// What hided does not grant: a path that is not there or that the
    /// window would refuse, and any file once a window came to grant it.
    #[test]
    fn hided_refuses_what_the_window_would_and_leaves_a_file_to_a_window_that_came() {
        let place = tempfile::tempdir().unwrap();
        let notes = place.path().join("notes.txt");
        std::fs::write(&notes, "words").unwrap();
        let files = Arc::new(no_window());
        let refused = |path: &Path, page: bool| granted(&files, path, page).err();
        assert_eq!(
            refused(&place.path().join("gone.txt"), false),
            Some(NotGranted::Because("file_missing"))
        );
        assert_eq!(
            refused(place.path(), false),
            Some(NotGranted::Because("unsupported_kind"))
        );
        assert_eq!(refused(&notes, true), Some(NotGranted::Because("not_html")));
        assert_eq!(
            files.grant("notes.txt", false, || false).err(),
            Some(NotGranted::Because("invalid_path"))
        );
        let path = hide_platform::path::to_wire(&notes).unwrap();
        assert_eq!(
            files.grant(&path, false, || true).err(),
            Some(NotGranted::WindowCame)
        );
        assert!(files.places().is_empty());
    }

    /// Past the places held at once, the one granted longest ago is
    /// forgotten once the new one opened, never one being opened and never
    /// for an open the core refused; only when every place is being opened is
    /// one more refused.
    #[test]
    fn past_the_cap_the_place_granted_longest_ago_is_forgotten() {
        let place = tempfile::tempdir().unwrap();
        let files = Arc::new(no_window());
        for n in 0..MAX_PLACES {
            files.held().insert(
                format!("{n:032x}"),
                Held {
                    real: place.path().join(format!("{n}.txt")),
                    kind: ExternalKind::Text,
                    at: 1000 - n as u64,
                    here: true,
                    opening: 0,
                    placed: true,
                },
            );
        }
        let oldest = |n: usize| format!("{:032x}", MAX_PLACES - n);
        files.held().get_mut(&oldest(1)).unwrap().opening = 1;
        let notes = place.path().join("notes.txt");
        std::fs::write(&notes, "words").unwrap();
        let open = || granted(&files, &notes, false).unwrap_or_else(|why| panic!("{why:?}"));

        drop(open().opening);
        assert_eq!(files.grants().len(), MAX_PLACES);
        assert!(files.grants().contains(&oldest(2)), "a refused open");

        assert_eq!(open().opening.placed(), [oldest(2)]);
        assert_eq!(files.grants().len(), MAX_PLACES);
        assert!(files.grants().contains(&oldest(1)), "being opened");
        assert_eq!(open().opening.placed(), Vec::<String>::new());

        for held in files.held().values_mut() {
            held.opening = 1;
        }
        let other = place.path().join("other.txt");
        std::fs::write(&other, "words").unwrap();
        assert_eq!(
            granted(&files, &other, false).err(),
            Some(NotGranted::Because("outside_files_full"))
        );
    }

    /// A file a window granted for an agent, opened again with none: its
    /// place outlives the agent's View for the shell's that stands on it.
    #[test]
    fn a_windows_grant_opened_again_here_is_held_for_any_view_on_it() {
        let place = tempfile::tempdir().unwrap();
        let notes = place.path().join("notes.txt");
        std::fs::write(&notes, "words").unwrap();
        let files = Arc::new(no_window());
        hold(&files, 'a', &notes, ExternalKind::Text);
        let again = granted(&files, &notes, false).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(again.grant, "a".repeat(32));
        again.opening.placed();
        assert!(files.forget_closed(|| HashMap::from([("a".repeat(32), false)])));
    }
}
