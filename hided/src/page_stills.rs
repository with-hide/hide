//! The pictures of the pages mission nodes' workers opened (mission-136):
//! taken when the core asks, kept in the page stills folder
//! (`hide_kit::layout::page_stills_dir`), and read by name.
//!
//! The core decides which page is pictured and which pictures stay
//! (`hide-core/src/runtime/mission_stills.rs`); this module owns the files.
//! Its worker wakes on the core's announcements and, in this order:
//! 1. when the names the node links keep moved, deletes every file in the
//!    folder no link keeps (a picture replaced or dropped at a cap, one of a
//!    mission removed or shelved, one written before a crash that no link
//!    took), and so never a picture this round writes;
//! 2. takes each picture asked through the one still path, the window that
//!    draws the page (`BrowserControl::display_still`, as the phone's page
//!    shot does), writes it under a new random name, and hands the name to
//!    the core, which the link keeps; a picture the core refuses (its link
//!    gone meanwhile) is deleted at once.
//!
//! A page whose window cannot picture it (no desktop window here, the page
//! not drawn or unloaded) keeps the picture it had, or none; the reason goes
//! to one `page_still.not_taken` diagnostic, and nothing reaches the screen,
//! whose row then draws the page's name.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hide_core::StillAsk;
use hide_core::workspace_control::{Query, checkout_caller_id};
use hide_platform::fs::{Access, atomic, private};
use serde_json::json;
use tokio::sync::broadcast;

use crate::boundary::Refusal;
use crate::browser_control::BrowserControl;
use crate::core::CoreHandle;
use crate::ending::Ending;

/// The largest picture kept. The window answers at most 1.5 MP at JPEG
/// quality 70 (`STILL_PIXELS`, `STILL_QUALITY` in `desktop/src/main/browser.ts`),
/// about 100 to 300 KB for a page; one past this is not kept.
pub const STILL_BYTES: u64 = 1024 * 1024;

/// How long one picture may take, from the view list to the window's last
/// byte; the window's own capture ends sooner (`STILL_WAIT_MS`), and the
/// browser control's request within 8 s.
const DEADLINE: Duration = Duration::from_secs(20);

/// The key of the checkout caller the worker's view list runs as.
const CALLER_KEY: &str = "stills";

/// The page stills folder and the files in it.
pub struct PageStills {
    dir: PathBuf,
}

impl PageStills {
    pub fn new(state_dir: &Path) -> Self {
        Self {
            dir: hide_kit::layout::page_stills_dir(state_dir),
        }
    }

    /// Kept picture `name`, opened for a `file_bytes` read, with its size; a
    /// name that is not a picture's is refused before any path is made of
    /// it, so a read never leaves the folder.
    pub fn open(&self, name: &str) -> Result<(PathBuf, std::fs::File, u64), Refusal> {
        let path = self.path(name).ok_or(Refusal::NotFound)?;
        match hide_platform::fs::open_regular(&path)
            .and_then(|file| Ok((file.metadata()?.len(), file)))
        {
            Ok((bytes, file)) => Ok((path, file, bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(Refusal::NotFound),
            Err(_) => Err(Refusal::NotAFile),
        }
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        hide_core::valid_still_name(name).then(|| self.dir.join(format!("{name}.jpg")))
    }

    /// Writes `jpeg` whole under a new name, which it returns.
    fn write(&self, jpeg: &[u8]) -> std::io::Result<String> {
        let mut bytes = [0u8; 16];
        getrandom::getrandom(&mut bytes)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let name = hex::encode(bytes);
        private::create_dir_all(&self.dir)?;
        let path = self
            .path(&name)
            .ok_or_else(|| std::io::Error::other("still name"))?;
        atomic::write_file(&path, jpeg, Access::Private)?;
        Ok(name)
    }

    /// Deletes picture `name`; false when it could not, so it is left in
    /// the folder for the next sweep.
    fn remove(&self, name: &str) -> bool {
        let Some(path) = self.path(name) else {
            return true;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
            Err(error) => {
                hide_core::diagnostic!(json!({
                    "component": "page_stills", "kind": "page_still.remove_failed",
                    "reason": error.kind().to_string(),
                }));
                false
            }
        }
    }

    /// Deletes every file in the folder that is not a picture `keep` names:
    /// a picture no link keeps and anything else left there. How many went,
    /// or how many went before it could not finish (the folder could not be
    /// read, or a file not deleted), which the next look sweeps again.
    pub fn sweep(&self, keep: &BTreeSet<String>) -> Result<usize, usize> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => {
                hide_core::diagnostic!(json!({
                    "component": "page_stills", "kind": "page_still.sweep_failed",
                    "reason": error.kind().to_string(),
                }));
                return Err(0);
            }
        };
        let mut gone = 0;
        let mut finished = true;
        for entry in entries {
            let Ok(entry) = entry else {
                finished = false;
                continue;
            };
            let file_name = entry.file_name();
            let kept = file_name
                .to_str()
                .and_then(|name| name.strip_suffix(".jpg"))
                .is_some_and(|name| keep.contains(name));
            if kept {
                continue;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_file() => {}
                Ok(_) => continue,
                Err(_) => {
                    finished = false;
                    continue;
                }
            }
            match std::fs::remove_file(entry.path()) {
                Ok(()) => gone += 1,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    finished = false;
                    hide_core::diagnostic!(json!({
                        "component": "page_stills", "kind": "page_still.remove_failed",
                        "reason": error.kind().to_string(),
                    }));
                }
            }
        }
        if finished { Ok(gone) } else { Err(gone) }
    }
}

