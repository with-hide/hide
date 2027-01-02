//! Hide Bot's bots in the runtime (PRD Hide Bot 2 D-06, D-09, D-15, D-16,
//! D-17, D-36, ADR 0066 Bots): the list the thread store writes with the
//! threads, a bot made, changed and deleted from a window's
//! `desk_thread_call`, its face, and what the bot files workers
//! (`bot_files`) changes off the lock: its folder's Memory, its pictures and
//! a delete's steps.
//!
//! A bot owns its threads by name (`ThreadLine::bot`) and nothing else: the
//! seats, the seat line, the conversation cap and the 1,000 threads are
//! every bot's together (B27, D-36). Deleting a bot drops its threads'
//! lines, and the sessions they started are the operator's again by the one
//! rule a thread that left already follows (`Runtime::bot_work_kept`): they
//! keep running in their own tabs and ask the operator (B28).

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::super::Runtime;
use super::bot_files::{BotFiles, Dropped, Places, Step, Switched};
use crate::desk::AdapterId;
use crate::desk::bots::{
    Bot, BotList, BotMemory, BotProject, BotsRestored, DEFAULT_BOT, RECORDS_MAX,
};
use crate::latest_file::{After, Written};
use crate::model::{
    DESK_BOT_NAME_CHARS, DESK_BOT_PHOTO_BYTES, DESK_BOT_VALUE_BYTES, DESK_BOT_WORDS_BYTES,
    DESK_BOTS_MAX, DeskBotDelete, DeskBotEdit, DeskBotMemoryProblem, DeskBotProject, DeskBotSaved,
    DeskBotSnapshot, DeskBotThreads, DeskSelection,
};

/// The bots as the runtime holds them.
pub(in crate::runtime) struct Bots {
    /// Desk's folder (`hide_kit::layout::desk_dir`), where made bots'
    /// folders are; none before the store is installed.
    folder: Option<PathBuf>,
    /// Desk's folder as given and with its links followed, normalized, for
    /// the one check that keeps it from being a project (B31).
    spellings: Vec<String>,
    /// The engine identifies a pane by its resolved working directory.
    canonical: Option<PathBuf>,
    /// Desk's sent files, where a bot's picture is.
    files_dir: Option<PathBuf>,
    pub(super) list: BotList,
    /// `bots.json` could not be read: no bot is made, changed or deleted,
    /// and the file is never written over.
    pub(super) unreadable: Option<String>,
    /// The workers that change each bot's files and the compatibility copy.
    pub(super) files: BotFiles,
    /// Why a bot's Memory could not be turned on (a code a window shows),
    /// until a turn of it succeeds; in memory, since every start switches
    /// each bot again.
    memory_problems: HashMap<String, DeskBotMemoryProblem>,
    /// What waits for the next write of the bots: a bot made is counted
    /// once it is on disk (B52).
    after_save: crate::latest_file::AfterWrites,
}

impl Default for Bots {
    fn default() -> Self {
        Self {
            folder: None,
            spellings: Vec::new(),
            canonical: None,
            files_dir: None,
            list: BotList::of(&crate::desk::Stored::default()),
            unreadable: None,
            files: BotFiles::default(),
            memory_problems: HashMap::new(),
            after_save: crate::latest_file::AfterWrites::default(),
        }
    }
}

impl Bots {
    /// The list read at the start; whether it is to be written.
    pub(super) fn install(
        &mut self,
        folder: PathBuf,
        canonical: Option<PathBuf>,
        files_dir: PathBuf,
        restored: BotsRestored,
    ) -> bool {
        self.spellings = std::iter::once(&folder)
            .chain(canonical.as_ref())
            .map(|folder| lexical(&hide_platform::path::to_wire_lossy(folder)))
            .collect();
        self.spellings.dedup();
        self.canonical = canonical;
        let BotsRestored {
            list,
            unreadable,
            changed,
            ..
        } = restored;
        self.list = list;
        self.unreadable = unreadable;
        self.folder = Some(folder);
        self.files_dir = Some(files_dir);
        changed
    }

    /// The list counts as read from `folder`, as Desk's start reads it.
    #[cfg(test)]
    pub(super) fn test_read_from(&mut self, folder: PathBuf) {
        if self.folder.is_none() {
            self.spellings
                .push(lexical(&hide_platform::path::to_wire_lossy(&folder)));
            self.folder = Some(folder);
        }
    }

    /// Each live bot's name by its id, none until the list was read: an
    /// unread list would read every bot as gone.
    pub(super) fn names(&self) -> Option<HashMap<String, String>> {
        (self.folder.is_some() && self.unreadable.is_none()).then(|| {
            self.list
                .live()
                .map(|bot| (bot.id.clone(), bot.name.clone()))
                .collect()
        })
    }

    /// The bot a thread naming `bot` belongs to ([`BotList::owner`]).
    pub(super) fn owner<'a>(&'a self, bot: Option<&'a str>) -> &'a str {
        self.list.owner(bot)
    }

    /// Whether a thread naming `bot` is its deleted bot's, leaving: it is
    /// in no list and takes no message, while the delete lets it go.
    pub(super) fn leaving(&self, bot: Option<&str>) -> bool {
        bot.is_some_and(|bot| self.list.get(bot).is_some_and(|bot| bot.deleting))
    }

    /// Whether the list with bot `before` changed to `after` stays within
    /// what a start reads ([`crate::desk::bots::READ_CAP`]), checked before
    /// the change is kept (D-36).
    pub(super) fn fits(&self, before: &Bot, after: &Bot) -> bool {
        self.list.encoded_bound() - before.encoded_bound() + after.encoded_bound()
            <= crate::desk::bots::READ_CAP as usize
    }

    /// The bot a post to `bot` goes to: a live one, none being the default.
    pub(super) fn live(&self, bot: Option<&str>) -> Result<&Bot, &'static str> {
        self.list
            .get(bot.unwrap_or(DEFAULT_BOT))
            .filter(|bot| !bot.deleting)
            .ok_or("desk_bot_unknown")
    }
}

impl Runtime {
    /// Writes the bots through the thread store, before any thread file
    /// waiting, never over a file this build could not read; `after` runs
    /// once the list is on disk.
    pub(super) fn desk_bots_save(&self) -> Option<Written> {
        if self.desk.bots.unreadable.is_some() {
            return None;
        }
        let after = self.desk.bots.after_save.hand();
        self.desk
            .threads
            .save_bots(self.desk.bots.list.clone(), after)
    }

    /// `after` runs once the next write of the bots, which the caller makes
    /// in the same change, is on disk: at once with no store to wait for (a
    /// test's).
    fn desk_bots_after(&self, after: After) {
        if self.desk.threads.bots_written().is_none() {
            after();
        } else {
            self.desk.bots.after_save.add(after, "desk.bots");
        }
    }

    /// Starts the bot files worker once Desk's handle exists, and gives
    /// every bot one turn: a Memory switch the last run did not finish is
    /// made again, and a delete a stop cut short goes on (B25, B28).
    pub(super) fn desk_bots_start(&mut self, handle: super::jobs::DeskHandle) {
        let (Some(desk), Some(files)) = (
            self.desk.bots.folder.clone(),
            self.desk.bots.files_dir.clone(),
        ) else {
            return;
        };
        if !self.desk.bots.files.installed() {
            self.desk.bots.files.install(Places {
                handle,
                desk,
                files,
                database: self.memory_database_path(),
                node: self.node.clone(),
                link: self.own_node(),
            });
        }
        for bot in &self.desk.bots.list.bots {
            self.desk.bots.files.want(&bot.id);
        }
        self.desk.bots.files.want_copy();
        // A bot renamed or deleted while Hide Bot was off.
        self.desk_follow_bots();
    }

