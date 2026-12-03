//! Hide Bot's bots in the runtime (PRD Hide Bot 2 D-06, D-09, D-15, D-16,
//! D-17, D-36, ADR 0066 Bots): the list the bot store keeps, a bot made,
//! changed and deleted from a window's `desk_thread_call`, its face, and its
//! folder's Memory switched off the lock.
//!
//! A bot owns its threads by name (`ThreadLine::bot`) and nothing else: the
//! seats, the seat line, the conversation cap and the 1,000 threads are
//! every bot's together (B27, D-36). Deleting a bot drops its threads'
//! lines, and the sessions they started are the operator's again by the one
//! rule a thread that left already follows (`Runtime::bot_work_kept`): they
//! keep running in their own tabs and ask the operator (B28).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::super::Runtime;
use crate::desk::bots::{Bot, BotList, BotProject, BotStore, BotsRestored, DEFAULT_BOT};
use crate::model::{
    DESK_BOT_NAME_CHARS, DESK_BOT_PHOTO_BYTES, DESK_BOT_WORDS_BYTES, DESK_BOTS_MAX, DeskAgentState,
    DeskBotDelete, DeskBotEdit, DeskBotProject, DeskBotSaved, DeskBotSnapshot, DeskBotThreads,
    DeskSelection, DeskThreadState, MemoryAction,
};

/// The bots as the runtime holds them.
pub(in crate::runtime) struct Bots {
    store: Option<BotStore>,
    /// Desk's folder (`hide_kit::layout::desk_dir`), where made bots'
    /// folders are; none before the store is installed.
    folder: Option<PathBuf>,
    pub(super) list: BotList,
    /// `bots.json` could not be read: no bot is made, changed or deleted,
    /// and the file is never written over.
    unreadable: Option<String>,
    /// One bot folder's Memory change at a time, each applying what its bot
    /// wants when it runs, so changes asked one after another end on the
    /// last one (engineering principle 11).
    memory_gate: Arc<Mutex<()>>,
}

impl Default for Bots {
    fn default() -> Self {
        Self {
            store: None,
            folder: None,
            list: BotList::of(&crate::desk::Stored::default()),
            unreadable: None,
            memory_gate: Arc::default(),
        }
    }
}

impl Bots {
    pub(super) fn install(&mut self, folder: PathBuf, store: BotStore, restored: BotsRestored) {
        let BotsRestored {
            list,
            unreadable,
            changed,
        } = restored;
        self.list = list;
        self.unreadable = unreadable;
        self.store = Some(store);
        self.folder = Some(folder);
        if changed {
            self.save();
        }
    }

    /// Writes the list, never over a file this build could not read.
    pub(super) fn save(&self) {
        if self.unreadable.is_some() {
            return;
        }
        if let Some(store) = &self.store {
            store.save(self.list.clone());
        }
    }

    /// The bot a thread naming `bot` belongs to ([`BotList::owner`]).
    pub(super) fn owner<'a>(&'a self, bot: Option<&'a str>) -> &'a str {
        self.list.owner(bot)
    }

    /// The bot a post to `bot` goes to: a live one, none being the default.
    pub(super) fn live(&self, bot: Option<&str>) -> Result<&Bot, &'static str> {
        self.list
            .get(bot.unwrap_or(DEFAULT_BOT))
            .filter(|bot| !bot.deleting)
            .ok_or("desk_bot_unknown")
    }
}

/// A trimmed name within [`DESK_BOT_NAME_CHARS`], or why not (B4).
fn bot_name(name: &str) -> Result<String, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("desk_bot_name_empty");
    }
    if name.chars().count() > DESK_BOT_NAME_CHARS || name.chars().any(char::is_control) {
        return Err("desk_bot_name_long");
    }
    Ok(name.to_owned())
}

