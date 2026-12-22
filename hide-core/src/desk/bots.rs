//! Hide Bot's bots on disk (PRD Hide Bot 2 D-06, D-09, D-16, D-36, ADR 0066
//! Bots): `desk/bots.json` holds every bot of this machine, the default bot
//! first, each with its name, face, agent, default project, always-added
//! words and Memory switch, and the selection its room's box holds.
//!
//! The file is beside `desk.json` and outside it, so an older Hide neither
//! reads nor removes it: a downgrade leaves the bots as they were and an
//! upgrade finds them again. A thread names its bot in its own line and file
//! (`thread_store`), and no name is the default bot, so the threads an older
//! Hide made, and every thread from before many bots, are the default bot's
//! with their numbers, and no thread is ever written again to move it (B30).
//! The first start of this build makes the default bot from `desk.json`'s
//! choice of agent, model and effort, which `desk.json` keeps as it was for
//! an older Hide.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{AdapterId, Stored};
use crate::latest_file::read_capped;
use crate::model::{
    DESK_BOT_NAME_CHARS, DESK_BOT_WORDS_BYTES, DESK_BOTS_MAX, DeskAttachment, DeskBotLook,
    DeskSelection,
};

/// The default bot's id: every thread that names no bot is its (D-16).
pub(crate) const DEFAULT_BOT: &str = "hide";
/// The default bot's first name (D-16); the operator may rename it.
pub(crate) const DEFAULT_NAME: &str = "Hide";
const MADE_BOT_PREFIX: char = 'b';

pub(crate) fn made_id(number: u64) -> String {
    format!("{MADE_BOT_PREFIX}{number}")
}

/// The canonical decimal spelling a made bot receives, and one folder name.
pub(crate) fn made_number(id: &str) -> Option<u64> {
    let decimal = id.strip_prefix(MADE_BOT_PREFIX)?;
    if !matches!(decimal.as_bytes().first(), Some(b'1'..=b'9')) {
        return None;
    }
    decimal
        .parse()
        .ok()
        .filter(|&id| id < hide_kit::layout::DESK_CONVERSATION_BASE)
}

pub(crate) fn checked_conversation_number(bot: Option<&str>) -> Option<u64> {
    let id = match bot {
        None | Some(DEFAULT_BOT) => 0,
        Some(id) => made_number(id)?,
    };
    Some(hide_kit::layout::DESK_CONVERSATION_BASE + id)
}

const SCHEMA_VERSION: u32 = 1;
/// The file's cap, both ends (review round 1): a read takes no more, and a
/// change whose list could be more is refused before it is made
/// ([`BotList::encoded_bound`]).
pub(crate) const READ_CAP: u64 = 2 * 1024 * 1024;
/// The records the file keeps, live bots and bots being deleted together:
/// [`DESK_BOTS_MAX`] live ones, and as many again whose delete has not
/// finished, past which no bot is made until one does.
pub(crate) const RECORDS_MAX: usize = 2 * DESK_BOTS_MAX;

/// The Memory a bot's folder keeps (D-17): the project it was turned on as,
/// once its folder was found to be its own project, and then used as it is
/// by every switch, delete and read, wherever the folder's path later
/// resolves (review round 1).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct BotMemory {
    pub id: String,
    pub root: String,
}

impl BotMemory {
    /// The Memory project it is, on this machine's node `node`: the one it
    /// was turned on as, never its folder's path read again.
    pub(crate) fn identity(
        &self,
        node: &crate::node::NodeId,
    ) -> Result<hide_project::ProjectIdentity, String> {
        let root = hide_platform::path::from_wire(&self.root).map_err(|error| error.to_string())?;
        Ok(hide_project::ProjectIdentity {
            id: self.id.clone(),
            checkout_root: root.clone(),
            root,
            device_id: node.as_str().to_owned(),
            kind: hide_project::ProjectKind::Folder,
        })
    }
}

/// A bot's default project (D-15): the registered Project's id, with the
/// name and folder it had when it was picked, so a Project that is gone
/// still says which it was.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct BotProject {
    pub id: String,
    pub name: String,
    pub path: String,
}