    /// What bot `bot`'s next files turn does, as it stands now: nothing
    /// while either store cannot be read, so a delete never runs on threads
    /// it could not see.
    pub(super) fn desk_bot_files_step(&self, bot: &str) -> Step {
        let Some(found) = self.desk.bots.list.get(bot) else {
            return Step::Nothing;
        };
        if self.desk.bots.unreadable.is_some() || self.desk.threads.unreadable() {
            return Step::Nothing;
        }
        if found.deleting {
            return Step::Delete;
        }
        Step::Memory {
            on: found.memory,
            memory: found.memory_project.clone(),
        }
    }

    /// A copy starts with the record's agent, or resumes the same target
    /// after an error. A failed save may have replaced `desk.json`, and
    /// other Desk saves can carry that value. Only a confirmed copy lets
    /// the target change, so restart can recognize either on-disk value.
    pub(super) fn desk_bot_copy_begin(&mut self) -> Option<(Option<AdapterId>, Written)> {
        if self.desk.bots.unreadable.is_some() || self.desk.threads.unreadable() {
            return None;
        }
        let agent = self.desk.bots.list.get(DEFAULT_BOT)?.agent;
        let copy = &mut self.desk.bots.list.copy;
        if self.desk.stored.settings.default_agent == agent
            && copy.as_ref().is_none_or(|copy| copy.copying.is_none())
        {
            return None;
        }
        let agent = copy
            .get_or_insert_default()
            .copying
            .get_or_insert(crate::desk::bots::Copying { agent })
            .agent;
        Some((agent, self.desk_bots_save()?))
    }

    /// The copy is written as `agent`, the wait for it; none when another
    /// turn changed what is being written.
    pub(super) fn desk_bot_copy_write(&mut self, agent: Option<AdapterId>) -> Option<Written> {
        let copy = self.desk.bots.list.copy.as_ref()?;
        if copy.copying != Some(crate::desk::bots::Copying { agent }) {
            return None;
        }
        self.desk.stored.settings.default_agent = agent;
        self.save_desk_written()
    }

    /// The copy was written as `agent`: kept as written, and another turn
    /// asked for when the record moved on meanwhile.
    pub(super) fn desk_bot_copy_done(&mut self, agent: Option<AdapterId>) {
        let Some(copy) = self.desk.bots.list.copy.as_mut() else {
            return;
        };
        if copy.copying != Some(crate::desk::bots::Copying { agent }) {
            return;
        }
        copy.copied = agent;
        copy.copying = None;
        self.desk_bots_save();
        if self.desk.bots.list.get(DEFAULT_BOT).map(|hide| hide.agent) != Some(agent) {
            self.desk.bots.files.want_copy();
        }
    }

    /// The project bot `bot`'s folder is, found the first time its Memory
    /// is turned on, kept on the bot and handed to the disk before Memory
    /// turns on (review round 2): the wait for it, or why it is not kept;
    /// none when the bot is gone or being deleted.
    pub(super) fn desk_bot_memory_identified(
        &mut self,
        bot: &str,
        memory: BotMemory,
    ) -> (Option<Result<Written, DeskBotMemoryProblem>>, bool) {
        let Some(found) = self.desk.bots.list.get(bot).filter(|found| !found.deleting) else {
            return (None, false);
        };
        if found.memory_project.is_none() {
            let mut kept = found.clone();
            kept.memory_project = Some(memory);
            if !self.desk.bots.fits(found, &kept) {
                return (Some(Err(DeskBotMemoryProblem::BotsLarge)), false);
            }
            if let Some(found) = self.desk.bots.list.get_mut(bot) {
                *found = kept;
            }
            self.desk_bots_save();
        }
        (
            Some(
                self.desk
                    .threads
                    .bots_written()
                    .ok_or(DeskBotMemoryProblem::BotsUnreadable),
            ),
            false,
        )
    }

    /// Whether bot `bot` still wants its Memory on by `memory`, and is not
    /// being deleted.
    pub(super) fn desk_bot_memory_still(&self, bot: &str, memory: &BotMemory) -> bool {
        self.desk.bots.list.get(bot).is_some_and(|found| {
            found.memory && !found.deleting && found.memory_project.as_ref() == Some(memory)
        })
    }

    /// A Memory turn of bot `bot` ended: the project it was turned on as is
    /// kept on the bot, so every later switch, delete and read uses it, and
    /// a refusal stands on the bot until a turn succeeds.
    pub(super) fn desk_bot_memory_switched(&mut self, bot: &str, switched: Switched) -> bool {
        let problem = match &switched {
            Switched::Moved => return false,
            Switched::On(_) | Switched::Off => None,
            Switched::Refused(code) => Some(*code),
            Switched::Failed(error) => {
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.bot_memory_failed",
                    "bot": bot, "error": error,
                }));
                Some(DeskBotMemoryProblem::Failed)
            }
        };
        let mut changed = match problem {
            Some(code) => self.desk.bots.memory_problems.insert(bot.to_owned(), code) != Some(code),
            None => self.desk.bots.memory_problems.remove(bot).is_some(),
        };
        if let Switched::On(memory) = switched
            && let Some(found) = self.desk.bots.list.get_mut(bot)
            && found.memory_project.as_ref() != Some(&memory)
        {
            found.memory_project = Some(memory);
            self.desk_bots_save();
            changed = true;
        }
        if changed {
            self.desk_preloads_refit();
            self.compose_desk();
        }
        changed
    }
}