/// Starts the worker, which runs until `shutdown`.
pub fn serve(
    stills: Arc<PageStills>,
    core: Arc<CoreHandle>,
    control: Arc<BrowserControl>,
    shutdown: Ending,
) {
    let changes = core.notify.subscribe();
    tokio::spawn(run(stills, core, control, changes, shutdown));
}

async fn run(
    stills: Arc<PageStills>,
    core: Arc<CoreHandle>,
    control: Arc<BrowserControl>,
    mut changes: broadcast::Receiver<()>,
    shutdown: Ending,
) {
    let mut cleanup = Cleanup::default();
    let left = Arc::new(LeftFiles::default());
    loop {
        if left.take() {
            cleanup.left_file(Instant::now());
        }
        let seen = cleanup.seen(Instant::now());
        let reading = Arc::clone(&core);
        let work = match tokio::task::spawn_blocking(move || reading.page_still_work(seen)).await {
            Ok(Ok(work)) => work,
            // The core's owner thread is gone: the daemon is ending.
            Ok(Err(_)) | Err(_) => return,
        };
        if let Some(names) = work.names {
            let folder = Arc::clone(&stills);
            let swept = tokio::task::spawn_blocking(move || folder.sweep(&names))
                .await
                .unwrap_or(Err(0));
            cleanup.swept(work.names_edit, swept.is_ok(), Instant::now());
            let gone = swept.unwrap_or_else(|gone| gone);
            if gone > 0 {
                hide_core::diagnostic!(json!({
                    "component": "page_stills", "kind": "page_still.swept", "files": gone,
                }));
            }
        }
        for ask in work.asks {
            let outcome = tokio::time::timeout(
                DEADLINE,
                take(
                    Arc::clone(&stills),
                    Arc::clone(&core),
                    Arc::clone(&control),
                    Arc::clone(&left),
                    ask.clone(),
                ),
            )
            .await
            .unwrap_or_else(|_| Err("timeout".to_owned()));
            if let Err(reason) = outcome {
                hide_core::diagnostic!(json!({
                    "component": "page_stills", "kind": "page_still.not_taken",
                    "mission": ask.mission, "node": ask.node, "view_id": ask.display_id,
                    "reason": reason,
                }));
            }
        }
        tokio::select! {
            () = shutdown.ended() => return,
            // An owed cleanup is tried again when due, announced or not.
            () = cleanup.due() => continue,
            // A take that outlived its deadline left a file behind.
            () = left.wake.notified() => continue,
            changed = changes.recv() => match changed {
                // What was missed is in the next take, which drains the asks.
                Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
        while changes.try_recv().is_ok() {}
    }
}

/// How long an unfinished cleanup waits before it is tried again, as the
/// missions' writer retries a failed save (`mission_events.rs`,
/// `RETRY_AFTER`). This is a timer on purpose: what makes a sweep fail (a
/// folder it may not read, a file another program holds open on Windows)
/// ends with no event Hide can see. A save, a keep or a start moves the kept
/// names, and the worker sweeps on that announcement at once, as it does for
/// any change of the names; the timer only covers an owed cleanup with no
/// such change, and at most once a period, so a folder that keeps failing
/// never turns announcements into a busy loop.
const CLEANUP_RETRY: Duration = Duration::from_secs(30);

/// The folder's cleanup the worker owes. A sweep that did not finish, or a
/// picture the core refused that could not be deleted, leaves it owed: the
/// worker asks the core for the same kept names again once `CLEANUP_RETRY`
/// has passed, without waiting for them to move, and not before, so a folder
/// that keeps failing costs one try a period however often the core
/// announces.
#[derive(Default)]
struct Cleanup {
    /// The kept names' edit last swept, finished or not.
    edit: Option<u64>,
    /// When an owed cleanup is tried again; none while nothing is owed.
    retry_at: Option<Instant>,
}

impl Cleanup {
    /// The edit to hand the core, which gives the names again when it moved
    /// or when this is none: none before the first sweep and once an owed
    /// cleanup's retry is due.
    fn seen(&self, now: Instant) -> Option<u64> {
        match self.retry_at {
            Some(at) if now >= at => None,
            _ => self.edit,
        }
    }

    fn swept(&mut self, edit: u64, finished: bool, now: Instant) {
        self.edit = Some(edit);
        self.retry_at = (!finished).then(|| now + CLEANUP_RETRY);
    }

    fn left_file(&mut self, now: Instant) {
        self.retry_at.get_or_insert(now + CLEANUP_RETRY);
    }

    /// Until an owed cleanup's retry is due; never while none is owed.
    async fn due(&self) {
        match self.retry_at {
            Some(at) => tokio::time::sleep_until(at.into()).await,
            None => std::future::pending().await,
        }
    }
}

/// The pictures a take wrote, the core refused, and the folder would not
/// let go of. A take's blocking work outlives its deadline, so it reports
/// here, never through its answer, which no one may read any more; the
/// worker takes the mark and owes a sweep.
#[derive(Default)]
struct LeftFiles {
    left: std::sync::atomic::AtomicBool,
    wake: tokio::sync::Notify,
}

impl LeftFiles {
    fn mark(&self) {
        self.left.store(true, std::sync::atomic::Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// Whether a file was left since the last look.
    fn take(&self) -> bool {
        self.left.swap(false, std::sync::atomic::Ordering::SeqCst)
    }
}

/// Takes the picture `ask` names and hands its name to the core.
async fn take(
    stills: Arc<PageStills>,
    core: Arc<CoreHandle>,
    control: Arc<BrowserControl>,
    left: Arc<LeftFiles>,
    ask: StillAsk,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        if !control.has_window() {
            return Err("no_window".to_owned());
        }
        let listed = core
            .workspace_query(
                &ask.device_id,
                &checkout_caller_id(CALLER_KEY, &ask.checkout_path),
                Query::ViewList,
            )
            .map_err(|refusal| refusal.reason.to_owned())?;
        let page = listed
            .views
            .as_deref()
            .and_then(|views| views.iter().find(|shown| shown.view_id == ask.display_id))
            .ok_or_else(|| "display_closed".to_owned())?;
        if page.kind != "browser" {
            return Err("not_a_page".to_owned());
        }
        let jpeg = control
            .display_still(&listed, &ask.display_id, STILL_BYTES, true)
            .map_err(|(reason, _)| reason.to_owned())??;
        if jpeg.len() as u64 > STILL_BYTES {
            return Err("too_large".to_owned());
        }
        let name = stills
            .write(&jpeg)
            .map_err(|error| format!("write_failed: {}", error.kind()))?;
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        let (mission, node, view) = (
            ask.mission.clone(),
            ask.node.clone(),
            ask.display_id.clone(),
        );
        if let Err(reason) = core.keep_page_still(ask, name.clone(), at) {
            if !stills.remove(&name) {
                left.mark();
            }
            return Err(reason);
        }
        hide_core::diagnostic!(json!({
            "component": "page_stills", "kind": "page_still.kept",
            "mission": mission, "node": node, "view_id": view,
        }));
        Ok(())
    })
    .await
    .map_err(|_| "worker_lost".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sweep that cannot finish (here its folder is a file, as a folder
    /// it cannot read) leaves the cleanup owed, so the next look sweeps
    /// again on the same kept names, and that sweep, once it can, deletes
    /// what no link keeps; a picture the core refused that could not be
    /// deleted owes a sweep too.
    #[test]
    fn a_sweep_that_cannot_finish_is_owed_until_one_does_on_the_same_names() {
        let state = tempfile::tempdir().unwrap();
        let stills = PageStills::new(state.path());
        let orphan = stills.write(b"orphan").unwrap();
        let kept = stills.write(b"kept").unwrap();
        let keep = BTreeSet::from([kept.clone()]);
        let folder = hide_kit::layout::page_stills_dir(state.path());
        let aside = state.path().join("aside");
        std::fs::rename(&folder, &aside).unwrap();
        std::fs::write(&folder, b"not a folder").unwrap();
        let mut cleanup = Cleanup::default();
        let now = Instant::now();
        cleanup.swept(1, stills.sweep(&keep).is_ok(), now);
        // Owed, not asked again at once on any announcement, only once due.
        assert_eq!(cleanup.seen(now), Some(1));
        assert_eq!(cleanup.seen(now + CLEANUP_RETRY), None);
        std::fs::remove_file(&folder).unwrap();
        std::fs::rename(&aside, &folder).unwrap();
        let later = now + CLEANUP_RETRY;
        cleanup.swept(1, stills.sweep(&keep).is_ok(), later);
        assert_eq!(cleanup.seen(later + CLEANUP_RETRY), Some(1), "nothing owed");
        assert!(stills.open(&orphan).is_err());
        assert!(stills.open(&kept).is_ok());
        cleanup.left_file(later);
        assert_eq!(cleanup.seen(later), Some(1));
        assert_eq!(cleanup.seen(later + CLEANUP_RETRY), None);
    }

    /// A take whose deadline passed while its blocking work went on still
    /// hands the worker a file it left behind (written, refused by the
    /// core, not deleted): the mark wakes the worker, which owes a sweep.
    #[tokio::test]
    async fn a_file_left_after_its_take_timed_out_still_owes_a_sweep() {
        let left = Arc::new(LeftFiles::default());
        let late = Arc::clone(&left);
        std::thread::spawn(move || late.mark()).join().unwrap();
        left.wake.notified().await;
        assert!(left.take());
        assert!(!left.take(), "taken once");
        let mut cleanup = Cleanup::default();
        let now = Instant::now();
        cleanup.swept(1, true, now);
        cleanup.left_file(now);
        assert_eq!(cleanup.seen(now + CLEANUP_RETRY), None);
    }

    /// A picture written reads back by its name; a name that is not a
    /// picture's, one that climbs out of the folder among them, reads as
    /// not found; and a sweep deletes every file but the kept pictures.
    #[test]
    fn a_kept_picture_reads_by_its_name_and_a_sweep_leaves_only_the_kept() {
        let state = tempfile::tempdir().unwrap();
        let stills = PageStills::new(state.path());
        let first = stills.write(b"one").unwrap();
        let second = stills.write(b"two").unwrap();
        assert!(hide_core::valid_still_name(&first) && first != second);
        let (_, _, size) = stills.open(&first).unwrap();
        assert_eq!(size, 3);
        std::fs::write(state.path().join("secret.json"), b"{}").unwrap();
        for wrong in ["../secret", "../secret.json", "ABC", ""] {
            assert!(
                matches!(stills.open(wrong), Err(Refusal::NotFound)),
                "{wrong}"
            );
        }
        let missing = "0123456789abcdef0123456789abcdef";
        assert!(matches!(stills.open(missing), Err(Refusal::NotFound)));
        let dir = hide_kit::layout::page_stills_dir(state.path());
        std::fs::write(dir.join("left.tmp"), b"x").unwrap();
        assert_eq!(stills.sweep(&BTreeSet::from([second.clone()])), Ok(2));
        assert!(matches!(stills.open(&first), Err(Refusal::NotFound)));
        assert!(stills.open(&second).is_ok());
        assert!(state.path().join("secret.json").exists());
    }

    /// A `file_bytes` read with `still` answers a kept picture's bytes under
    /// the name it was asked by, never the folder's path, and a name that is
    /// not kept with the refusal a screen reads as no picture.
    #[tokio::test]
    async fn a_still_read_answers_by_name_and_refuses_a_name_not_kept() {
        use axum::extract::ws::Message;
        let state = tempfile::tempdir().unwrap();
        let stills = PageStills::new(state.path());
        let name = stills.write(&[0xff, 0xd8, 0xff]).unwrap();
        let read = |path: &str| {
            json!({"kind": "file_bytes", "payload": {
                "request_id": "r1", "path": path, "still": true, "offset": 0, "length": null,
            }})
        };
        let (mut sink, mut frames) = tokio::sync::mpsc::channel::<Message>(4);
        crate::server::send_opened_file_bytes(&mut sink, &read(&name), stills.open(&name))
            .await
            .unwrap();
        let Some(Message::Binary(frame)) = frames.recv().await else {
            panic!("no bytes frame");
        };
        let (header, bytes) = crate::server::split_bytes_frame(&frame).unwrap();
        assert_eq!(header["path"], name.as_str());
        assert_eq!(header["eof"], true);
        assert_eq!(bytes, [0xff, 0xd8, 0xff]);

        let missing = "ffffffffffffffffffffffffffffffff";
        crate::server::send_opened_file_bytes(&mut sink, &read(missing), stills.open(missing))
            .await
            .unwrap();
        let Some(Message::Text(refusal)) = frames.recv().await else {
            panic!("no refusal");
        };
        let refusal: serde_json::Value = serde_json::from_str(&refusal).unwrap();
        assert_eq!(refusal["type"], "path_refused", "{refusal}");
        assert_eq!(refusal["payload"]["path"], missing);
        assert!(!refusal.to_string().contains("page-stills"), "{refusal}");
    }
}
