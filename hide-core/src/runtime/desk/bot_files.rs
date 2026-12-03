//! The workers that change what Hide Bot's bots keep outside the
//! runtime (PRD Hide Bot 2 B25, B28, review round 1): each made bot's
//! Memory and folder, a picture that was replaced, and the steps of a
//! delete. The compatibility copy has its own queue so a disk stall on
//! that file cannot delay another bot's delete. Each queue has one thread,
//! started when work comes and ended when none waits.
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
use std::time::{Duration, Instant};

use serde_json::json;

use super::jobs::DeskHandle;
use crate::desk::bots::{BotMemory, DEFAULT_BOT, FolderRefused};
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
    Memory { on: bool, memory: Option<BotMemory> },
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

/// The runtime owns both queues. The copy queue only takes the default
/// bot, so it holds one running copy and at most one request to go again.
#[derive(Default)]
pub(super) struct BotFiles {
    bot: FileWorker,
    copy: FileWorker,
}

#[derive(Default)]
struct FileWorker {
    places: Option<Arc<Places>>,
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl BotFiles {
    /// Gives the worker what it reaches, once Desk's handle exists.
    pub(super) fn install(&mut self, places: Places) {
        let places = Arc::new(places);
        self.bot.places = Some(places.clone());
        self.copy.places = Some(places);
    }

    pub(super) fn installed(&self) -> bool {
        self.bot.places.is_some()
    }

    /// Whether the worker has nothing left to do and no turn under way.
    #[cfg(test)]
    pub(super) fn idle(&self) -> bool {
        self.bot.idle() && self.copy.idle()
    }

    /// Bot `bot` needs a turn: queued once, however often it is asked
    /// before the turn starts.
    pub(super) fn want(&self, bot: &str) {
        self.bot.want(bot, "hide-desk-bot-files", turn);
    }

    /// The default bot's agent copy has its own worker so a write waiting
    /// for disk never holds up Memory or deletion.
    pub(super) fn want_copy(&self) {
        self.copy
            .want(DEFAULT_BOT, "hide-desk-agent-copy", copy_turn);
    }

    /// A picture the bot no longer shows is removed.
    pub(super) fn drop_photo(&self, path: PathBuf) {
        let mut queue = self.bot.lock();
        queue.photos.push_back(path);
        if queue.photos.len() > PHOTOS_MAX {
            queue.photos.pop_front();
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.bot_photo_left",
                "waiting": PHOTOS_MAX,
            }));
        }
        self.bot.start(queue, "hide-desk-bot-files", turn);
    }
}

impl FileWorker {
    fn want(&self, bot: &str, name: &str, turn: fn(&Places, &str)) {
        let mut queue = self.lock();
        if !queue.bots.iter().any(|queued| queued == bot) {
            queue.bots.push_back(bot.to_owned());
        }
        self.start(queue, name, turn);
    }