impl Runtime {
    /// What a turn of thread `thread` takes from its bot (D-09, D-15,
    /// D-17): the folder its session opens in (none for the default bot,
    /// which keeps Desk's own), what a new session is told, and where its
    /// Memory is read while it is on. A default project that is gone from
    /// the catalog is not told (B9).
    pub(super) fn desk_bot_seat(&self, thread: u64) -> super::seat::SeatBot {
        let named = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.bot.as_deref());
        let Some(bot) = self.desk.bots.list.get(self.desk.bots.owner(named)) else {
            return super::seat::SeatBot::default();
        };
        let folder = self.desk_bot_dir(&bot.id);
        let project = bot.project.as_ref().and_then(|project| {
            self.catalog_workspaces()
                .find(|workspace| workspace.id == project.id)
                .map(|workspace| hide_desk::BriefProject {
                    name: workspace.label.clone(),
                    path: workspace.path.clone(),
                })
        });
        let brief = hide_desk::BotBrief {
            name: (!bot.is_default()).then(|| bot.name.clone()),
            words: bot.words.clone(),
            project,
            memory: None,
        };
        let memory =
            bot.memory
                .then(|| folder.clone())
                .flatten()
                .map(|folder| super::seat::SeatMemory {
                    database: self.memory_database_path(),
                    node: self.node.clone(),
                    folder,
                });
        super::seat::SeatBot {
            work: folder.filter(|_| !bot.is_default()),
            brief,
            memory,
        }
    }

    /// Which kind of bot a line naming `bot` is of, as the usage
    /// statistics say it (D-48).
    pub(super) fn desk_bot_kind(&self, bot: Option<&str>) -> crate::product_analytics::DeskBotKind {
        if self.desk.bots.owner(bot) == DEFAULT_BOT {
            crate::product_analytics::DeskBotKind::Hide
        } else {
            crate::product_analytics::DeskBotKind::Made
        }
    }

    /// Thread `thread` was started by a post from `surface`: counted once,
    /// as the post made it (D-48).
    pub(super) fn desk_count_thread(
        &self,
        thread: u64,
        surface: crate::product_analytics::ActiveSurface,
    ) {
        let Some(line) = self.desk.threads.line(thread) else {
            return;
        };
        if let Some(sink) = &self.product_analytics {
            sink.capture(crate::product_analytics::Event::DeskThreadStarted {
                bot: self.desk_bot_kind(line.bot.as_deref()),
                surface,
            });
        }
    }

    /// A bot made (B4): its name, then each field the window set, the rest
    /// starting from the default bot's agent; refused, with nothing made,
    /// for an empty or long name, past [`DESK_BOTS_MAX`], or a field that
    /// does not hold.
    pub(super) fn desk_bot_create(
        &mut self,
        edit: DeskBotEdit,
    ) -> Result<DeskBotSaved, &'static str> {
        if self.desk.bots.unreadable.is_some() {
            return Err("desk_bots_unreadable");
        }
        if edit.id.is_some() {
            return Err("invalid_request");
        }
        let name = bot_name(edit.name.as_deref().unwrap_or_default())?;
        if self.desk.bots.list.live().count() >= DESK_BOTS_MAX {
            return Err("desk_bots_full");
        }
        let mut bot = Bot {
            id: String::new(),
            name,
            look: None,
            photo: None,
            agent: self.desk_bot_own(DEFAULT_BOT).agent,
            model: None,
            effort: None,
            selection: DeskSelection::default(),
            project: None,
            words: String::new(),
            memory: false,
            at_ms: crate::links::now_ms(),
            deleting: false,
        };
        self.desk_bot_apply(&mut bot, &edit)?;
        let list = &mut self.desk.bots.list;
        bot.id = format!("b{}", list.next_id);
        list.next_id += 1;
        bot.selection = bot.own_selection();
        if list.first_thread.is_none() {
            list.first_thread = Some(self.desk.threads.next_number());
        }
        let id = bot.id.clone();
        let agent = bot.agent;
        let memory = bot.memory;
        list.bots.push(bot);
        let bots = list.live().count();
        self.desk.bots.save();
        if memory {
            self.desk_bot_memory_sync(&id);
        }
        if let Some(sink) = &self.product_analytics {
            sink.capture(crate::product_analytics::Event::DeskBotCreated {
                agent: agent.and_then(|agent| hide_session::Agent::from_kind(agent.as_str())),
                bots: crate::product_analytics::BotCount::of(bots),
            });
        }
        crate::diagnostic!(json!({"component": "desk", "kind": "desk.bot_created", "bot": id}));
        self.compose_desk();
        Ok(DeskBotSaved { bot: id })
    }

    /// A bot's settings changed (B8, B9, B25, B26, B29): only the fields
    /// the window names; the default bot is renamed like any other.
    pub(super) fn desk_bot_edit(
        &mut self,
        edit: DeskBotEdit,
    ) -> Result<DeskBotSaved, &'static str> {
        if self.desk.bots.unreadable.is_some() {
            return Err("desk_bots_unreadable");
        }
        let id = edit.id.clone().ok_or("invalid_request")?;
        let mut bot = self
            .desk
            .bots
            .list
            .get(&id)
            .filter(|bot| !bot.deleting)
            .cloned()
            .ok_or("desk_bot_unknown")?;
        // The default bot's agent is `desk.json`'s default agent, which an
        // older Hide reads too; it is set there, never in `bots.json`.
        if bot.is_default() {
            bot.agent = self.desk_bot_own(&id).agent;
        }
        let before = bot.clone();
        if let Some(name) = &edit.name {
            bot.name = bot_name(name)?;
        }
        self.desk_bot_apply(&mut bot, &edit)?;
        if bot == before {
            return Ok(DeskBotSaved { bot: id });
        }
        let own =
            (bot.agent, &bot.model, &bot.effort) != (before.agent, &before.model, &before.effort);
        if bot.is_default() {
            if bot.agent != before.agent {
                self.desk.stored.settings.default_agent = bot.agent;
                self.save_desk();
            }
            bot.agent = None;
        }
        let memory = bot.memory != before.memory;
        let dropped = before
            .photo
            .clone()
            .filter(|photo| bot.photo.as_ref() != Some(photo));
        if let Some(kept) = self.desk.bots.list.get_mut(&id) {
            *kept = bot;
        }
        self.desk.bots.save();
        // A new agent, model or effort is the box's next pick too (D-10).
        if own {
            self.desk_selection_reset(&id);
        }
        if memory {
            self.desk_bot_memory_sync(&id);
        }
        if let Some(photo) = dropped {
            remove_off_lock(PathBuf::from(photo.path));
        }
        self.compose_desk();
        Ok(DeskBotSaved { bot: id })
    }

    /// The fields of `edit` but its name and id, set on `bot`, each checked
    /// before any is set.
    fn desk_bot_apply(&self, bot: &mut Bot, edit: &DeskBotEdit) -> Result<(), &'static str> {
        if let Some(Some(agent)) = edit.agent
            && self.desk_agent_state(agent) == DeskAgentState::Off
        {
            return Err("agent_not_offered");
        }
        if edit
            .words
            .as_ref()
            .is_some_and(|words| words.len() > DESK_BOT_WORDS_BYTES)
        {
            return Err("desk_bot_words_long");
        }
        let project = match &edit.project {
            Some(Some(id)) => Some(Some(self.desk_bot_project(id)?)),
            Some(None) => Some(None),
            None => None,
        };
        if let Some(photo) = &edit.photo_file {
            if photo.bytes > DESK_BOT_PHOTO_BYTES {
                return Err("desk_bot_photo_size");
            }
            if !hide_node_link::attachments::picture_name(&photo.name) {
                return Err("desk_bot_photo_type");
            }
        } else if edit.photo.is_some() {
            // A staged picture hided did not commit never reaches here.
            return Err("attachments");
        }
        if let Some(agent) = edit.agent {
            bot.agent = agent;
            // A model or effort of another agent does not carry over.
            if edit.model.is_none() {
                bot.model = None;
            }
            if edit.effort.is_none() {
                bot.effort = None;
            }
        }
        if let Some(model) = &edit.model {
            bot.model.clone_from(model);
        }
        if let Some(effort) = &edit.effort {
            bot.effort.clone_from(effort);
        }
        if let Some(look) = edit.look {
            bot.look = look;
            bot.photo = None;
        }
        if let Some(photo) = &edit.photo_file {
            bot.photo = Some(photo.clone());
        }
        if let Some(project) = project {
            bot.project = project;
        }
        if let Some(words) = &edit.words {
            bot.words = words.trim().to_owned();
        }
        if let Some(memory) = edit.memory {
            bot.memory = memory;
        }
        Ok(())
    }

    /// The registered Project `id` names, as a bot's default project: a
    /// Project of this machine, since a bot runs here (D-08).
    fn desk_bot_project(&self, id: &str) -> Result<BotProject, &'static str> {
        let node = self.node.as_str();
        self.catalog_workspaces()
            .find(|workspace| workspace.id == id && workspace.device_id == node)
            .map(|workspace| BotProject {
                id: workspace.id.clone(),
                name: workspace.label.clone(),
                path: workspace.path.clone(),
            })
            .ok_or("desk_bot_project_unknown")
    }

    /// A bot deleted for good (B28, B29): it leaves every list at once, its
    /// threads leave with their seats and files, and its Memory and folder
    /// go off the lock, after which its record goes. The record is kept as
    /// `deleting` until then, so a start that finds it finishes the delete.
    pub(super) fn desk_bot_delete(&mut self, delete: DeskBotDelete) -> Result<Value, &'static str> {
        if self.desk.bots.unreadable.is_some() {
            return Err("desk_bots_unreadable");
        }
        let bot = self
            .desk
            .bots
            .list
            .get_mut(&delete.id)
            .filter(|bot| !bot.deleting)
            .ok_or("desk_bot_unknown")?;
        if bot.is_default() {
            return Err("desk_bot_default");
        }
        bot.deleting = true;
        self.desk.bots.save();
        crate::diagnostic!(
            json!({"component": "desk", "kind": "desk.bot_deleting", "bot": delete.id})
        );
        self.desk_bot_finish_delete(&delete.id);
        self.desk_changed();
        Ok(json!({"bot": delete.id}))
    }

    /// The rest of a delete, which a start that finds a bot `deleting`
    /// runs again: each step converges, so a stop between any two of them
    /// loses no other bot's thread and leaves nothing of this one.
    pub(super) fn desk_bot_finish_delete(&mut self, id: &str) {
        let numbers: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.bot.as_deref() == Some(id))
            .map(|line| line.number)
            .collect();
        // A turn under way stops and its seat closes, as Labs off closes it.
        let seats: Vec<(usize, bool)> = self
            .desk
            .seats
            .iter()
            .filter(|(_, held)| held.thread.is_some_and(|thread| numbers.contains(&thread)))
            .map(|(seat, held)| (seat, held.turn.is_some()))
            .collect();
        for (seat, turn) in seats {
            if turn {
                self.order(super::Order::Seat(seat, super::SeatOrder::Cancel));
            }
            self.desk_seat_close(seat, super::seats::Close::BotDeleted);
        }
        for number in &numbers {
            self.desk.cleared.remove(number);
        }
        self.desk.threads.remove_all(&numbers);
        crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.bot_threads_deleted",
            "bot": id, "threads": numbers.len(),
        }));
        // The lines left: the sessions they started are the operator's from
        // the next read of the rows on.
        if !self.hide_started.bot_work.is_empty() {
            self.refresh_agent_lineage();
        }
        let Some(bot) = self.desk.bots.list.get(id) else {
            return;
        };
        let photo = bot.photo.as_ref().map(|photo| PathBuf::from(&photo.path));
        let id = id.to_owned();
        let (Some(job), Some(handle)) = (self.desk_bot_folder_job(&id), self.desk.handle.clone())
        else {
            // No folder and no worker (a runtime without Desk's store): the
            // bot has nothing on disk but its record.
            self.desk_bot_deleted(&id, Ok(()));
            return;
        };
        let folder = job.folder.clone();
        let named = id.clone();
        let started = std::thread::Builder::new()
            .name("hide-desk-bot-delete".into())
            .spawn(move || {
                let gone = job.run(MemoryAction::Delete).and_then(|()| {
                    if let Some(photo) = &photo
                        && let Err(error) = std::fs::remove_file(photo)
                        && error.kind() != std::io::ErrorKind::NotFound
                    {
                        return Err(format!("its photo could not be removed: {error}"));
                    }
                    match std::fs::remove_dir_all(&folder) {
                        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                            Err(format!("its folder could not be removed: {error}"))
                        }
                        _ => Ok(()),
                    }
                });
                handle.apply(move |runtime| runtime.desk_bot_deleted(&id, gone));
            });
        if let Err(error) = started {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.bot_delete_failed",
                "bot": named, "error": error.to_string(),
            }));
        }
    }

    /// A delete's Memory and folder are gone: its record goes. One that
    /// failed keeps the record `deleting`, out of every list, and the next
    /// start tries again.
    fn desk_bot_deleted(&mut self, id: &str, gone: Result<(), String>) -> bool {
        if let Err(error) = gone {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.bot_delete_failed",
                "bot": id, "error": error,
            }));
            return false;
        }
        let list = &mut self.desk.bots.list;
        let before = list.bots.len();
        list.bots.retain(|bot| !(bot.id == id && bot.deleting));
        if list.bots.len() == before {
            return false;
        }
        self.desk.bots.save();
        crate::diagnostic!(json!({"component": "desk", "kind": "desk.bot_deleted", "bot": id}));
        false
    }

    /// Every delete a stop cut short, finished at the start (B28).
    pub(super) fn desk_bots_finish_deletes(&mut self) {
        let deleting: Vec<String> = self
            .desk
            .bots
            .list
            .bots
            .iter()
            .filter(|bot| bot.deleting)
            .map(|bot| bot.id.clone())
            .collect();
        for id in deleting {
            self.desk_bot_finish_delete(&id);
        }
    }

    /// The folder bot `id`'s threads run in ([`crate::desk::bots::bot_dir`]);
    /// none before Desk's store is installed.
    pub(super) fn desk_bot_dir(&self, id: &str) -> Option<PathBuf> {
        let desk = self.desk.bots.folder.as_deref()?;
        Some(crate::desk::bots::bot_dir(desk, id))
    }

    /// Whether this machine's `path` is Desk's folder or inside it, where
    /// every bot's folder is (B31).
    pub(in crate::runtime) fn desk_folder_holds(&self, path: &str) -> bool {
        let Some(desk) = self.desk.bots.folder.as_deref() else {
            return false;
        };
        let desk = hide_platform::path::to_wire_lossy(desk);
        let desk = desk.trim_end_matches('/');
        let path = path.trim_end_matches('/');
        path == desk
            || path
                .strip_prefix(desk)
                .is_some_and(|rest| rest.starts_with('/'))
    }

    /// The Memory change of bot `id`'s folder, to run off the lock.
    fn desk_bot_folder_job(&self, id: &str) -> Option<FolderJob> {
        Some(FolderJob {
            folder: self.desk_bot_dir(id)?,
            database: self.memory_database_path(),
            node: self.node.clone(),
            link: self.own_node(),
            gate: Arc::clone(&self.desk.bots.memory_gate),
        })
    }

    /// Switches bot `id`'s folder's Memory to what the bot wants when the
    /// change runs (B25): on keeps what its conversations teach, off adds
    /// nothing and keeps what is there.
    fn desk_bot_memory_sync(&self, id: &str) {
        let (Some(job), Some(handle)) = (self.desk_bot_folder_job(id), self.desk.handle.clone())
        else {
            return;
        };
        let id = id.to_owned();
        let wanted_of = {
            let handle = handle.clone();
            let id = id.clone();
            move || {
                handle.read(|runtime| {
                    runtime
                        .desk
                        .bots
                        .list
                        .get(&id)
                        .filter(|bot| !bot.deleting)
                        .map(|bot| bot.memory)
                })
            }
        };
        let named = id.clone();
        let started = std::thread::Builder::new()
            .name("hide-desk-bot-memory".into())
            .spawn(move || {
                let Some(Some(on)) = wanted_of() else {
                    return;
                };
                let action = if on {
                    MemoryAction::Enable
                } else {
                    MemoryAction::Disable
                };
                if let Err(error) = job.run(action) {
                    crate::diagnostic!(json!({
                        "component": "desk", "kind": "desk.bot_memory_failed",
                        "bot": id, "on": on, "error": error,
                    }));
                }
            });
        if let Err(error) = started {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.bot_memory_failed",
                "bot": named, "error": error.to_string(),
            }));
        }
    }

    /// The bots as `desk.bots` shows them, the default first.
    pub(super) fn desk_bots_snapshot(&self) -> Vec<DeskBotSnapshot> {
        let mut threads = std::collections::HashMap::<&str, u32>::new();
        for line in self.desk.threads.lines() {
            *threads
                .entry(self.desk.bots.owner(line.bot.as_deref()))
                .or_default() += 1;
        }
        let mut running = std::collections::HashMap::<&str, u32>::new();
        for work in self.bot_work_kept() {
            if let Some(line) = self.desk.threads.line(work.thread) {
                *running
                    .entry(self.desk.bots.owner(line.bot.as_deref()))
                    .or_default() += 1;
            }
        }
        self.desk
            .bots
            .list
            .live()
            .map(|bot| {
                let own = self.desk_bot_own(&bot.id);
                (bot, own)
            })
            .map(|(bot, own)| DeskBotSnapshot {
                id: bot.id.clone(),
                name: bot.name.clone(),
                default: bot.is_default(),
                look: (!bot.is_default()).then(|| bot.face()),
                look_picked: bot.look.is_some(),
                photo: bot.photo.clone(),
                agent: own.agent,
                model: own.model,
                effort: own.effort,
                selection: self.desk_selection(&bot.id).clone(),
                project: bot.project.as_ref().map(|project| DeskBotProject {
                    id: project.id.clone(),
                    name: project.name.clone(),
                    gone: !self
                        .catalog_workspaces()
                        .any(|workspace| workspace.id == project.id),
                }),
                words: bot.words.clone(),
                memory: bot.memory,
                threads: threads.get(bot.id.as_str()).copied().unwrap_or(0),
                running: running.get(bot.id.as_str()).copied().unwrap_or(0),
            })
            .collect()
    }

    /// Each live bot's threads for `desk_threads.bots`, from every line's
    /// state (`states`, in the lines' order), the threads that stand in
    /// Needs You and the rows' window: lines before `newest` are older than
    /// the section's rows.
    pub(super) fn desk_bot_threads(
        &self,
        states: &[(u64, DeskThreadState)],
        asking: &[u64],
        newest: usize,
    ) -> Vec<DeskBotThreads> {
        let mut by_bot: Vec<DeskBotThreads> = self
            .desk
            .bots
            .list
            .live()
            .map(|bot| DeskBotThreads {
                bot: bot.id.clone(),
                ..DeskBotThreads::default()
            })
            .collect();
        let mut states_by_bot: Vec<Vec<DeskThreadState>> = vec![Vec::new(); by_bot.len()];
        for (at, (line, (_, state))) in self.desk.threads.lines().zip(states).enumerate() {
            let owner = self.desk.bots.owner(line.bot.as_deref());
            let Some(index) = by_bot.iter().position(|entry| entry.bot == owner) else {
                continue;
            };
            let entry = &mut by_bot[index];
            entry.unread |= line.unread();
            entry.turn |= asking.contains(&line.number);
            entry.more |= at < newest;
            states_by_bot[index].push(*state);
        }
        for (entry, states) in by_bot.iter_mut().zip(states_by_bot) {
            entry.counts = super::threads::desk_thread_counts(states.into_iter());
        }
        by_bot
    }
}