/// One bot (D-09): its settings and the selection its box holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Bot {
    pub id: String,
    pub name: String,
    /// The face the operator picked; none reads it from the name (B6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<DeskBotLook>,
    /// The picture given as its face, a file hided keeps among Desk's sent
    /// files; it goes with the bot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<DeskAttachment>,
    /// What a new post takes unless its box picks another (D-10); none on
    /// the default bot, whose agent is `desk.json`'s default agent.
    #[serde(default)]
    pub agent: Option<AdapterId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The agent's profile by id; none for its built-in one (mission-132).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// What its room's box has picked for the next post; the default bot's
    /// is `desk.json`'s `selection`, and its own stays empty.
    #[serde(default)]
    pub selection: DeskSelection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<BotProject>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// How it answers (`답변 스타일`, mission-181): the operator's own words,
    /// added to the default its sessions are told and winning where they
    /// differ; empty is the default alone, as a book an older Hide wrote
    /// reads. Only this bot is told it, never another or the `@` menu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer_style: String,
    #[serde(default)]
    pub memory: bool,
    /// How many times bots may call each other in a talk that starts in its
    /// room (PRD bot-to-bot-talk 3, 봇 설정), 0 to
    /// [`TALK_LIMIT_MAX`](crate::desk::thread_store::talk::TALK_LIMIT_MAX);
    /// none is the default, so a book an older Hide wrote reads as it, and
    /// an older Hide reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk_limit: Option<u8>,
    #[serde(default)]
    pub at_ms: u64,
    /// Its delete started and has not finished: its threads, Memory and
    /// folder are going, and a start that finds it finishes the delete.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleting: bool,
    /// The threads its delete takes, written with `deleting` before any of
    /// them goes: an older Hide that wrote a thread again without its bot
    /// leaves it here, so the delete takes the same threads and no other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_project: Option<BotMemory>,
    /// The window's key for the create that made it, so a create sent
    /// again, before or after a restart, answers this bot (B52).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
}

impl Bot {
    /// Its own Memory while that is on: what its new sessions are given and
    /// its seat's `<bot>:m<n>` cards are read from.
    pub(crate) fn own_memory(&self) -> Option<&BotMemory> {
        self.memory_project.as_ref().filter(|_| self.memory)
    }

    pub(crate) fn is_default(&self) -> bool {
        self.id == DEFAULT_BOT
    }

    /// Its count of calls between bots in a talk of its room (PRD
    /// bot-to-bot-talk 3): its own, else the default.
    pub(crate) fn talk_limit(&self) -> u8 {
        self.talk_limit
            .unwrap_or(crate::desk::thread_store::talk::TALK_LIMIT_DEFAULT)
    }

    /// Its role as another bot and the `@` menu read it: its words' first
    /// sentence (PRD bot-to-bot-talk 3).
    pub(crate) fn role(&self) -> Option<String> {
        crate::desk::thread_store::talk::role_line(
            &self.words,
            crate::desk::thread_store::talk::ROLE_CHARS,
        )
    }

    /// Its face as every screen draws it: the one picked, else its name's.
    pub(crate) fn face(&self) -> DeskBotLook {
        self.look
            .unwrap_or_else(|| DeskBotLook::of_name(&self.name))
    }

    /// The most bytes its record takes in the file, its texts as escaped.
    pub(crate) fn encoded_bound(&self) -> usize {
        let texts = [
            Some(self.id.as_str()),
            Some(self.name.as_str()),
            Some(self.words.as_str()),
            Some(self.answer_style.as_str()),
            self.model.as_deref(),
            self.effort.as_deref(),
            self.profile.as_deref(),
            self.selection.model.as_deref(),
            self.selection.effort.as_deref(),
            self.selection.profile.as_deref(),
            self.intent.as_deref(),
        ];
        let project = self.project.as_ref().map_or(0, |project| {
            json_text(&project.id) + json_text(&project.name) + json_text(&project.path)
        });
        let photo = self
            .photo
            .as_ref()
            .map_or(0, |photo| json_text(&photo.name) + json_text(&photo.path));
        let memory = self
            .memory_project
            .as_ref()
            .map_or(0, |memory| json_text(&memory.id) + json_text(&memory.root));
        RECORD_FIELDS
            + texts.into_iter().flatten().map(json_text).sum::<usize>()
            + project
            + photo
            + memory
            + NUMBER * self.threads.len()
    }

