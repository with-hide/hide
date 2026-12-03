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
use crate::latest_file::{LatestFile, read_capped};
use crate::model::{
    DESK_BOT_NAME_CHARS, DESK_BOT_WORDS_BYTES, DESK_BOTS_MAX, DeskAttachment, DeskBotLook,
    DeskSelection,
};

/// The default bot's id: every thread that names no bot is its (D-16).
pub(crate) const DEFAULT_BOT: &str = "hide";
/// The default bot's first name (D-16); the operator may rename it.
pub(crate) const DEFAULT_NAME: &str = "Hide";

const SCHEMA_VERSION: u32 = 1;
/// The file's cap: [`DESK_BOTS_MAX`] bots of words at their cap, with room.
const READ_CAP: u64 = 2 * 1024 * 1024;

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
    /// What its room's box has picked for the next post; the default bot's
    /// is `desk.json`'s `selection`, and its own stays empty.
    #[serde(default)]
    pub selection: DeskSelection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<BotProject>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    #[serde(default)]
    pub memory: bool,
    #[serde(default)]
    pub at_ms: u64,
    /// Its delete started and has not finished: its threads, Memory and
    /// folder are going, and a start that finds it finishes the delete.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleting: bool,
}

impl Bot {
    pub(crate) fn is_default(&self) -> bool {
        self.id == DEFAULT_BOT
    }

    /// Its face as every screen draws it: the one picked, else its name's.
    pub(crate) fn face(&self) -> DeskBotLook {
        self.look
            .unwrap_or_else(|| DeskBotLook::of_name(&self.name))
    }

    /// The selection a post leaves behind: the bot's own agent, model and
    /// effort again (D-10, B8).
    pub(crate) fn own_selection(&self) -> DeskSelection {
        DeskSelection {
            agent: self.agent,
            model: self.model.clone(),
            effort: self.effort.clone(),
        }
    }
}

/// The folder bot `bot`'s threads run in and its Memory is kept for
/// (D-17), under Desk's folder `desk`: the default bot's is the one Hide Bot
/// always ran in, so its threads' stored sessions load there.
pub(crate) fn bot_dir(desk: &Path, bot: &str) -> PathBuf {
    if bot == DEFAULT_BOT {
        hide_desk::adapter::work_dir(desk)
    } else {
        hide_kit::layout::desk_bot_dir(desk, bot)
    }
}

/// Makes a made bot's folder, owner-only. It sits under Desk's folder in the
/// core's state folder, beside the thread store, so the core keeps it.
pub(crate) fn make_folder(folder: &Path) -> Result<(), String> {
    hide_platform::fs::private::create_dir_all(folder)
        .map_err(|error| format!("its folder could not be made: {error}"))
}

/// Whether a made bot's folder was ever made.
pub(crate) fn folder_made(folder: &Path) -> bool {
    folder.is_dir()
}

/// Removes a bot's picture from Desk's sent files; one already gone is
/// removed.
pub(crate) fn remove_photo(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("its photo could not be removed: {error}"))
        }
        _ => Ok(()),
    }
}

/// Removes a deleted bot's picture, then its folder with everything its
/// sessions left there; what is already gone is removed.
pub(crate) fn remove_files(folder: &Path, photo: Option<&Path>) -> Result<(), String> {
    if let Some(photo) = photo {
        remove_photo(photo)?;
    }
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("its folder could not be removed: {error}"))
        }
        _ => Ok(()),
    }
}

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
}

impl BotList {
    /// The list of a machine that has only ever had Hide Bot: the default
    /// bot, on the model and effort `stored`'s box chose for the agent it
    /// runs (B30). Its agent and its box stay `desk.json`'s
    /// (`settings.default_agent`, `selection`), which an older Hide reads
    /// too, so its record keeps neither.
    pub(crate) fn of(stored: &Stored) -> Self {
        let selection = &stored.selection;
        let agent = stored.settings.default_agent.or(selection.agent);
        let chosen = agent.is_some() && agent == selection.agent;
        let model = chosen.then(|| selection.model.clone()).flatten();
        let effort = chosen.then(|| selection.effort.clone()).flatten();
        Self {
            next_id: 1,
            first_thread: None,
            bots: vec![Bot {
                id: DEFAULT_BOT.to_owned(),
                name: DEFAULT_NAME.to_owned(),
                look: None,
                photo: None,
                agent: None,
                model,
                effort,
                selection: DeskSelection::default(),
                project: None,
                words: String::new(),
                memory: false,
                at_ms: 0,
                deleting: false,
            }],
        }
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
        bot.filter(|bot| self.get(bot).is_some())
            .unwrap_or(DEFAULT_BOT)
    }

    /// Holds a read list to what this build keeps: the default bot first
    /// (made from `stored` if it is missing), one record per id, names and
    /// words within their caps, and at most [`DESK_BOTS_MAX`] bots besides
    /// the ones being deleted.
    fn settle(&mut self, stored: &Stored) {
        let mut seen = std::collections::HashSet::new();
        self.bots
            .retain(|bot| !bot.id.is_empty() && seen.insert(bot.id.clone()));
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
        default.agent = None;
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
            if bot.words.len() > DESK_BOT_WORDS_BYTES {
                bot.words = crate::desk::cut_text(&bot.words, DESK_BOT_WORDS_BYTES);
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

fn encode(list: &BotList) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&File {
        schema_version: SCHEMA_VERSION,
        value: list,
    })
    .map_err(|error| format!("could not be encoded: {error}"))
}

/// Reads the list, each bot on its own: a bot whose agent this build does
/// not speak with (one Hide stopped supporting, or a newer build's) keeps
/// the rest of its settings with no agent; a bot that does not read at all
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
    let entries = match file.get_mut("bots").map(Value::take) {
        Some(Value::Array(entries)) => entries,
        _ => return Err("holds no list of bots".to_owned()),
    };
    let total = entries.len();
    let bots: Vec<Bot> = entries
        .into_iter()
        .map(|mut entry| {
            let unknown = |value: Option<&Value>| {
                value
                    .and_then(Value::as_str)
                    .is_some_and(|id| AdapterId::parse(id).is_none())
            };
            if unknown(entry.get("agent")) {
                entry["agent"] = Value::Null;
            }
            if let Some(selection) = entry.get_mut("selection").and_then(Value::as_object_mut)
                && unknown(selection.get("agent"))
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

/// `bots.json`'s writer, kept by the runtime; every write runs on its save
/// thread, never under the lock.
pub(crate) struct BotStore {
    file: LatestFile<BotList>,
}

impl BotStore {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            file: LatestFile::new(path, "hide-desk-bots-save", "desk", "desk_bots", encode),
        }
    }

    pub(crate) fn save(&self, list: BotList) {
        self.file.save(list);
    }
}

#[cfg(test)]
pub(crate) fn encode_for_test(list: &BotList) -> Vec<u8> {
    encode(list).expect("encodes")
}

#[cfg(test)]
mod tests;