/// A bot folder's Memory change, run off the lock: the folder is made
/// first, then switched through the same change a Project's Memory switch
/// makes (`project_memory::switch_folder_memory`), one change at a time.
/// Turning off or deleting a store that was never made makes none.
struct FolderJob {
    folder: PathBuf,
    database: PathBuf,
    node: crate::node::NodeId,
    link: Arc<dyn crate::node_access::NodeLink>,
    gate: Arc<Mutex<()>>,
}

impl FolderJob {
    fn run(&self, action: MemoryAction) -> Result<(), String> {
        let _one = self
            .gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if action == MemoryAction::Enable {
            hide_platform::fs::private::create_dir_all(&self.folder)
                .map_err(|error| format!("its folder could not be made: {error}"))?;
        } else if !self.folder.is_dir() || !hide_memory::MemoryStore::exists(&self.database) {
            return Ok(());
        }
        super::super::project_memory::switch_folder_memory(
            &self.node,
            self.link.as_ref(),
            &self.database,
            &hide_platform::path::to_wire_lossy(&self.folder),
            action,
        )
    }
}

/// Removes a file off the lock, said in the log when it fails.
fn remove_off_lock(path: PathBuf) {
    let _ = std::thread::Builder::new()
        .name("hide-desk-bot-photo".into())
        .spawn(move || {
            if let Err(error) = std::fs::remove_file(&path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.bot_photo_remove_failed",
                    "error": error.to_string(),
                }));
            }
        });
}

#[cfg(test)]
mod tests;