    /// The selection a post leaves behind: the bot's own agent, its
    /// profile, model and effort again (D-10, B8).
    pub(crate) fn own_selection(&self) -> DeskSelection {
        DeskSelection {
            agent: self.agent,
            model: self.model.clone(),
            effort: self.effort.clone(),
            profile: self.profile.clone(),
        }
    }
}

/// Desk's folder as the machine spells it, links followed, so a project
/// path that reaches it another way is still known as its (B31): before
/// the folder is made, its nearest folder that is there, with the rest
/// after it; none when no part of it is there.
pub(crate) fn canonical_folder(desk: &Path) -> Option<PathBuf> {
    let mut rest = Vec::new();
    let mut at = desk;
    loop {
        if let Ok(found) = hide_platform::fs::identity::canonical(at) {
            return Some(rest.iter().rev().fold(found, |path, name| path.join(name)));
        }
        rest.push(at.file_name()?);
        at = at.parent()?;
    }
}

/// Why a made bot's folder is not one to use.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FolderRefused {
    /// A link, not a folder, or another account's, at the bots' folder or
    /// the bot's: another folder's, which a bot never makes, uses or
    /// removes anything in.
    NotOwn(String),
    Failed(String),
}

/// A made bot's own folder under Desk. With `make`, missing folders are
/// made owner-only. Without it, a missing folder returns none.
pub(crate) fn bot_folder(
    desk: &Path,
    bot: &str,
    make: bool,
) -> Result<Option<PathBuf>, FolderRefused> {
    owned_folder(desk, &folder_names(bot)?, make)
}

/// The seat's working folder, named under the runtime lock and checked
/// on the spawn worker before a pane is opened there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct WorkFolder {
    desk: PathBuf,
    pub(crate) bot: String,
}

impl WorkFolder {
    pub(crate) fn new(desk: PathBuf, bot: String) -> Self {
        Self { desk, bot }
    }

    pub(crate) fn path(&self) -> Option<PathBuf> {
        let mut path = self.desk.clone();
        path.extend(work_names(&self.bot).ok()?);
        Some(path)
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        match work_names(&self.bot).and_then(|names| owned_folder(&self.desk, &names, false)) {
            Ok(Some(_)) => Ok(()),
            failure => {
                let reason = match failure {
                    Err(FolderRefused::NotOwn(_)) => "not_owned",
                    Err(FolderRefused::Failed(_)) => "unreadable",
                    _ => "missing",
                };
                crate::diagnostic!(serde_json::json!({
                    "component": "desk", "kind": "desk.work_folder_refused",
                    "bot": self.bot, "reason": reason,
                }));
                Err(crate::coordination::FOLDER_GONE.into())
            }
        }
    }
}

/// The seat, its Memory and its mission workers use the same folder.
fn work_names(bot: &str) -> Result<Vec<&str>, FolderRefused> {
    if bot == DEFAULT_BOT {
        Ok(vec![hide_desk::adapter::WORK_FOLDER])
    } else {
        Ok(folder_names(bot)?.into())
    }
}

pub(crate) fn memory_folder(desk: &Path, bot: &str) -> Result<Option<PathBuf>, FolderRefused> {
    owned_folder(desk, &work_names(bot)?, true)
}

/// Every name below Desk must belong to this account and be a folder with
/// no link, so a different folder can never lend a bot its identity.
fn owned_folder(desk: &Path, names: &[&str], make: bool) -> Result<Option<PathBuf>, FolderRefused> {
    hide_platform::fs::below::dir_below(desk, names, make).map_err(FolderRefused::of)
}

/// The names from Desk's folder to made bot `bot`'s, as the layout names
/// them; the default bot's folder is Desk's own and no made bot's.
fn folder_names(bot: &str) -> Result<[&str; 2], FolderRefused> {
    if made_number(bot).is_none() {
        return Err(FolderRefused::Failed("invalid made bot id".to_owned()));
    }
    Ok([hide_kit::layout::DESK_BOTS_FOLDER, bot])
}