    #[cfg(test)]
    fn idle(&self) -> bool {
        let queue = self.lock();
        !queue.active && queue.bots.is_empty() && queue.photos.is_empty()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.shared
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn start(
        &self,
        mut queue: std::sync::MutexGuard<'_, Queue>,
        name: &str,
        turn: fn(&Places, &str),
    ) {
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
            .name(name.into())
            .spawn(move || work(&shared, &places, turn))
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

impl Drop for FileWorker {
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

fn work(shared: &Shared, places: &Places, turn: fn(&Places, &str)) {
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
        Step::Memory { on, memory } => {
            let switched = match memory {
                Some(memory) => switch(places, on, memory),
                None if !on => Switched::Off,
                // The first time on: the project its folder is, kept on the
                // bot and on disk before Memory turns on, so a stop after it
                // leaves the next start the project to switch off or delete.
                None => match identify(places, bot) {
                    Ok(memory) => switch(places, on, memory),
                    Err(switched) => switched,
                },
            };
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

fn copy_turn(places: &Places, bot: &str) {
    if let Err(error) = copy(places) {
        crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.default_agent_copy_failed",
            "bot": bot, "error": error,
        }));
    }
}

/// What a Memory turn did: the project it was turned on as, or why on
/// was refused (a code a window shows) or failed, or that the bot moved on
/// meanwhile, which its next turn reads.
pub(super) enum Switched {
    On(BotMemory),
    Off,
    Refused(&'static str),
    Failed(String),
    Moved,
}

/// Bot memory `memory` turned on or off.
fn switch(places: &Places, on: bool, memory: BotMemory) -> Switched {
    let action = if on {
        MemoryAction::Enable
    } else {
        MemoryAction::Disable
    };
    match switch_memory(places, &memory, action) {
        Ok(()) if on => Switched::On(memory),
        Ok(()) => Switched::Off,
        Err(error) => Switched::Failed(error),
    }
}

/// The project bot `bot`'s folder is, kept on the bot and on disk: only a
/// folder of its own, no link, that is a project by itself keeps the bot's
/// Memory, so a state folder inside another project's repository, or a link
/// to another folder, never turns that project's Memory on, and a delete
/// never reaches it.
fn identify(places: &Places, bot: &str) -> Result<BotMemory, Switched> {
    let real = match crate::desk::bots::memory_folder(&places.desk, bot) {
        Ok(Some(real)) => real,
        Ok(None) | Err(FolderRefused::NotOwn(_)) => {
            return Err(Switched::Refused("desk_bot_memory_not_own"));
        }
        Err(FolderRefused::Failed(error)) => return Err(Switched::Failed(error)),
    };
    let identity = crate::memory_hook::project_identity(
        places.link.as_ref(),
        &places.node,
        &hide_platform::path::to_wire_lossy(&real),
        PROJECT_WAIT,
    )
    .map_err(Switched::Failed)?;
    if identity.kind != hide_project::ProjectKind::Folder || identity.root != real {
        return Err(Switched::Refused("desk_bot_memory_not_own"));
    }
    let memory = BotMemory {
        id: identity.id,
        root: hide_platform::path::to_wire_lossy(&identity.root),
    };
    let kept = places
        .handle
        .change(|runtime| runtime.desk_bot_memory_identified(bot, memory.clone()))
        .flatten()
        .ok_or_else(|| Switched::Failed("its Memory's project could not be kept".to_owned()))?;
    kept.map_err(Switched::Refused)?
        .wait(DISK_WAIT)
        .map_err(|error| Switched::Failed(format!("a write it waited for: {error}")))?;
    // A newer write also ends the wait: Memory turns on only while the bot
    // still wants it, is not being deleted and kept this project.
    let still = places
        .handle
        .read(|runtime| runtime.desk_bot_memory_still(bot, &memory))
        .unwrap_or(false);
    if !still {
        return Err(Switched::Moved);
    }
    Ok(memory)
}

/// Whether `memory` is bot `bot`'s own: the project its own folder is now
/// (`desk::bots::bot_folder`), by its id and folder, so a delete resumed
/// from the disk never reaches another folder's Memory. A folder already
/// gone took its Memory before it went, and one a link lends is no bot's;
/// a folder or project that cannot be read fails the step, which a later
/// start runs again.
fn owned(places: &Places, bot: &str, memory: &BotMemory) -> Result<bool, String> {
    let real = match crate::desk::bots::bot_folder(&places.desk, bot, false) {
        Ok(Some(real)) => real,
        Ok(None) | Err(FolderRefused::NotOwn(_)) => return Ok(false),
        Err(FolderRefused::Failed(error)) => return Err(error),
    };
    let identity = crate::memory_hook::project_identity(
        places.link.as_ref(),
        &places.node,
        &hide_platform::path::to_wire_lossy(&real),
        PROJECT_WAIT,
    )?;
    Ok(identity.id == memory.id
        && hide_platform::path::to_wire_lossy(&identity.root) == memory.root
        && hide_platform::path::to_wire_lossy(&real) == memory.root)
}

/// The default bot's agent copied to `desk.json`: what the copy changes to
/// is kept with the record and on disk first, then the copy is written,
/// then kept as written, so a stop between any two leaves a start that
/// tells this build's write from an older Hide's change
/// (`Runtime::desk_bot_copy_matched`). A failed write leaves it for the
/// next change or start.
fn copy(places: &Places) -> Result<(), String> {
    let Some((agent, kept)) = places
        .handle
        .change(|runtime| (runtime.desk_bot_copy_begin(), false))
        .flatten()
    else {
        return Ok(());
    };
    wait_for_copy(kept, "bots.json")?;
    let Some(written) = places
        .handle
        .change(|runtime| (runtime.desk_bot_copy_write(agent), false))
        .flatten()
    else {
        return Ok(());
    };
    wait_for_copy(written, "desk.json")?;
    places.handle.apply(|runtime| {
        runtime.desk_bot_copy_done(agent);
        false
    });
    Ok(())
}

/// The copy worker alone waits. A deadline reports age but cannot cancel
/// the writer. Only the outcome of this ticket lets the copy turn return.
fn wait_for_copy(written: Written, file: &'static str) -> Result<(), String> {
    let started = Instant::now();
    let mut result = written.wait(DISK_WAIT);
    if result == Err("save_timeout") {
        crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.default_agent_copy_slow",
            "file": file, "elapsed_ms": started.elapsed().as_millis(),
        }));
        while result == Err("save_timeout") {
            result = written.wait(DISK_WAIT);
        }
    }
    result.map_err(|error| format!("{file} it waited for: {error}"))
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
        if owned(places, bot, memory)? {
            switch_memory(places, memory, MemoryAction::Delete)?;
        } else {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.bot_memory_not_own",
                "bot": bot,
            }));
        }
    }
    match crate::desk::bots::remove_folder(&places.desk, bot) {
        Ok(()) => {}
        // Another folder's: left with what it holds, and the delete goes on.
        Err(FolderRefused::NotOwn(reason)) => crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.bot_folder_not_own",
            "bot": bot, "reason": reason,
        })),
        Err(FolderRefused::Failed(error)) => return Err(error),
    }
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
