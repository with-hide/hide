//! The one worker that changes what Hide Bot's bots keep outside the
//! runtime (PRD Hide Bot 2 B25, B28, review round 1): each made bot's
//! Memory and folder, a picture that was replaced, and the steps of a
//! delete. One thread, started when work comes and ended when none waits.
//!
//! A turn reads what its bot wants now, so a request that waited behind
//! another never undoes a newer one, and a change asked while a turn runs
//! queues the bot again for one more turn on the newest state. A delete is
//! steps that each wait for the disk before the next: the bot's mark, then
//! its threads' index line and files, then its Memory, folder and picture,
//! and last its record. A step that fails leaves the mark, and the next
//! start runs the delete again from what is on disk.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::json;

use super::jobs::DeskHandle;
use crate::desk::bots::BotMemory;
use crate::latest_file::Written;
use crate::model::MemoryAction;

/// Pictures waiting to be removed, at most; past it the oldest is left
/// and said in the log, since a picture left among Desk's sent files is
/// one more file, never a lost bot.
const PHOTOS_MAX: usize = 64;
/// The longest a delete step waits for the disk before it stops and
/// leaves the rest to the next start.
const DISK_WAIT: Duration = Duration::from_secs(10);
/// The longest the folder's project is asked for when Memory is turned on.
const PROJECT_WAIT: Duration = Duration::from_secs(5);

/// Bot memory `memory` switched by `action` on Memory's store, which waits
/// out another writer's moment itself; a failure stands on the bot until its
/// next change or the next start asks again.
fn switch_memory(places: &Places, memory: &BotMemory, action: MemoryAction) -> Result<(), String> {
    super::super::project_memory::switch_bot_memory(&places.node, &places.database, memory, action)
}

/// What a bot's turn does, read from the runtime as the turn starts.
pub(super) enum Step {
    /// Nothing to do: the bot is gone, or its store cannot be read.
    Nothing,
    /// Its Memory as the bot wants it now: on, by the project it was turned
    /// on as or, the first time, the one its folder is; off, by that
    /// project, when there is one.
    Memory {
        on: bool,
        folder: PathBuf,
        memory: Option<BotMemory>,
    },
    /// The bot is being deleted.
    Delete,
}

/// What the worker reaches, fixed for the runtime's life.
pub(super) struct Places {
    pub handle: DeskHandle,
    /// Desk's folder, where made bots' folders are.
    pub desk: PathBuf,
    /// Desk's sent files, where a bot's picture is.
    pub files: PathBuf,
    pub database: PathBuf,
    pub node: crate::node::NodeId,
    pub link: Arc<dyn crate::node_access::NodeLink>,
}

#[derive(Default)]
struct Queue {
    bots: VecDeque<String>,
    photos: VecDeque<PathBuf>,
    active: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
}

/// The worker's handle, kept by the runtime: it owns the one thread and
/// joins it when the runtime goes.
#[derive(Default)]
pub(super) struct BotFiles {
    places: Option<Arc<Places>>,
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl BotFiles {
    /// Gives the worker what it reaches, once Desk's handle exists.
    pub(super) fn install(&mut self, places: Places) {
        self.places = Some(Arc::new(places));
    }

    pub(super) fn installed(&self) -> bool {
        self.places.is_some()
    }

    /// Bot `bot` needs a turn: queued once, however often it is asked
    /// before the turn starts.
    pub(super) fn want(&self, bot: &str) {
        let mut queue = self.lock();
        if !queue.bots.iter().any(|queued| queued == bot) {
            queue.bots.push_back(bot.to_owned());
        }
        self.start(queue);
    }

    /// A picture the bot no longer shows is removed.
    pub(super) fn drop_photo(&self, path: PathBuf) {
        let mut queue = self.lock();
        queue.photos.push_back(path);
        if queue.photos.len() > PHOTOS_MAX {
            queue.photos.pop_front();
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.bot_photo_left",
                "waiting": PHOTOS_MAX,
            }));
        }
        self.start(queue);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.shared
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&self, mut queue: std::sync::MutexGuard<'_, Queue>) {
        let Some(places) = self.places.clone() else {
            // Before Desk's handle the work waits; `install` comes first in
            // every start, and the start's reconcile queues every bot.
            return;
        };
        if queue.active {
            return;
        }
        let mut worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(finished) = worker.take() {
            let _ = finished.join();
        }
        let shared = Arc::clone(&self.shared);
        match std::thread::Builder::new()
            .name("hide-desk-bot-files".into())
            .spawn(move || work(&shared, &places))
        {
            Ok(handle) => {
                queue.active = true;
                *worker = Some(handle);
            }
            Err(error) => crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.bot_files_failed",
                "error": error.to_string(),
            })),
        }
    }
}

impl Drop for BotFiles {
    fn drop(&mut self) {
        let worker = self
            .worker
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        // The worker holds the runtime only for a step, and the runtime it
        // let go last may be dropped on the worker itself, which then ends
        // on its own.
        if let Some(worker) = worker
            && worker.thread().id() != std::thread::current().id()
        {
            let _ = worker.join();
        }
    }
}