impl FolderRefused {
    /// A name refused below Desk's folder is not the bot's; any other
    /// failure is one to try again.
    fn of(error: std::io::Error) -> Self {
        if hide_platform::fs::below::is_refusal(&error) {
            Self::NotOwn(error.to_string())
        } else {
            Self::Failed(error.to_string())
        }
    }
}

/// Removes a bot's picture, a file directly in Desk's sent files `files`;
/// a path anywhere else is no bot's and stays. One already gone is removed.
pub(crate) fn remove_photo(files: &Path, path: &Path) -> Result<(), String> {
    if path.parent() != Some(files) || path.file_name().is_none() {
        return Err("its photo is not among Desk's sent files".to_owned());
    }
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("its photo could not be removed: {error}"))
        }
        _ => Ok(()),
    }
}

/// Removes made bot `bot`'s folder under Desk's folder `desk`, with
/// everything its sessions left there, only when it is the bot's own: the
/// bots' folder and the bot's are each judged a folder and no link, and the
/// bot's is removed through the open bots' folder reached from Desk's, so
/// a link swapped in at either name never takes anything outside Desk's
/// folder (`hide_platform::fs::below`). One that is not the bot's own is
/// left with what it holds, as is the default bot's, which is Desk's own;
/// one already gone is removed.
pub(crate) fn remove_folder(desk: &Path, bot: &str) -> Result<(), FolderRefused> {
    let names = folder_names(bot)?;
    hide_platform::fs::below::remove_dir_below(desk, &names).map_err(FolderRefused::of)
}

/// The most bytes `text` takes as a JSON string: serde_json escapes a
/// quote, a backslash and each control character, and nothing else.
fn json_text(text: &str) -> usize {
    2 + text
        .bytes()
        .map(|byte| match byte {
            b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 0x08 | 0x0c => 2,
            0..=0x1f => 6,
            _ => 1,
        })
        .sum::<usize>()
}

/// Every key, number, mark and punctuation of one record, with room.
const RECORD_FIELDS: usize = 1024;
/// A thread number and its comma, at most.
const NUMBER: usize = 21;

/// Every bot, the default first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct BotList {
    /// The number the next made bot's id takes (`b<n>`); it only grows, so
    /// a deleted bot's id never names another (B15).
    pub next_id: u64,
    /// The thread number the first made bot's first thread could take: a
    /// line from at least it that names no bot may be one an older Hide
    /// rewrote, whose bot its file still names (`thread_store::restore`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_thread: Option<u64>,
    pub bots: Vec<Bot>,
    /// How far `desk.json`'s default agent, the copy of the default bot's
    /// agent an older Hide reads, was written (B8); none in a list written
    /// before it was kept, read as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<DefaultCopy>,
}

/// How far the copy of the default bot's agent in `desk.json` was written:
/// its record is saved first, then what the copy is changing to, then the
/// copy, then that the copy was written, so a start tells a write of this
/// build that a stop cut short from a change an older Hide made (B8).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DefaultCopy {
    /// What the copy named when this build last wrote or read it.
    #[serde(default)]
    pub copied: Option<AdapterId>,
    /// What this build is writing to the copy now, kept before it writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copying: Option<Copying>,
}

/// The agent the copy is being changed to, none clearing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Copying {
    pub agent: Option<AdapterId>,
}

impl DefaultCopy {
    /// Whether `named`, what the copy names now, is what this build wrote
    /// there or was writing; otherwise an older Hide changed it.
    pub(crate) fn wrote(&self, named: Option<AdapterId>) -> bool {
        named == self.copied || self.copying.is_some_and(|copying| copying.agent == named)
    }
}

