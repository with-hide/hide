//! Where the outside files an agent of this machine opened lie, for the
//! screens that are not this machine's desktop window: a phone and another
//! machine's view of this one read them here, whether a window is open or
//! not (docs/browser-displays/file-boundary.md, Outside pages).
//!
//! hided sees an agent's path once, on its way to the window that grants the
//! file (`outside_open.rs`). Once the core has opened the View as that
//! agent's, the grant's file is held here: in this process's memory alone,
//! for as long as such a View is open. It is in no store, no log, no frame
//! and never in the core, which knows the grant. A restart of hided forgets
//! every place, and closes those tabs as before. A file the operator clicked
//! has no place here: it is only the window's to read, while one is open.
//!
//! Every read judges the file again as its first open was
//! (`externalRoute` in `desktop/src/main/externalFiles.ts`, held equal by
//! `contracts/outside-judgement.json`), on the very handle the bytes come
//! from: a link at its path or above it, a folder, a program, another kind
//! or a file gone gives its reason and no byte.
//!
//! macOS may refuse this process a folder it lets the desktop app read
//! (Downloads, Desktop, Documents), or hold the read while it asks. Then the
//! window that granted the file reads it, as it reads a clicked one.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read as _};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hide_core::workspace_control::ExternalKind;
use hide_platform::fs::identity::canonical;
use hide_platform::fs::{is_link_refusal, open_physical};
use hide_platform::path::RelPath;
use serde_json::json;
use tokio::sync::{Notify, Semaphore};

use crate::browser_control::{BrowserControl, OutsideBytes};

/// The largest file a viewer opens, `MAX_EXTERNAL_BYTES` of the window.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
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

/// An outside file as first judged: its physical path, and its viewer.
#[derive(Clone)]
struct Held {
    real: PathBuf,
    kind: ExternalKind,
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

pub struct OutsideFiles {
    windows: Arc<BrowserControl>,
    /// The places, by grant: never more than the Views agents have open,
    /// since each change keeps the core's list of those alone. The window
    /// bounds that list at `MAX_REMEMBERED_FILES`, past which it forgets the
    /// file seen longest ago and the core closes its tab.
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

    /// Keeps where `grant`'s file lies once its View opened, if an agent's
    /// open is what opened it: `live` names the grants of such Views now
    /// (`CoreHandle::agent_outside_grants`), and every other place goes.
    pub fn hold(
        &self,
        grant: String,
        real: PathBuf,
        kind: ExternalKind,
        live: impl FnOnce() -> HashSet<String>,
    ) {
        let _settling = self.settle();
        let live = live();
        let mut held = self.held();
        held.insert(grant, Held { real, kind });
        held.retain(|grant, _| live.contains(grant));
        drop(held);
        self.placed.notify_one();
    }

    /// Forgets every place whose View `live` no longer names, and answers
    /// whether any is left.
    fn forget_closed(&self, live: impl FnOnce() -> HashSet<String>) -> bool {
        let _settling = self.settle();
        if self.held().is_empty() {
            return false;
        }
        let live = live();
        let mut held = self.held();
        held.retain(|grant, _| live.contains(grant));
        !held.is_empty()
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

    /// Reads on a thread of its own, which `READ_WAIT` does not end but
    /// which keeps its place among `MAX_READS` until it does.
    fn read_here(
        &self,
        held: &Held,
        file: Option<&str>,
        limit: u64,
    ) -> Result<OutsideBytes, Unread> {
        let place = Arc::clone(&self.reads)
            .try_acquire_owned()
            .map_err(|_| Unread::NoAnswer)?;
        let (answer, answered) = std::sync::mpsc::sync_channel(1);
        let (held, file) = (held.clone(), file.map(str::to_owned));
        std::thread::Builder::new()
            .name("outside-read".to_owned())
            .spawn(move || {
                let _place = place;
                let _ = answer.send(read_held(&held, file.as_deref(), limit));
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
        any = tokio::task::spawn_blocking(move || {
            files.forget_closed(|| core.agent_outside_grants())
        })
        .await
        .unwrap_or(false);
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
    if file.is_none() && !still_shown(held, &bytes, total) {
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

/// Whether the file, by its first bytes and its size, still opens in the
/// viewer it was granted: what `externalRoute` decides of a path whose name,
/// and so everything the name decides, is the one it was granted by.
fn still_shown(held: &Held, bytes: &[u8], total: u64) -> bool {
    let head = &bytes[..bytes.len().min(HEAD_BYTES)];
    if total > MAX_FILE_BYTES || crate::server::program_magic(head) || head.starts_with(b"MZ") {
        return false;
    }
    let pdf = head.starts_with(b"%PDF-");
    match held.kind {
        ExternalKind::Html | ExternalKind::Image => true,
        ExternalKind::Pdf => pdf,
        ExternalKind::Video => !pdf,
        ExternalKind::Text => {
            hide_platform::path::is_html_file(&held.real.to_string_lossy())
                || (!pdf && is_text(head, total <= head.len() as u64))
        }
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
        let mut live: HashSet<String> = files.held().keys().cloned().collect();
        live.insert(grant.clone());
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

        // An open the core did not take as an agent's holds nothing.
        files.hold(
            "c".repeat(32),
            canonical(&notes).unwrap(),
            ExternalKind::Text,
            || HashSet::from(["a".repeat(32)]),
        );
        assert_eq!(read(&files, 'c', None), said("outside_file_no_window"));
        assert_eq!(read(&files, 'a', None), Ok(b"second, longer".to_vec()));
        assert!(files.forget_closed(|| HashSet::from(["a".repeat(32)])));
        assert!(!files.forget_closed(HashSet::new));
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

    /// The window's judgement and this one are one rule: both read the
    /// cases of `contracts/outside-judgement.json`.
    #[test]
    fn a_file_is_judged_as_the_window_judges_it() {
        let contract: Value =
            serde_json::from_str(include_str!("../../contracts/outside-judgement.json")).unwrap();
        assert_eq!(contract["max_file_bytes"], MAX_FILE_BYTES);
        let cases = contract["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let held = Held {
                real: PathBuf::from(case["name"].as_str().unwrap()),
                kind: serde_json::from_value(case["kind"].clone()).unwrap(),
            };
            let mut bytes = vec![b'a'; case["fill"].as_u64().unwrap_or(0) as usize];
            bytes.extend(
                case["bytes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap()),
            );
            let total = bytes.len() as u64;
            assert_eq!(still_shown(&held, &bytes, total), case["shown"], "{case}");
        }
        let long = Held {
            real: "long.txt".into(),
            kind: ExternalKind::Text,
        };
        assert!(still_shown(&long, b"words", MAX_FILE_BYTES));
        assert!(!still_shown(&long, b"words", MAX_FILE_BYTES + 1));
    }
}