/// A wire path with its `.` and `..` names read and repeated `/` joined,
/// without the machine: `a/./b/../c/` is `a/c`. A root keeps its `/`.
fn lexical(path: &str) -> String {
    let rooted = path.starts_with('/');
    let mut names: Vec<&str> = Vec::new();
    for name in path.split('/') {
        match name {
            "" | "." => {}
            ".." => {
                names.pop();
            }
            name => names.push(name),
        }
    }
    let joined = names.join("/");
    if rooted { format!("/{joined}") } else { joined }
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
    /// Name only the bot threads placed by this page. Each uses the same
    /// thread index and bot list as a turn, and needs no thread body.
    pub(crate) fn name_thread_bots(
        &self,
        sessions: &mut std::collections::BTreeMap<String, crate::model::ThreadSession>,
    ) {
        for session in sessions.values_mut() {
            if self.node != session.machine {
                continue;
            }
            let Some(line) = session
                .desk_thread
                .and_then(|thread| self.desk.threads.line(thread))
            else {
                continue;
            };
            let id = self.desk.bots.owner(line.bot.as_deref());
            session.name = self
                .desk
                .bots
                .live(Some(id))
                .ok()
                .map(|bot| bot.name.clone());
        }
    }

    /// What a turn of thread `thread` takes from its bot (D-09, D-15,
    /// D-17): the folder its session opens in (none for the default bot,
    /// which keeps Desk's own), what a new session is told, and where its
    /// Memory is read while it is on. A default project that is gone from
    /// the catalog is not told (B9).
    pub(super) fn desk_bot_seat(&self, thread: u64) -> super::seat::SeatBot {
        // A thread another bot leads, or a guest's seat, runs as that bot
        // (PRD bot-to-bot-talk 4, ADR 0068 as it is).
        let named = self
            .desk
            .threads
            .line(thread)
            .and_then(crate::desk::thread_store::ThreadLine::seat_bot);
        let mut seat = self.desk_bot_seat_of(self.desk.bots.owner(named));
        // At work for another device it calls no bot of a third, so it is
        // told of none (`desk_asked_call`).
        if self
            .desk
            .threads
            .line(thread)
            .is_some_and(|line| line.asked.is_some())
        {
            seat.brief.others.retain(|other| other.device.is_none());
        }
        seat
    }

    /// What a session of bot `bot` takes from it, a new post's opened ahead
    /// of its thread too (mission-132).
    pub(super) fn desk_bot_seat_of(&self, bot: &str) -> super::seat::SeatBot {
        let Some(bot) = self.desk.bots.list.get(bot) else {
            return super::seat::SeatBot::default();
        };
        let project = bot.project.as_ref().and_then(|project| {
            self.catalog_workspaces()
                .find(|workspace| workspace.id == project.id)
                .map(|workspace| hide_desk::BriefProject {
                    name: workspace.label.clone(),
                    path: workspace.path.clone(),
                })
        });
        // The machine's other bots, whom it can call (PRD bot-to-bot-talk 4),
        // at most the bots one machine keeps, each line cut.
        let others = self
            .desk
            .bots
            .list
            .live()
            .filter(|other| other.id != bot.id)
            .map(|other| hide_desk::OtherBot {
                device: None,
                id: other.id.clone(),
                name: other.name.clone(),
                role: other.role(),
            })
            // And the bots of the devices this one opens, which it calls by
            // their device too (PRD bot-other-device), whether or not each is
            // connected now: a call to one that is not says so. At most as
            // many again, whatever the devices; `hide bot list` names all.
            .chain(
                self.desk_device_bots()
                    .into_iter()
                    .filter_map(|other| {
                        let (device, id) = crate::desk::thread_store::away::away_parts(&other.id)?;
                        Some(hide_desk::OtherBot {
                            device: Some((device.to_owned(), other.device.clone())),
                            id: id.to_owned(),
                            name: other.name.clone(),
                            role: other.role.clone(),
                        })
                    })
                    .take(hide_peer_protocol::bots::MAX_BOTS),
            )
            .collect();
        let brief = hide_desk::BotBrief {
            name: (!bot.is_default()).then(|| bot.name.clone()),
            words: bot.words.clone(),
            answer_style: bot.answer_style.clone(),
            project,
            memory: None,
            others,
        };
        let memory = bot
            .own_memory()
            .cloned()
            .map(|memory| super::seat::SeatMemory {
                database: self.memory_database_path(),
                node: self.node.clone(),
                bot: bot.id.clone(),
                memory,
            });
        super::seat::SeatBot {
            made: (!bot.is_default()).then(|| bot.id.clone()),
            brief,
            memory,
        }
    }

    /// The default project of thread `thread`'s bot, while it is a
    /// registered project of this machine, where a seat runs: what its
    /// seat's hooks are answered for (ADR 0068). None for a bot with no
    /// project, or one whose project is gone or on another machine.
    fn desk_thread_project(&self, thread: u64) -> Option<&crate::model::WorkspaceSnapshot> {
        let named = self
            .desk
            .threads
            .line(thread)
            .and_then(crate::desk::thread_store::ThreadLine::seat_bot);
        self.desk_bot_registered_project(self.desk.bots.owner(named))
    }

    /// The bot of the seat holding `grant`, its thread's or, for a seat its
    /// box opened ahead of a new post, that box's (mission-132), with its own
    /// Memory while that is on: what a `<bot>:m<n>` card of the seat names
    /// (ADR 0068). None for a grant no seat holds, or a bot being deleted.
    pub(crate) fn desk_seat_bot(
        &self,
        grant: u64,
    ) -> Option<(String, Option<crate::desk::bots::BotMemory>)> {
        if !self.desk_grant_live(grant) {
            return None;
        }
        let bot = match self.desk_grant_thread(grant) {
            Some(thread) => {
                let line = self.desk.threads.line(thread)?;
                let bot = line.seat_bot();
                (!self.desk.bots.leaving(bot)).then(|| self.desk.bots.owner(bot).to_owned())?
            }
            None => self.desk_grant_post(grant)?.to_owned(),
        };
        let bot = self.desk.bots.list.get(&bot)?;
        Some((bot.id.clone(), bot.own_memory().cloned()))
    }

    /// The folder of bot `bot`'s default project while it is a registered
    /// project of this machine: where its threads work when nothing else
    /// names a project.
    pub(in crate::runtime) fn desk_bot_project_path(&self, bot: &str) -> Option<String> {
        self.desk_bot_registered_project(bot)
            .map(|workspace| workspace.path.clone())
    }

    /// The folder a thread of bot `bot` works in when no project is named:
    /// a made bot's own folder under Desk's, the default bot's Desk's working
    /// folder, as its seat opens there. Named, not read: the seat makes it
    /// when it first opens. None while Desk has no folder.
    pub(in crate::runtime) fn desk_bot_work_path(&self, bot: &str) -> Option<String> {
        let desk = self
            .desk
            .bots
            .canonical
            .as_ref()
            .or(self.desk.bots.folder.as_ref())?
            .clone();
        let bot = self.desk.bots.owner(Some(bot)).to_owned();
        let path = crate::desk::bots::WorkFolder::new(desk, bot).path()?;
        hide_platform::path::to_wire(&path).ok()
    }

    /// Bot `bot`'s default project while it is a registered project of this
    /// machine.
    fn desk_bot_registered_project(&self, bot: &str) -> Option<&crate::model::WorkspaceSnapshot> {
        let bot = self.desk.bots.list.get(bot)?;
        let project = &bot.project.as_ref()?.id;
        let node = self.node.as_str();
        self.catalog_workspaces().find(|workspace| {
            workspace.registered && workspace.device_id == node && workspace.id == *project
        })
    }

    /// Where a Hide Bot thread's session works when its spawn names no
    /// project (B9): the checkout of the mission the thread conducts while
    /// it is open, which its project was fixed to when the thread made it
    /// (PRD bot-thread-conductor D-20, B2); else a project the operator's
    /// newest message in the thread, the one being answered, names with
    /// `@`, else its bot's default project, each while it is a registered
    /// project of this machine, where a bot runs; an earlier message's
    /// project is that message's alone. None for any other caller, or a
    /// spawn on another machine.
    pub(in crate::runtime) fn desk_bot_place(
        &self,
        actor: &crate::delivery::Actor,
        machine: Option<&str>,
    ) -> Option<String> {
        let thread = actor.desk_thread_number()?;
        let node = self.node.as_str();
        if machine.is_some_and(|machine| machine != node) {
            return None;
        }
        if let Some(mission) = self.missions.book.conducted_open(actor) {
            return Some(mission.checkout_path.clone());
        }
        self.desk_mentioned_project(thread)
            .or_else(|| self.desk_thread_project(thread))
            .map(|workspace| workspace.path.clone())
    }

    fn desk_project_mentions(&self, thread: u64) -> impl Iterator<Item = &str> {
        self.desk.threads.body(thread).into_iter().flat_map(|body| {
            body.conversation
                .items
                .iter()
                .rev()
                .find_map(|item| match item {
                    crate::model::DeskItem::User { mentions, .. } => Some(mentions),
                    _ => None,
                })
                .unwrap_or(&body.head.mentions)
                .iter()
                .filter(|mention| mention.kind == crate::model::DeskMentionKind::Project)
                .map(|mention| mention.id.as_str())
        })
    }

    fn desk_mentioned_project(&self, thread: u64) -> Option<&crate::model::WorkspaceSnapshot> {
        self.desk_project_mentions(thread).find_map(|path| {
            self.catalog_workspaces().find(|workspace| {
                workspace.registered
                    && workspace.device_id == self.node.as_str()
                    && workspace.path == path
            })
        })
    }

    /// The project bot `bot` (none for the default bot) works in: its
    /// default project while that is a registered project of this machine,
    /// where a bot runs (B9). A thread posted to it starts in this project
    /// and records it; one gone from the catalog is none, so a new thread
    /// starts in no project (operator decision 2026-12-04).
    pub(super) fn desk_bot_working(
        &self,
        bot: Option<&str>,
    ) -> Option<&crate::model::WorkspaceSnapshot> {
        self.desk_bot_registered_project(self.desk.bots.owner(bot))
    }

    /// The id of the live bot of this machine that `key` names, by its id
    /// or its exact name when one bot has it (PRD bot-automation B7).
    /// Whether bot `bot` is gone from a list read whole: never while the
    /// list is not read yet or could not be, so no connection ends on a
    /// list Hide did not see.
    pub(in crate::runtime) fn desk_bot_gone(&self, bot: &str) -> bool {
        self.desk.bots.folder.is_some()
            && self.desk.bots.unreadable.is_none()
            && !self.desk.bots.list.live().any(|live| live.id == bot)
    }

    /// The name Hide Bot's rooms list the live bot `id` with.
    pub(in crate::runtime) fn desk_bot_name(&self, id: &str) -> Option<String> {
        self.desk
            .bots
            .list
            .live()
            .find(|bot| bot.id == id)
            .map(|bot| bot.name.clone())
    }

    pub(in crate::runtime) fn desk_bot_named(&self, key: &str) -> Option<String> {
        let live = || self.desk.bots.list.live();
        live()
            .find(|bot| bot.id == key)
            .or_else(|| {
                let mut named = live().filter(|bot| bot.name == key);
                named.next().filter(|_| named.next().is_none())
            })
            .map(|bot| bot.id.clone())
    }

    /// The checkout the hooks of the seat holding `grant` are answered for
    /// (ADR 0068): the project folder of its thread's bot's default project,
    /// while that is a registered project of this machine, where a seat
    /// runs. None for a bot with no project, one whose project is gone or on
    /// another machine, and a grant no seat holds: its hooks then get what an
    /// agent outside every project gets.
    pub(crate) fn desk_seat_context(
        &self,
        grant: u64,
    ) -> Option<crate::workspace_control::Context> {
        if !self.desk_grant_live(grant) {
            return None;
        }
        // A bot's box's process opened ahead of a new post has no thread
        // yet: its hooks are answered for its bot (mission-132).
        let workspace = match self.desk_grant_thread(grant) {
            Some(thread) => self.desk_thread_project(thread)?,
            None => self.desk_bot_registered_project(self.desk_grant_post(grant)?)?,
        };
        project_context(workspace)
    }

    /// The bot's own Memory the hooks of the seat holding `grant` give
    /// beside its project's (ADR 0068), at every session start, compaction
    /// and prompt as a project's is; none while the bot's Memory is off, or
    /// for a grant no seat holds.
    pub(crate) fn desk_seat_memory(&self, grant: u64) -> Option<crate::memory_hook::Scope> {
        if !self.memory_on() {
            return None;
        }
        let (bot, memory) = self.desk_seat_bot(grant)?;
        let project = memory?
            .identity(&self.node)
            .inspect_err(|error| {
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.bot_memory_unread",
                    "bot": bot, "error": error,
                }));
            })
            .ok()?;
        Some(crate::memory_hook::Scope {
            store: self.memory_database_path(),
            project,
            briefs: Vec::new(),
            owner: Some(bot),
        })
    }

    /// What the Conductor record of a mission Hide Bot thread `thread` makes
    /// keeps of the session it runs (PRD bot-thread-conductor D-20), which a
    /// take of the mission resumes: the session and profile of the process
    /// its seat runs for it now, as the open reported them, since its line
    /// takes a new session only once a turn in it ended done and takes a
    /// profile switch while the old process still runs. Before that open
    /// (a process acts from its bind) there is no session: the line's may
    /// not resume, so none is kept until the open names it
    /// (`follow_thread_conductor`), and the profile is the line's. A
    /// profile this machine no longer lists, or whose account its node has
    /// not keyed, is not known
    /// (`Conductor::profile_unknown`), so a resume asks the machine rather
    /// than assume the built-in default.
    pub(in crate::runtime) fn desk_thread_run(
        &self,
        thread: u64,
    ) -> (
        Option<crate::links::ledger::SessionIdentity>,
        Option<crate::launch::LaunchProfile>,
        bool,
    ) {
        let node = self.node.as_str();
        let Some(line) = self.desk.threads.line(thread) else {
            return (None, None, true);
        };
        let running = self
            .desk
            .seats
            .of(thread)
            .and_then(|at| self.desk.seats.get(at))
            .filter(|seat| seat.host.open)
            .and_then(|seat| Some((seat.session.clone()?, seat.profile.clone())));
        let (agent, session_id, profile) = match running {
            Some(((agent, id), profile)) => (Some(agent), Some(id), profile),
            None => (line.agent, None, line.profile.clone()),
        };
        let session = agent.zip(session_id).and_then(|(agent, id)| {
            Some(crate::links::ledger::SessionIdentity {
                device_id: node.to_owned(),
                agent: hide_session::Agent::from_kind(agent.as_str())?
                    .as_str()
                    .to_owned(),
                session_id: id,
            })
        });
        let Some(id) = super::profiles::kept(profile) else {
            return (session, None, false);
        };
        let listed = agent.and_then(|agent| {
            self.machine_profiles(node)?
                .profiles
                .iter()
                .find(|profile| profile.kind == agent.definition_id() && profile.id == id)
                .and_then(|profile| {
                    Some(crate::launch::LaunchProfile {
                        id: hide_agent_adapter::ProfileId(profile.id.clone()),
                        name: profile.name.clone(),
                        account: profile.account_key.clone()?,
                    })
                })
        });
        let unknown = listed.is_none();
        (session, listed, unknown)
    }

    /// The seat's own folder on the core that runs this thread. No
    /// registration is made, even when a mission starts workers there.
    fn desk_work_folder(
        &self,
        actor: &crate::delivery::Actor,
    ) -> Option<crate::desk::bots::WorkFolder> {
        let bot = self.desk_thread_bot(self.conductor_thread(actor)?)?;
        Some(crate::desk::bots::WorkFolder::new(
            self.desk
                .bots
                .canonical
                .as_ref()
                .or(self.desk.bots.folder.as_ref())?
                .clone(),
            bot,
        ))
    }

    /// A core predating bot folders can rewrite a record without the
    /// owner field. Keep that local Desk path private too. A start still
    /// has to match the live seat's exact folder below.
    pub(in crate::runtime) fn desk_mission_uses_bot_folder(
        &self,
        mission: &crate::missions::Mission,
    ) -> bool {
        mission.bot_folder.is_some()
            || (mission.plain_folder
                && mission.device_id == self.node.as_str()
                && self.desk_folder_holds(&mission.checkout_path))
    }

    pub(in crate::runtime) fn desk_folder_label(&self, bot: Option<&str>) -> String {
        bot.and_then(|id| self.desk_bot_name(id))
            .unwrap_or_else(|| "Hide Bot".into())
    }

    /// Only the conducting seat may supply a folder absent from the
    /// project list, and only for its own mission on this core.
    pub(in crate::runtime) fn desk_worker_folder(
        &self,
        actor: &crate::delivery::Actor,
        machine: Option<&str>,
        path: Option<&str>,
    ) -> Result<Option<crate::desk::bots::WorkFolder>, String> {
        let Some(mission) = self.missions.book.conducted_open(actor) else {
            return Ok(None);
        };
        if !self.desk_mission_uses_bot_folder(mission)
            || machine.is_some_and(|machine| machine != self.node.as_str())
            || path != Some(mission.checkout_path.as_str())
        {
            return Ok(None);
        }
        let folder = self
            .desk_work_folder(actor)
            .filter(|folder| {
                mission
                    .bot_folder
                    .as_ref()
                    .is_none_or(|owner| &folder.bot == owner)
            })
            .ok_or("spawn_bot_folder_unavailable")?;
        if folder
            .path()
            .and_then(|path| hide_platform::path::to_wire(&path).ok())
            .as_deref()
            != path
        {
            return Err("spawn_bot_folder_unavailable".into());
        }
        Ok(Some(folder))
    }

    /// An unresolved selection is not permission to start elsewhere.
    /// Only a thread with neither choice gets the seat's own folder.
    pub(in crate::runtime) fn desk_mission_context(
        &self,
        actor: &crate::delivery::Actor,
    ) -> Option<(crate::workspace_control::Context, Option<String>)> {
        let node = self.node.as_str();
        let thread = self.conductor_thread(actor)?;
        if self.desk_project_mentions(thread).next().is_some() {
            return Some((project_context(self.desk_mentioned_project(thread)?)?, None));
        }
        let bot = self.desk_thread_bot(thread)?;
        if self.desk.bots.list.get(&bot)?.project.is_some() {
            return Some((project_context(self.desk_thread_project(thread)?)?, None));
        }
        if self.projects_loading(node) {
            return None;
        }
        let folder = self.desk_work_folder(actor)?;
        let path = folder.path()?;
        let workspace_id = crate::workspace::workspace_id_for_path(&path);
        Some((
            crate::workspace_control::Context {
                device_id: node.into(),
                checkout_id: crate::workspace::checkout_id_for_path(&workspace_id, &path),
                workspace_id,
                checkout_path: hide_platform::path::to_wire(&path).ok()?,
            },
            Some(folder.bot),
        ))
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
        // A create sent again, before or after a restart, answers the bot
        // it made (B52).
        if let Some(intent) = edit.intent.as_deref()
            && let Some(made) = self
                .desk
                .bots
                .list
                .bots
                .iter()
                .find(|bot| bot.intent.as_deref() == Some(intent))
        {
            if made.deleting {
                return Err("desk_bot_unknown");
            }
            return Ok(DeskBotSaved {
                bot: made.id.clone(),
            });
        }
        let name = bot_name(edit.name.as_deref().unwrap_or_default())?;
        let list = &self.desk.bots.list;
        if list.live().count() >= DESK_BOTS_MAX || list.bots.len() >= RECORDS_MAX {
            return Err("desk_bots_full");
        }
        let mut bot = Bot {
            id: String::new(),
            name,
            look: None,
            photo: None,
            // A new bot starts on the default bot's agent, else, while
            // that has none, on the one its box last picked.
            agent: self
                .desk_bot_own(DEFAULT_BOT)
                .agent
                .or(self.desk.stored.selection.agent),
            model: None,
            effort: None,
            profile: None,
            selection: DeskSelection::default(),
            project: None,
            words: String::new(),
            answer_style: String::new(),
            memory: false,
            talk_limit: None,
            at_ms: crate::links::now_ms(),
            deleting: false,
            threads: Vec::new(),
            memory_project: None,
            intent: edit.intent.clone(),
        };
        self.desk_bot_apply(&mut bot, &edit)?;
        let list = &mut self.desk.bots.list;
        // Both the bot id and its reserved conversation id must round-trip
        // through the window's number type.
        if list.next_id >= hide_kit::layout::DESK_CONVERSATION_BASE {
            return Err("desk_bots_full");
        }
        let next_id = list.next_id + 1;
        bot.id = crate::desk::bots::made_id(list.next_id);
        bot.selection = bot.own_selection();
        if list.encoded_bound() + bot.encoded_bound() > crate::desk::bots::READ_CAP as usize {
            return Err("desk_bots_large");
        }
        if edit.check {
            return Ok(DeskBotSaved { bot: String::new() });
        }
        list.next_id = next_id;
        if list.first_thread.is_none() {
            list.first_thread = Some(self.desk.threads.next_number());
        }
        let id = bot.id.clone();
        let agent = bot.agent;
        let memory = bot.memory;
        list.bots.push(bot);
        let bots = list.live().count();
        // Counted once the bot is on disk, so a create a stop cut short and
        // the window sent again counts once (B52).
        if let Some(sink) = self.product_analytics.clone() {
            let event = crate::product_analytics::Event::DeskBotCreated {
                agent: agent.and_then(|agent| hide_session::Agent::from_kind(agent.as_str())),
                bots: crate::product_analytics::BotCount::of(bots),
            };
            self.desk_bots_after(Box::new(move || sink.capture(event)));
        }
        self.desk_bots_save();
        if memory {
            self.desk.bots.files.want(&id);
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
        let before = bot.clone();
        if let Some(name) = &edit.name {
            bot.name = bot_name(name)?;
        }
        self.desk_bot_apply(&mut bot, &edit)?;
        if bot == before {
            return Ok(DeskBotSaved { bot: id });
        }
        let list = &self.desk.bots.list;
        if list.encoded_bound() - before.encoded_bound() + bot.encoded_bound()
            > crate::desk::bots::READ_CAP as usize
        {
            return Err("desk_bots_large");
        }
        let own = (bot.agent, &bot.model, &bot.effort, &bot.profile)
            != (before.agent, &before.model, &before.effort, &before.profile);
        // The default bot's agent is copied where an older Hide reads it,
        // once its record is on disk (B8).
        let copy = bot.is_default() && bot.agent != before.agent;
        let memory = bot.memory != before.memory;
        let dropped = before
            .photo
            .clone()
            .filter(|photo| bot.photo.as_ref() != Some(photo));
        if let Some(number) = self
            .desk
            .threads
            .by_source(&id, crate::model::DeskThreadSource::Conversation)
            && let Some(line) = self.desk.threads.line_mut(number)
        {
            line.text.clone_from(&bot.name);
            if bot.agent == line.agent && (bot.model != before.model || bot.effort != before.effort)
            {
                line.model.clone_from(&bot.model);
                line.effort.clone_from(&bot.effort);
            }
            self.desk.threads.line_changed(number);
        }
        if let Some(kept) = self.desk.bots.list.get_mut(&id) {
            *kept = bot;
        }
        self.desk_bots_save();
        if copy {
            self.desk.bots.files.want_copy();
        }
        // A new agent, model or effort is the box's next pick too (D-10).
        if own {
            self.desk_selection_reset(&id);
        }
        if memory {
            self.desk.bots.files.want(&id);
        }
        if let Some(photo) = dropped {
            self.desk.bots.files.drop_photo(PathBuf::from(photo.path));
        }
        if edit.name.is_some() {
            self.desk_follow_bots();
        }
        // A process its box opened ahead of a post was told the bot as it
        // was (mission-132).
        self.desk_preloads_refit();
        self.compose_desk();
        Ok(DeskBotSaved { bot: id })
    }

    /// The fields of `edit` but its name and id, set on `bot`, each checked
    /// before any is set. Only a move to an agent that is off is refused: a
    /// new bot's window sends the agent it starts on, which stays the bot's
    /// while it is off, as an edit that leaves it does.
    fn desk_bot_apply(&self, bot: &mut Bot, edit: &DeskBotEdit) -> Result<(), &'static str> {
        if let Some(Some(agent)) = edit.agent
            && bot.agent != Some(agent)
            && !self.desk_agent_offered(agent)
        {
            return Err("agent_not_offered");
        }
        for (words, refused) in [
            (&edit.words, "desk_bot_words_long"),
            (&edit.answer_style, "desk_bot_answer_style_long"),
        ] {
            if words
                .as_ref()
                .is_some_and(|words| words.len() > DESK_BOT_WORDS_BYTES)
            {
                return Err(refused);
            }
        }
        if [&edit.model, &edit.effort, &edit.profile]
            .into_iter()
            .flatten()
            .flatten()
            .any(|value| value.len() > DESK_BOT_VALUE_BYTES)
            || edit
                .intent
                .as_ref()
                .is_some_and(|intent| intent.len() > DESK_BOT_VALUE_BYTES)
        {
            return Err("desk_bot_value_long");
        }
        if edit
            .talk_limit
            .is_some_and(|limit| limit > crate::desk::thread_store::talk::TALK_LIMIT_MAX)
        {
            return Err("desk_bot_talk_limit");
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
            if edit.profile.is_none() {
                bot.profile = None;
            }
        }
        if let Some(limit) = edit.talk_limit {
            bot.talk_limit = Some(limit);
        }
        if let Some(model) = &edit.model {
            bot.model.clone_from(model);
        }
        if let Some(effort) = &edit.effort {
            bot.effort.clone_from(effort);
        }
        if let Some(profile) = &edit.profile {
            let profile = super::profiles::kept(profile.clone());
            // A profile a bot cannot take is refused with why (mission-132).
            if profile != bot.profile
                && let Some(agent) = bot.agent
                && let Some(refusal) = self.desk_profile_refusal(agent, profile.as_deref())
            {
                return Err(refusal.code());
            }
            bot.profile = profile;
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
        if let Some(answer_style) = &edit.answer_style {
            bot.answer_style = answer_style.trim().to_owned();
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

    /// A bot deleted for good (B28, B29): it leaves every list at once and
    /// its record turns `deleting` with the threads it takes, written before
    /// any of them goes; the bot files worker then lets its threads go, then
    /// its Memory, folder and picture, and last its record, each step after
    /// the disk holds the one before, so a start that finds it `deleting`
    /// goes on from what is on disk.
    pub(super) fn desk_bot_delete(&mut self, delete: DeskBotDelete) -> Result<Value, &'static str> {
        if self.desk.bots.unreadable.is_some() {
            return Err("desk_bots_unreadable");
        }
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable");
        }
        let numbers: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.bot.as_deref() == Some(delete.id.as_str()))
            .map(|line| line.number)
            .collect();
        let bot = self
            .desk
            .bots
            .list
            .get(&delete.id)
            .filter(|bot| !bot.deleting)
            .ok_or("desk_bot_unknown")?;
        if bot.is_default() {
            return Err("desk_bot_default");
        }
        let mut marked = bot.clone();
        marked.deleting = true;
        marked.threads = numbers;
        // A bot can always be deleted: a mark whose numbers would pass what
        // a start reads names none, and the delete takes the lines that
        // name the bot (D-36).
        if !self.desk.bots.fits(bot, &marked) {
            marked.threads.clear();
        }
        if !self.desk.bots.fits(bot, &marked) {
            return Err("desk_bots_large");
        }
        if let Some(bot) = self.desk.bots.list.get_mut(&delete.id) {
            *bot = marked;
        }
        // Its room's filter (B11) and right side go with it, which
        // `desk_changed` saves, and so does its room's place in the recent
        // order.
        self.desk.stored.lane.bot_filters.remove(&delete.id);
        self.desk.stored.lane.bot_opened.remove(&delete.id);
        self.desk.stored.lane.bot_sides.remove(&delete.id);
        self.forget_bot_place(&delete.id);
        // Where it takes part in another room's thread, it leaves (PRD
        // bot-to-bot-talk 5).
        self.desk_talk_bot_left(&delete.id);
        self.desk_bots_save();
        crate::diagnostic!(
            json!({"component": "desk", "kind": "desk.bot_deleting", "bot": delete.id})
        );
        self.desk.bots.files.want(&delete.id);
        // The automations that write to it stop in the same event (PRD
        // bot-automation D-14).
        self.automations_bot_deleted(&delete.id);
        // Its connections end in the same event (PRD external-connections
        // D-22, B29).
        self.access_bot_deleted(&delete.id);
        // So do the seats its boxes opened ahead of a post (mission-132).
        self.desk_preloads_leave_bot(&delete.id);
        // Its group dissolves: the sessions it started stay in their tabs
        // as the operator's (D-16).
        self.desk_follow_bots();
        self.desk_changed();
        Ok(json!({"bot": delete.id}))
    }

    /// A delete's second step, once its mark is on disk: the threads it
    /// takes (the ones its mark names, and any line naming it) leave with
    /// their seats, in one index write and then their files; the writes to
    /// wait for, and what goes after them.
    pub(super) fn desk_bot_drop_threads(&mut self, id: &str) -> (Option<Dropped>, bool) {
        let Some(bot) = self.desk.bots.list.get(id).filter(|bot| bot.deleting) else {
            return (None, false);
        };
        let memory = bot.memory_project.clone();
        let photo = bot.photo.as_ref().map(|photo| PathBuf::from(&photo.path));
        let mut numbers = bot.threads.clone();
        numbers.extend(
            self.desk
                .threads
                .lines()
                .filter(|line| line.bot.as_deref() == Some(id))
                .map(|line| line.number),
        );
        numbers.sort_unstable();
        numbers.dedup();
        let Some(waits) = self.desk_threads_leave(&numbers, super::seats::Close::BotDeleted) else {
            return (None, false);
        };
        crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.bot_threads_deleted",
            "bot": id, "threads": numbers.len(),
        }));
        self.compose_desk_sections();
        (
            Some(Dropped {
                waits,
                memory,
                photo,
            }),
            true,
        )
    }

    /// Threads `numbers` leave at once, a bot's with it or one from its
    /// row's right-click: a turn under way stops and its seat closes, as
    /// Labs off closes it, and their lines leave in one index write, then
    /// their files; the writes to wait for, none with an index this build
    /// could not read. The sessions they started are the operator's from
    /// the next read of the rows on (`bot_work_kept`), and their
    /// registrations end at the next install of the ledger
    /// (`desk_end_left_threads`).
    pub(super) fn desk_threads_leave(
        &mut self,
        numbers: &[u64],
        close: super::seats::Close,
    ) -> Option<Vec<crate::latest_file::Written>> {
        // A thread's guest seats go with it (PRD bot-to-bot-talk 3).
        let guests: Vec<u64> = numbers
            .iter()
            .filter_map(|number| self.desk.threads.line(*number))
            .flat_map(|line| line.guests().filter_map(|guest| guest.seat_line()))
            .filter(|guest| !numbers.contains(guest))
            .collect();
        let joined: Vec<u64> = numbers.iter().copied().chain(guests).collect();
        let numbers = joined.as_slice();
        self.desk_away_gone(numbers);
        for number in numbers {
            self.desk.given_back.remove(number);
        }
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
            self.desk_seat_close(seat, close);
        }
        for number in numbers {
            self.desk.cleared.remove(number);
        }
        // A screen question still waiting in one of them is declined, so the
        // desktop host holding its request drops it (mission-156 takeover).
        let screens: Vec<(u64, String)> = numbers
            .iter()
            .filter_map(|&number| {
                let screen = self
                    .desk
                    .threads
                    .line(number)?
                    .ask
                    .as_ref()?
                    .screen
                    .clone()?;
                Some((number, screen))
            })
            .collect();
        for (thread, id) in screens {
            self.desk_screen_settled(crate::model::ScreenAnswer {
                id,
                thread,
                allow: false,
                how: "gone",
            });
        }
        // Their conversation leaves the label worker and the record's lists
        // (PRD bot-thread-analysis D-14, B17), and their places the recent
        // place order.
        self.desk_label_gone(numbers);
        self.forget_thread_places(numbers);
        let waits = self.desk.threads.remove_all_written(numbers)?;
        self.drop_left_thread_desks();
        if self.desk_lays_bot_rows() {
            self.refresh_agent_lineage();
        }
        Some(waits)
    }

    /// Whether `id` names a bot this machine keeps.
    pub(in crate::runtime) fn desk_bot_live(&self, id: &str) -> bool {
        self.desk.bots.live(Some(id)).is_ok()
    }

    /// Whether `thread` is one of `bot`'s threads its room shows at the
    /// right: listed, not the bot's lasting conversation (the room's centre),
    /// and not leaving with a deleted bot.
    pub(in crate::runtime) fn desk_thread_place_live(&self, bot: &str, thread: u64) -> bool {
        self.desk.threads.line(thread).is_some_and(|line| {
            !line.is_conversation()
                && !self.desk.bots.leaving(line.bot.as_deref())
                && self.desk.bots.owner(line.bot.as_deref()) == bot
        })
    }

    /// Keeps what the window's room shows (`desk_front`) as its bot's right
    /// side (operator 2026-12-04). A side that shows a thread is that
    /// thread's bot's, whichever room the window named: a window that could
    /// not tell the thread's bot yet drew it in the room in front, and the
    /// side goes to the room the thread opens in (logged). A bot no longer
    /// kept keeps none. Saves and publishes the lane when it changed, and
    /// returns whether it did.
    pub(in crate::runtime) fn desk_bot_side_keep(
        &mut self,
        room: super::views::FrontPayload,
    ) -> bool {
        let super::views::FrontPayload {
            bot: named,
            thread,
            session,
            from,
            tab,
            ..
        } = room;
        let shown = thread.or(from);
        let bot = shown
            .and_then(|number| self.desk.threads.line(number))
            .map_or(named.as_str(), |line| {
                self.desk.bots.owner(line.bot.as_deref())
            })
            .to_owned();
        if bot != named {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.side_bot_moved",
                "named": named, "bot": bot, "thread": shown,
            }));
        }
        if let Err(code) = self.desk.bots.live(Some(&bot)) {
            return super::refused(code);
        }
        let lane = &mut self.desk.stored.lane;
        let before = lane.bot_sides.get(&bot).cloned();
        lane.change_side(bot.clone(), |side| {
            side.stand(thread, session, from, tab.unwrap_or_default());
        });
        if lane.bot_sides.get(&bot) == before.as_ref() {
            return false;
        }
        self.save_desk();
        self.compose_desk();
        true
    }

    /// At the start, once the bots and the threads are read: the side of a
    /// bot this machine no longer keeps (one an older Hide deleted, or the
    /// read of the bots dropped) goes, so there are never more sides than
    /// live bots, and so does a thread that left while Hide was stopped. A
    /// list of bots that could not be read lets none go.
    pub(in crate::runtime) fn desk_sides_settle(&mut self) {
        if self.desk.bots.unreadable.is_some() {
            return;
        }
        let bots = &self.desk.bots;
        let sides = &mut self.desk.stored.lane.bot_sides;
        let before = sides.len();
        sides.retain(|bot, _| bots.live(Some(bot)).is_ok());
        let gone = before - sides.len();
        if gone > 0 {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.sides_of_gone_bots",
                "dropped": gone,
            }));
            self.save_desk();
        }
        self.desk_sides_drop_gone_threads();
    }

    /// A thread that left (deleted, cancelled or swept) leaves every bot
    /// room's right side with it, as it takes its desk
    /// (`drop_left_thread_desks`, which runs this).
    pub(super) fn desk_sides_drop_gone_threads(&mut self) {
        if self.desk.threads.unreadable() {
            return;
        }
        let before = self.desk.stored.lane.clone();
        let threads = &self.desk.threads;
        self.desk
            .stored
            .lane
            .drop_side_threads(|number| threads.line(number).is_some());
        if self.desk.stored.lane != before {
            self.save_desk();
        }
    }

    /// A delete's last step, once its threads, Memory, folder and picture
    /// are gone: its record goes.
    pub(super) fn desk_bot_deleted(&mut self, id: &str) -> bool {
        let list = &mut self.desk.bots.list;
        let before = list.bots.len();
        list.bots.retain(|bot| !(bot.id == id && bot.deleting));
        if list.bots.len() == before {
            return false;
        }
        self.desk.bots.memory_problems.remove(id);
        self.desk_bots_save();
        crate::diagnostic!(json!({"component": "desk", "kind": "desk.bot_deleted", "bot": id}));
        false
    }

    /// Whether this machine's `path` is Desk's folder or inside it, where
    /// every bot's folder is (B31): compared name by name after `.` and `..`
    /// are read, against the folder as given and with its links followed.
    /// The one check every way of registering a project of this machine
    /// asks; another machine's folder of the same spelling is its own.
    pub(in crate::runtime) fn desk_folder_holds(&self, path: &str) -> bool {
        let path = lexical(path);
        self.desk.bots.spellings.iter().any(|desk| {
            path == *desk
                || path
                    .strip_prefix(desk.as_str())
                    .is_some_and(|rest| rest.starts_with('/') || desk.ends_with('/'))
        })
    }

    /// The bots as `desk.bots` shows them, the default first.
    pub(super) fn desk_bots_snapshot(&self) -> Vec<DeskBotSnapshot> {
        let mut threads = std::collections::HashMap::<&str, u32>::new();
        for line in self
            .desk
            .threads
            .listed()
            .filter(|line| !line.is_conversation())
        {
            *threads
                .entry(self.desk.bots.owner(line.bot.as_deref()))
                .or_default() += 1;
        }
        // Every live session the bot's threads started, which keep running
        // after a delete (B28): the threads' own counts, summed by bot.
        let mut running = std::collections::HashMap::<&str, u32>::new();
        for (thread, count) in self.desk_running_by_thread() {
            if let Some(line) = self.desk.threads.line(thread) {
                *running
                    .entry(self.desk.bots.owner(line.bot.as_deref()))
                    .or_default() += count;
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
                profile: own.profile,
                selection: self.desk_box_selection(&bot.id),
                project: bot.project.as_ref().map(|project| DeskBotProject {
                    id: project.id.clone(),
                    name: project.name.clone(),
                    gone: self.desk.projects.holds(&project.id),
                }),
                words: bot.words.clone(),
                answer_style: bot.answer_style.clone(),
                memory: bot.memory,
                memory_problem: self.desk.bots.memory_problems.get(&bot.id).copied(),
                threads: threads.get(bot.id.as_str()).copied().unwrap_or(0),
                running: running.get(bot.id.as_str()).copied().unwrap_or(0),
                role: bot.role(),
                talk_limit: bot.talk_limit(),
            })
            .collect()
    }

    /// Each live bot's threads for `desk_threads.bots`, from the section's
    /// 내 차례, 읽을 것 and 작업 중 threads (`asking`, `reads`, `active`),
    /// which its dots and counts read and nothing else, so a dot always has
    /// its line on a list (none while Hide Bot is off, which calls no one),
    /// and the rows' window: lines before `newest` are older than the
    /// section's rows; its room's 개요 parts read every line of it
    /// (`overview.rs`).
    pub(super) fn desk_bot_threads(
        &self,
        asking: &[u64],
        reads: &[u64],
        active: &[u64],
        newest: usize,
    ) -> Vec<DeskBotThreads> {
        let mut by_bot: Vec<DeskBotThreads> = self
            .desk
            .bots
            .list
            .live()
            .map(|bot| DeskBotThreads {
                bot: bot.id.clone(),
                desk: super::conversation::number(Some(&bot.id)).expect("live bot id"),
                ..DeskBotThreads::default()
            })
            .collect();
        let mut parts_by_bot: Vec<super::overview::Parts> =
            by_bot.iter().map(|_| Default::default()).collect();
        let mut outside_by_bot: Vec<super::overview::Outside> =
            by_bot.iter().map(|_| Default::default()).collect();
        // A place's newest talk is named by the title its thread's row shows.
        let ai = self.agent_summary();
        // Each thread's bot, by its place in `by_bot`.
        let mut owners: HashMap<u64, usize> = HashMap::new();
        // What was written from outside stands in 외부 대화, and beside it
        // in 내 차례 alone (bot contract B17).
        let mut away: std::collections::HashSet<u64> = std::collections::HashSet::new();
        // The lines the section's lists were read from: a leaving bot's are not there.
        let shown = self
            .desk
            .threads
            .listed()
            .filter(|line| !self.desk.bots.leaving(line.bot.as_deref()));
        // The list's lines, counted as `newest` counts them.
        let mut at = 0;
        for line in shown {
            let owner = self.desk.bots.owner(line.bot.as_deref());
            let Some(index) = by_bot.iter().position(|entry| entry.bot == owner) else {
                continue;
            };
            owners.insert(line.number, index);
            if line.source.is_some() {
                away.insert(line.number);
            }
            let entry = &mut by_bot[index];
            entry.rows_rev = entry.rows_rev.max(self.desk.threads.rev(line.number));
            // A source conversation counts in its bot's dot, groups and
            // revision, but stands in none of the section's rows (mission-156,
            // E3). What was written from outside is a row and counts in its
            // place (bot contract B17); with the hotkey's conversations it
            // stands in the 스레드 tab and counts in its project parts, whose
            // press filters that list (mission-168 T1).
            outside_by_bot[index].add(line, ai);
            // The 스레드 tab's `거르기` counts by where each was opened, the
            // hotkey's conversations among what came from outside, and by
            // the project each worked in, every one the tab lists.
            let opened = &mut entry.opened;
            if line.source != Some(crate::model::DeskThreadSource::Conversation) {
                parts_by_bot[index].add(line);
            }
            match line.source {
                Some(crate::model::DeskThreadSource::Conversation) => {}
                Some(_) => opened.outside = opened.outside.saturating_add(1),
                None if matches!(
                    line.opener,
                    crate::model::DeskThreadOpener::Automation { .. }
                ) =>
                {
                    opened.automation = opened.automation.saturating_add(1);
                }
                None => opened.room = opened.room.saturating_add(1),
            }
            if line.lasting() {
                continue;
            }
            entry.more |= at < newest;
            at += 1;
            if line.source.is_none() {
                entry.listed = entry.listed.saturating_add(1);
            }
        }
        let filters = &self.desk.stored.lane.bot_filters;
        let standing = self.delivery_tool_connections().unwrap_or_default();
        for (entry, outside) in by_bot.iter_mut().zip(outside_by_bot) {
            (entry.outside, entry.outside_more) =
                outside.compose(|id| standing.iter().any(|one| one == id));
        }
        for (index, (entry, parts)) in by_bot.iter_mut().zip(parts_by_bot).enumerate() {
            let own = |number: u64| owners.get(&number) == Some(&index);
            entry.counts = crate::model::DeskThreadCounts {
                asking: super::threads::desk_thread_counts(asking, &[], &[], own).asking,
                ..super::threads::desk_thread_counts(&[], reads, active, |number| {
                    own(number) && !away.contains(&number)
                })
            };
            entry.unread = reads.iter().any(|number| own(*number));
            entry.outside_unread = reads
                .iter()
                .any(|number| own(*number) && away.contains(number));
            entry.turn = entry.counts.asking > 0;
            let start = self
                .desk
                .bots
                .list
                .get(&entry.bot)
                .and_then(|bot| bot.project.as_ref())
                .map(|project| (project.id.as_str(), project.name.as_str()));
            let picked = match filters.get(&entry.bot) {
                Some(crate::model::DeskBotFilter::Project { id }) => Some(id.as_str()),
                Some(crate::model::DeskBotFilter::NoProject) | None => None,
            };
            (entry.parts, entry.parts_more) =
                parts.compose(start, picked, &self.desk.projects, self.agent_summary());
        }
        by_bot
    }
}

/// The context of `workspace`'s own folder, the checkout at its path: none
/// while the catalog lists no such checkout.
fn project_context(
    workspace: &crate::model::WorkspaceSnapshot,
) -> Option<crate::workspace_control::Context> {
    let checkout = workspace
        .checkouts
        .iter()
        .find(|checkout| checkout.path == workspace.path)?;
    Some(crate::workspace_control::Context {
        device_id: workspace.device_id.clone(),
        workspace_id: workspace.id.clone(),
        checkout_id: checkout.id.clone(),
        checkout_path: checkout.path.clone(),
    })
}

#[cfg(test)]
mod tests;