impl BotList {
    /// The list of a machine that has only ever had Hide Bot: the default
    /// bot on `desk.json`'s default agent, else the one its box last picked,
    /// with the model and effort the box picked for that agent, together
    /// (B8, B30), so a post's one-off pick after it never becomes them. Its
    /// box stays `desk.json`'s `selection`, which an older Hide reads too,
    /// and the copy of its agent there is as `stored` has it.
    pub(crate) fn of(stored: &Stored) -> Self {
        let selection = &stored.selection;
        let agent = stored.settings.default_agent.or(selection.agent);
        let chosen = agent.is_some() && agent == selection.agent;
        let within = |value: &Option<String>| {
            value
                .clone()
                .filter(|value| value.len() <= crate::model::DESK_BOT_VALUE_BYTES)
        };
        let model = chosen.then(|| within(&selection.model)).flatten();
        let effort = chosen.then(|| within(&selection.effort)).flatten();
        Self {
            next_id: 1,
            first_thread: None,
            copy: Some(DefaultCopy {
                copied: stored.settings.default_agent,
                copying: None,
            }),
            bots: vec![Bot {
                id: DEFAULT_BOT.to_owned(),
                name: DEFAULT_NAME.to_owned(),
                look: None,
                photo: None,
                agent,
                model,
                effort,
                profile: None,
                selection: DeskSelection::default(),
                project: None,
                words: String::new(),
                answer_style: String::new(),
                memory: false,
                talk_limit: None,
                at_ms: 0,
                deleting: false,
                threads: Vec::new(),
                memory_project: None,
                intent: None,
            }],
        }
    }

    /// The most bytes the file takes, every record's own bound and the
    /// list's, its copy's within the 256: a change that would pass
    /// [`READ_CAP`] is refused before it is made, so a list a start cannot
    /// read is never written.
    pub(crate) fn encoded_bound(&self) -> usize {
        256 + self.bots.iter().map(Bot::encoded_bound).sum::<usize>()
    }

    pub(crate) fn get(&self, id: &str) -> Option<&Bot> {
        self.bots.iter().find(|bot| bot.id == id)
    }

    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut Bot> {
        self.bots.iter_mut().find(|bot| bot.id == id)
    }

    /// The bots not being deleted, the default first.
    pub(crate) fn live(&self) -> impl Iterator<Item = &Bot> {
        self.bots.iter().filter(|bot| !bot.deleting)
    }

    /// The bot thread `bot` belongs to: one no live bot of this list has,
    /// a bot an older or newer build named or one a delete has not reached,
    /// is the default bot's, so a thread is never left without a room.
    pub(crate) fn owner<'a>(&'a self, bot: Option<&'a str>) -> &'a str {
        bot.filter(|bot| self.get(bot).is_some() || crate::desk::thread_store::away::is_away(bot))
            .unwrap_or(DEFAULT_BOT)
    }

    /// Holds a read list to what this build keeps: the default bot first
    /// (made from `stored` if it is missing), one record per id, names and
    /// words within their caps, and at most [`DESK_BOTS_MAX`] bots besides
    /// the ones being deleted.
    fn settle(&mut self, stored: &Stored) {
        let mut seen = std::collections::HashSet::new();
        let mut invalid = 0;
        let mut next_id = self.next_id.max(1);
        self.bots.retain(|bot| {
            if !bot.is_default() {
                let Some(number) = made_number(&bot.id) else {
                    invalid += 1;
                    return false;
                };
                next_id = next_id.max(number.saturating_add(1));
            }
            seen.insert(bot.id.clone())
        });
        self.next_id = next_id;
        if invalid > 0 {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk_bots.invalid_ids",
                "dropped": invalid,
            }));
        }
        match self.bots.iter().position(Bot::is_default) {
            Some(0) => {}
            Some(at) => {
                let default = self.bots.remove(at);
                self.bots.insert(0, default);
            }
            None => self.bots.insert(0, Self::of(stored).bots.remove(0)),
        }
        let default = &mut self.bots[0];
        default.deleting = false;
        default.selection = DeskSelection::default();
        for bot in &mut self.bots {
            bot.name = cut_chars(bot.name.trim(), DESK_BOT_NAME_CHARS);
            if bot.name.is_empty() {
                bot.name = if bot.is_default() {
                    DEFAULT_NAME.to_owned()
                } else {
                    bot.id.clone()
                };
            }
            for words in [&mut bot.words, &mut bot.answer_style] {
                if words.len() > DESK_BOT_WORDS_BYTES {
                    *words = crate::desk::cut_text(words, DESK_BOT_WORDS_BYTES);
                }
            }
        }
        let mut live = 0;
        self.bots.retain(|bot| {
            if bot.deleting {
                return true;
            }
            live += 1;
            live <= DESK_BOTS_MAX
        });
        self.bots.truncate(RECORDS_MAX);
    }
}