enum Next {
    Bot(String),
    Photo(PathBuf),
}

fn work(shared: &Shared, places: &Places) {
    loop {
        let next = {
            let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
            match (queue.photos.pop_front(), queue.bots.pop_front()) {
                (Some(photo), bot) => {
                    if let Some(bot) = bot {
                        queue.bots.push_front(bot);
                    }
                    Next::Photo(photo)
                }
                (None, Some(bot)) => Next::Bot(bot),
                (None, None) => {
                    queue.active = false;
                    return;
                }
            }
        };
        match next {
            Next::Photo(path) => {
                if let Err(error) = crate::desk::bots::remove_photo(&places.files, &path) {
                    crate::diagnostic!(json!({
                        "component": "desk", "kind": "desk.bot_photo_remove_failed",
                        "error": error,
                    }));
                }
            }
            Next::Bot(bot) => turn(places, &bot),
        }
    }
}

fn turn(places: &Places, bot: &str) {
    let Some(step) = places
        .handle
        .read(|runtime| runtime.desk_bot_files_step(bot))
    else {
        return;
    };
    match step {
        Step::Nothing => {}
        Step::Memory { on, folder, memory } => {
            let switched = switch(places, on, folder, memory);
            places
                .handle
                .apply(|runtime| runtime.desk_bot_memory_switched(bot, switched));
        }
        Step::Delete => {
            if let Err(error) = delete(places, bot) {
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.bot_delete_failed",
                    "bot": bot, "error": error,
                }));
            }
        }
    }
}

/// What a Memory turn did: the project it was turned on as, or why on
/// was refused (a code a window shows) or failed.
pub(super) enum Switched {
    On(BotMemory),
    Off,
    Refused(&'static str),
    Failed(String),
}

fn switch(places: &Places, on: bool, folder: PathBuf, memory: Option<BotMemory>) -> Switched {
    if !on {
        return match memory {
            None => Switched::Off,
            Some(memory) => match switch_memory(places, &memory, MemoryAction::Disable) {
                Ok(()) => Switched::Off,
                Err(error) => Switched::Failed(error),
            },
        };
    }
    let memory = match memory {
        Some(memory) => memory,
        None => match own_project(places, &folder) {
            Ok(memory) => memory,
            Err(code) => return code,
        },
    };
    match switch_memory(places, &memory, MemoryAction::Enable) {
        Ok(()) => Switched::On(memory),
        Err(error) => Switched::Failed(error),
    }
}

/// The project the bot's folder is, made first: only a folder that is its
/// own project keeps the bot's Memory, so a state folder inside another
/// project's repository never turns that project's Memory on, and a delete
/// never reaches it.
fn own_project(places: &Places, folder: &std::path::Path) -> Result<BotMemory, Switched> {
    crate::desk::bots::make_folder(folder).map_err(Switched::Failed)?;
    let identity = crate::memory_hook::project_identity(
        places.link.as_ref(),
        &places.node,
        &hide_platform::path::to_wire_lossy(folder),
        PROJECT_WAIT,
    )
    .map_err(Switched::Failed)?;
    if identity.kind != hide_project::ProjectKind::Folder {
        return Err(Switched::Refused("desk_bot_memory_not_own"));
    }
    Ok(BotMemory {
        id: identity.id,
        root: hide_platform::path::to_wire_lossy(&identity.root),
    })
}

fn wait_all(waits: Vec<Written>) -> Result<(), String> {
    for written in waits {
        written
            .wait(DISK_WAIT)
            .map_err(|error| format!("a write it waited for: {error}"))?;
    }
    Ok(())
}

/// A delete's steps, each after the disk holds the one before.
fn delete(places: &Places, bot: &str) -> Result<(), String> {
    // 1. The mark, with the threads it takes, is on disk.
    let marked = places
        .handle
        .read(|runtime| runtime.desk.threads.bots_written())
        .flatten()
        .ok_or("no store")?;
    wait_all(vec![marked])?;
    // 2. Its threads leave: seats close, one index write, their files.
    let gone = places
        .handle
        .change(|runtime| runtime.desk_bot_drop_threads(bot))
        .flatten()
        .ok_or("its threads could not be let go")?;
    wait_all(gone.waits)?;
    // 3. Its Memory by the project it was turned on as, its folder and its
    // picture.
    if let Some(memory) = &gone.memory {
        switch_memory(places, memory, MemoryAction::Delete)?;
    }
    crate::desk::bots::remove_folder(&places.desk, bot)?;
    if let Some(photo) = &gone.photo {
        crate::desk::bots::remove_photo(&places.files, photo)?;
    }
    // 4. Its record.
    places.handle.apply(|runtime| runtime.desk_bot_deleted(bot));
    Ok(())
}

/// What a delete's second step let go of, and the writes to wait for.
pub(super) struct Dropped {
    pub waits: Vec<Written>,
    pub memory: Option<BotMemory>,
    pub photo: Option<PathBuf>,
}