fn cut_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[derive(Serialize, Deserialize)]
struct File<T> {
    schema_version: u32,
    #[serde(flatten)]
    value: T,
}

/// The file's bytes, never past the cap its read takes: a list the read
/// would refuse is not written, and the file before it stays.
pub(crate) fn encode(list: &BotList) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec(&File {
        schema_version: SCHEMA_VERSION,
        value: list,
    })
    .map_err(|error| format!("could not be encoded: {error}"))?;
    if bytes.len() as u64 > READ_CAP {
        return Err(format!(
            "is {} bytes, past the {READ_CAP} a read takes",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// Reads the list, each bot on its own: a bot keeps the agent it names
/// whether or not this build speaks with it (one Hide stopped supporting, a
/// newer build's, or one whose definition file is gone), since which kinds
/// are agents is known only at use; one that names a text that is no kind
/// at all keeps everything but that agent; a bot that does not read at all
/// is dropped alone and said in the log, never the whole list.
fn decode(bytes: &[u8]) -> Result<BotList, String> {
    let mut file: Value =
        serde_json::from_slice(bytes).map_err(|error| format!("could not be decoded: {error}"))?;
    let version = file.get("schema_version").and_then(Value::as_u64);
    if version != Some(u64::from(SCHEMA_VERSION)) {
        return Err(format!(
            "has schema version {version:?}, expected {SCHEMA_VERSION}"
        ));
    }
    let next_id = file.get("next_id").and_then(Value::as_u64).unwrap_or(1);
    let first_thread = file.get("first_thread").and_then(Value::as_u64);
    // A copy that does not read is none kept, so the start takes
    // `desk.json` as written.
    let copy = file
        .get_mut("copy")
        .map(Value::take)
        .and_then(|copy| serde_json::from_value(copy).ok());
    let entries = match file.get_mut("bots").map(Value::take) {
        Some(Value::Array(entries)) => entries,
        _ => return Err("holds no list of bots".to_owned()),
    };
    let total = entries.len();
    let bots: Vec<Bot> = entries
        .into_iter()
        .map(|mut entry| {
            let no_kind = |value: Option<&Value>| {
                value
                    .and_then(Value::as_str)
                    .is_some_and(|id| AdapterId::named(id).is_none())
            };
            if no_kind(entry.get("agent")) {
                entry["agent"] = Value::Null;
            }
            if let Some(selection) = entry.get_mut("selection").and_then(Value::as_object_mut)
                && no_kind(selection.get("agent"))
            {
                selection.insert("agent".to_owned(), Value::Null);
            }
            entry
        })
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .collect();
    if bots.len() < total {
        crate::diagnostic!(serde_json::json!({
            "component": "desk", "kind": "desk_bots.dropped",
            "dropped": total - bots.len(),
        }));
    }
    Ok(BotList {
        next_id,
        first_thread,
        bots,
        copy,
    })
}

/// What `bots.json` held at the core's start.
pub(crate) struct BotsRestored {
    pub list: BotList,
    /// Why the file could not be read: the bots stay the default one in
    /// memory, the file is left for the build that can read it, and no bot
    /// is made, changed or deleted.
    pub unreadable: Option<String>,
    /// The list was made or settled here and differs from the file: it is
    /// saved once the store is in place.
    pub changed: bool,
}

/// Reads `bots.json` before the lock, the default bot made from `stored`
/// (`desk.json`) on the first start of this build.
pub(crate) fn restore(path: &Path, stored: &Stored) -> BotsRestored {
    let read = read_capped(path, READ_CAP).and_then(|bytes| bytes.map(|b| decode(&b)).transpose());
    match read {
        Ok(Some(mut list)) => {
            let before = list.clone();
            list.settle(stored);
            let changed = list != before;
            BotsRestored {
                list,
                unreadable: None,
                changed,
            }
        }
        Ok(None) => BotsRestored {
            list: BotList::of(stored),
            unreadable: None,
            changed: true,
        },
        Err(reason) => {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk_bots.unreadable", "message": reason,
            }));
            BotsRestored {
                list: BotList::of(stored),
                unreadable: Some(reason),
                changed: false,
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn encode_for_test(list: &BotList) -> Vec<u8> {
    encode(list).expect("encodes")
}

#[cfg(test)]
mod tests;
