//! The Desk snapshot sections (PRD Desk 1차): `desk`, the room's agent,
//! conversation, approval cards and settings; `desk_live`, the reply being
//! written; `desk_jobs`, the sessions Desk started; and `desk_mentions`, the
//! `@` menu. The core decides every state here; the shell words them and
//! dispatches the actions.
//!
//! Each moves on its own, so a streamed chunk or a card's change never
//! resends the conversation.

use hide_desk::AdapterId;
#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The section: absent until Desk is installed in the daemon.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskSection"))]
pub struct DeskSnapshot {
    /// The default bot's selection (`bots[0].selection`), for a shell from
    /// before many bots.
    pub selection: DeskSelection,
    /// Every agent Desk can talk to, in the order the selector lists them.
    pub agents: Vec<DeskAgentSnapshot>,
    pub settings: DeskSettings,
    pub lane: DeskLane,
    /// This machine's bots (PRD Hide Bot 2 D-06, D-08), the default bot
    /// first and the others in the order they were made; a bot being
    /// deleted is left out.
    pub bots: Vec<DeskBotSnapshot>,
    /// This core keeps whether a message was spoken (`DeskThreadSend::spoken`),
    /// so a screen may send it; a core from before it sends none and a
    /// screen leaves the field out there.
    pub spoken_posts: bool,
    /// This core lets bots call bots and a person call another bot with
    /// `@` (PRD bot-to-bot-talk): a screen sends `DeskThreadSend::to` and
    /// `desk_talk_more` only then, since an older core refuses them.
    pub bot_talk: bool,
    /// The bots that take part in one thread at most, its lead among them
    /// ([`DESK_THREAD_BOTS_MAX`]), which a message may name as many of. A
    /// core from before it says none and takes two in a thread and one in a
    /// room.
    pub thread_bots: u8,
    /// The bots of the devices this one opens that run a Hide of their own
    /// (PRD bot-other-device), which the `@` menu lists after this machine's
    /// `bots`: by device, each device's in its own order, those that cannot
    /// be reached now included. Its `id` is what `DeskThreadSend::to` takes
    /// and what a thread names the bot by. Absent while there are none and
    /// from a core before them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub device_bots: Vec<DeskDeviceBot>,
}

/// A bot of another device, as the `@` menu lists it and as a thread it
/// takes part in names it (PRD bot-other-device): never its instructions,
/// its Memory or its projects.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskDeviceBot {
    /// `core:<device id>:bot:<its id there>`: what `lead`, `participants`,
    /// a reply's `bot`, a call's `to`, an ask's `asker` and a send's `to`
    /// name it by.
    pub id: String,
    pub device_id: String,
    /// The device's name, drawn beside the bot's.
    pub device: String,
    pub name: String,
    /// Its face; none for that device's default bot, which wears Hide's
    /// icon, and for one this build cannot draw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<DeskBotLook>,
    /// The first sentence of its words, in the menu's list alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Why no message reaches it now; absent while one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreachable: Option<DeskBotUnreachable>,
}

/// Why a bot of another device cannot be called now.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskBotUnreachable {
    /// Its device is not connected: it can be called once it is.
    NotConnected,
    /// This machine may not open that device now: the pairing is paused or
    /// ended.
    NotPermitted,
    /// The Hide there is too old to talk with a bot of another device.
    UpdateNeeded,
    /// That device keeps no such bot now: it was deleted, or Hide Bot is off
    /// there.
    Gone,
}

/// The most bots one machine keeps (PRD Hide Bot 2 D-36): the 33rd is
/// refused `desk_bots_full`.
pub const DESK_BOTS_MAX: usize = 32;
/// A bot's name, in characters (D-20): an empty one is refused
/// `desk_bot_name_empty`, a longer one `desk_bot_name_long`.
pub const DESK_BOT_NAME_CHARS: usize = 24;
/// A bot's always-added words, and its answer style, in bytes each: longer
/// ones are refused `desk_bot_words_long` and `desk_bot_answer_style_long`.
pub const DESK_BOT_WORDS_BYTES: usize = 8 * 1024;
/// A bot's photo, in bytes: a larger one is refused `desk_bot_photo_size`,
/// and a file that is no picture `desk_bot_photo_type`.
pub const DESK_BOT_PHOTO_BYTES: u64 = 1024 * 1024;
/// A bot's model, effort or a create's intent, in bytes: a longer one is
/// refused `desk_bot_value_long`. With every other field's cap it keeps
/// `bots.json` within what a start reads, and a change that would still
/// pass it is refused `desk_bots_large`.
pub const DESK_BOT_VALUE_BYTES: usize = 128;

/// One bot as Settings, the sidebar's tiles, the room's head and the `@`
/// menu show it (PRD Hide Bot 2 B4-B9, B28, B29).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskBot"))]
pub struct DeskBotSnapshot {
    pub id: String,
    pub name: String,
    /// The default bot, Hide: renamed but never deleted (D-16).
    pub default: bool,
    /// Its face: the animal and colour picked, else read from its name, so
    /// every screen draws the same one (D-19, B6); none for the default
    /// bot, which wears Hide's icon.
    pub look: Option<DeskBotLook>,
    /// Whether the operator picked `look` rather than its name giving it.
    pub look_picked: bool,
    /// The picture the operator gave it, read back as a sent file by its
    /// name (`file_bytes` with `sent`); it is drawn over `look`.
    pub photo: Option<DeskAttachment>,
    /// The agent, model and effort a new post takes unless its box picks
    /// another for that post (D-10, B8).
    pub agent: Option<AdapterId>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The agent's profile by id; none for its built-in one (mission-132).
    pub profile: Option<String>,
    /// What its room's box has picked for the next post; it goes back to
    /// the four above once a post took it.
    pub selection: DeskSelection,
    /// Where a session of a post that names no project starts (D-15, B9).
    pub project: Option<DeskBotProject>,
    /// Words every new thread of it is told (B26), shown as its 역할
    /// (PRD bot-to-bot-talk 3).
    pub words: String,
    /// The first sentence of `words`, what another bot and the `@` menu
    /// read of its role (PRD bot-to-bot-talk 3); none for empty words.
    pub role: Option<String>,
    /// How it answers, in the operator's own words (`답변 스타일`), added to
    /// the default (`contracts/bot-answer-style.json`); empty for the default
    /// alone.
    pub answer_style: String,
    /// How many times bots may call each other in a talk that starts in
    /// its room, 0 to 20 (PRD bot-to-bot-talk 3, 봇 설정): 0 turns bots
    /// calling bots off there, a person's `@` still going.
    pub talk_limit: u8,
    /// Its Memory switch (B25).
    pub memory: bool,
    /// Why its Memory is not kept while the switch is on; none when it is,
    /// or the switch is off.
    pub memory_problem: Option<DeskBotMemoryProblem>,
    /// Its threads, and its sessions still running, a mission's Conductor
    /// and workers among them, which a delete names (B28).
    pub threads: u32,
    pub running: u32,
}

/// Why a bot's Memory is not kept while its switch is on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub enum DeskBotMemoryProblem {
    /// Its folder is a link, or inside another project.
    #[serde(rename = "desk_bot_memory_not_own")]
    NotOwn,
    /// It could not be turned on; the log says why.
    #[serde(rename = "desk_bot_memory_failed")]
    Failed,
    /// The bots' file has no room to keep the project its folder is.
    #[serde(rename = "desk_bots_large")]
    BotsLarge,
    /// The bots' file could not be read, so nothing is kept in it.
    #[serde(rename = "desk_bots_unreadable")]
    BotsUnreadable,
}

/// A bot's default project as its settings show it: gone once no
/// registered Project has its id (B9).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskBotProject {
    pub id: String,
    pub name: String,
    pub gone: bool,
}

/// A bot's drawn face (D-19): one of seven animals wearing Hide's green
/// eye mask, on one of seven tile colours.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskBotLook {
    pub animal: DeskBotAnimal,
    pub color: DeskBotColor,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskBotAnimal {
    Fox,
    Cat,
    Otter,
    Penguin,
    Rabbit,
    Frog,
    Koala,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskBotColor {
    Slate,
    Coral,
    Teal,
    Lavender,
    Mustard,
    Sage,
    Charcoal,
}

impl DeskBotLook {
    const ANIMALS: [DeskBotAnimal; 7] = [
        DeskBotAnimal::Fox,
        DeskBotAnimal::Cat,
        DeskBotAnimal::Otter,
        DeskBotAnimal::Penguin,
        DeskBotAnimal::Rabbit,
        DeskBotAnimal::Frog,
        DeskBotAnimal::Koala,
    ];
    const COLORS: [DeskBotColor; 7] = [
        DeskBotColor::Slate,
        DeskBotColor::Coral,
        DeskBotColor::Teal,
        DeskBotColor::Lavender,
        DeskBotColor::Mustard,
        DeskBotColor::Sage,
        DeskBotColor::Charcoal,
    ];

    /// The face `name` gives a bot no face was picked for (B6): FNV-1a over
    /// its UTF-16 units, the animal from the remainder by seven and the
    /// colour from the next base-seven digit, as an outside bot's owl is
    /// read from its name (`botLook` in `web/src/bots.ts`).
    pub fn of_name(name: &str) -> Self {
        let mut hash: u32 = 0x811c_9dc5;
        for unit in name.encode_utf16() {
            hash ^= u32::from(unit);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        let seven = Self::ANIMALS.len() as u32;
        Self {
            animal: Self::ANIMALS[(hash % seven) as usize],
            color: Self::COLORS[((hash / seven) % seven) as usize],
        }
    }
}

/// Hide Bot's desk in front (PRD desk-own-desk D-01, D-02; a desk per
/// thread, operator decision 2026-12-04): the room's own or the front
/// thread's, its View areas as a Workspace's desk carries them, under the
/// key a `view_layout`, `browser_open` or `browser_state` names it by
/// (`device_id` the core's own node, `path` that desk's own name,
/// `crate::desk::DeskSlot::path`). Each file names its checkout, and a page a
/// session opened the checkout it loads from (`origin`). Whether the desk is
/// drawn is the window's.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskViewSnapshot {
    pub device_id: String,
    pub path: String,
    /// The thread or conversation the window is showing. Null only for
    /// the unnumbered room path used by older windows.
    pub thread: Option<u64>,
    pub layout: crate::model::ViewLayoutSnapshot,
    /// The number of the last file Desk's agent placed on this desk with
    /// `hide file open` since the core started: a window showing this desk
    /// shows it when the number grows (B35), and one on another screen or
    /// another thread moves nothing.
    pub opened: u64,
    /// The open number when a window last named this desk to bring it in
    /// front: the first `desk_view` of a thread a window just came to shows
    /// the desk when `opened` is above it, an open made after it came in
    /// front, which no growth the window saw could say.
    pub in_front_since: u64,
}

/// The widths of Desk's two panels as the operator last dragged them (PRD
/// desk-2-ui D-06, D-07, B22, B23), in CSS pixels; `None` until dragged, so
/// the shell draws its own first width. Whether Desk's desk shows is the
/// window's; the desk's tabs are the core's (`DeskViewSnapshot`, PRD
/// desk-own-desk D-02), and so is what each bot's room was left with
/// (`bot_sides`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(default)]
pub struct DeskLane {
    /// Desk's desk's width: its left edge.
    pub view_width: Option<u32>,
    /// The session panel's width: the edge between it and Desk's desk.
    /// 한눈에 takes the same width, standing where the session panel does.
    pub session_width: Option<u32>,
    /// The width of a thread's list column at the left's edge, dragged by
    /// the edge between it and what the left shows; it stays while the
    /// column is folded, which unfolds back to it. Written only once
    /// dragged, so a store no one dragged it in reads as before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_width: Option<u32>,
    /// The thread's list column folded to its icon rail; written only while
    /// true.
    #[serde(
        skip_serializing_if = "std::ops::Not::not",
        deserialize_with = "lane_field_leniently"
    )]
    pub list_folded: bool,
    /// The one fold of a Hide before each bot's room kept its own, read once
    /// into the default bot's [`DeskBotSide`] and never written.
    #[serde(
        rename = "glance_folded",
        skip_serializing,
        deserialize_with = "lane_field_leniently"
    )]
    pub shared_glance_folded: bool,
    /// The tab 한눈에 shows, `sessions` or `files`; written only for `files`.
    #[serde(
        skip_serializing_if = "GlanceTab::is_sessions",
        deserialize_with = "lane_field_leniently"
    )]
    pub glance_tab: GlanceTab,
    /// Which of 한눈에's session groups are folded; written only once one
    /// differs from how they start (끝남 folded, the others open).
    #[serde(
        skip_serializing_if = "GlanceFolds::is_initial",
        deserialize_with = "lane_field_leniently"
    )]
    pub glance_groups: GlanceFolds,
    /// An older store's sidebar bot-section fold, migrated once on load into
    /// `ui_state.sidebar_sections.folded` (`Runtime::install_desk_store`) and
    /// never written again (mission-170).
    #[serde(skip_serializing, deserialize_with = "lane_field_leniently")]
    pub bots_folded: bool,
    /// Each bot room's project filter (B11), by bot id: a bot with no
    /// entry shows every project. An entry leaves with its bot, so there
    /// are never more than the bots kept.
    #[serde(
        skip_serializing_if = "std::collections::BTreeMap::is_empty",
        deserialize_with = "lane_field_leniently"
    )]
    pub bot_filters: std::collections::BTreeMap<String, DeskBotFilter>,
    /// Where each bot room's 스레드 tab takes its threads from (mission-168
    /// T1, `거르기 › 어디서 연 스레드`), by bot id, beside its project filter
    /// so an older Hide reads that one as ever and passes this by; a bot
    /// with no entry lists every one. An entry leaves with its bot.
    #[serde(
        skip_serializing_if = "std::collections::BTreeMap::is_empty",
        deserialize_with = "lane_field_leniently"
    )]
    pub bot_opened: std::collections::BTreeMap<String, DeskThreadsOpened>,
    /// What stands at the right of each bot's room, by bot id, so a room
    /// comes back as it was left: after another bot's, another screen and a
    /// restart. A bot with no entry shows 개요, unfolded. An entry leaves
    /// with its bot, deleted here or found gone at a start once the bots are
    /// read (`Runtime::desk_sides_settle`), so there are never more than the
    /// live bots ([`DESK_BOTS_MAX`]); while the bots' list cannot be read,
    /// the entries stay as read.
    #[serde(
        skip_serializing_if = "std::collections::BTreeMap::is_empty",
        deserialize_with = "lane_field_leniently"
    )]
    pub bot_sides: std::collections::BTreeMap<String, DeskBotSide>,
}

/// One bot room's right side (`desk.lane.bot_sides`), as the window's room
/// last showed it (`desk_front`): a thread (its replies tab, or the tab of
/// `session`), a session beside the room (with `from`, a quick view out of
/// that thread), or with neither, 개요; and the tab its panel stood on.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(default)]
pub struct DeskBotSide {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<u64>,
    /// The pane of the session open there; a connected device's pane id
    /// spells the device (`DESK_MACHINE_FIELDS`). A session whose pane closed
    /// stays: the panel draws it from its record (이어서 하기), asleep, or in
    /// the pane it resumed in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<u64>,
    /// The panel's tab where `thread` alone does not say it (mission-168):
    /// 파일, 자동화, or 스레드 on its list. Written only when it is not 개요,
    /// so an older Hide reads the side as before, and read leniently, a tab
    /// this Hide does not know coming back as 개요.
    #[serde(
        skip_serializing_if = "PanelTab::is_overview",
        deserialize_with = "lane_field_leniently"
    )]
    pub tab: PanelTab,
    /// The panel is folded (`▯`), so the room's chat takes the room's width
    /// until something opens in the panel.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub glance_folded: bool,
    /// `확인할 것` over the room's main box is folded to its head line.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub checks_folded: bool,
}

/// The tab a bot room's right panel stands on (mission-168, Doop
/// `RoomPanelTabs`): 개요, a room's first, then 스레드, 파일 and 자동화.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskBotPanelTab"))]
#[serde(rename_all = "snake_case")]
pub enum PanelTab {
    #[default]
    Overview,
    Threads,
    Files,
    Automations,
}

impl PanelTab {
    fn is_overview(&self) -> bool {
        *self == Self::Overview
    }
}

impl DeskBotSide {
    /// The side left on `thread` (none: on `tab` alone), with `session` and
    /// `from` beside it, the one way a side's thread is set (mission-168
    /// review): a thread stands in the 스레드 tab, which it says itself, so
    /// `tab` is kept only without one and a side never names a tab its
    /// thread contradicts.
    pub(crate) fn stand(
        &mut self,
        thread: Option<u64>,
        session: Option<String>,
        from: Option<u64>,
        tab: PanelTab,
    ) {
        self.thread = thread;
        self.session = session;
        self.from = from;
        self.tab = if thread.is_some() {
            PanelTab::default()
        } else {
            tab
        };
    }
}

/// The longest pane id a [`DeskBotSide`] keeps.
pub const DESK_SIDE_PANE_BYTES: usize = 1024;

impl DeskLane {
    /// Changes `bot`'s side; one left showing 개요 unfolded keeps no entry.
    pub(crate) fn change_side(&mut self, bot: String, change: impl FnOnce(&mut DeskBotSide)) {
        let mut side = self.bot_sides.remove(&bot).unwrap_or_default();
        change(&mut side);
        if side != DeskBotSide::default() {
            self.bot_sides.insert(bot, side);
        }
    }

    /// Lets go of every thread `keeps` no longer knows: its replies and
    /// session tabs leave with it, and a quick view out of it stays beside the
    /// room with no way back.
    pub(crate) fn drop_side_threads(&mut self, keeps: impl Fn(u64) -> bool) {
        for side in self.bot_sides.values_mut() {
            if side.thread.is_some_and(|number| !keeps(number)) {
                side.thread = None;
                side.session = None;
            }
            if side.from.is_some_and(|number| !keeps(number)) {
                side.from = None;
            }
        }
        self.bot_sides
            .retain(|_, side| *side != DeskBotSide::default());
    }
}

/// What a bot room's list shows (B11): the threads whose sessions went to
/// one registered project, or the threads none of whose sessions went to
/// one.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskBotFilter {
    Project { id: String },
    NoProject,
}

/// Where a thread was opened (`거르기 › 어디서 연 스레드`): in the room, by
/// the operator or the bot; by an automation; from outside, anywhere or in
/// one place as `DeskOutsidePlace` names it (a connection by its id, a
/// program by its name, the hotkey, a terminal).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskThreadsOpened {
    Room,
    Automation,
    Outside,
    Place {
        place: DeskThreadSource,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

/// The characters a kept place outside names its connection's id or a
/// program's name in at most: what one place carries, never a body of text.
pub const DESK_OPENED_NAME_CHARS: usize = 128;

impl DeskThreadsOpened {
    /// Whether the lane may keep it: a place outside is one a thread can
    /// come from (never the room's own conversation), named within
    /// [`DESK_OPENED_NAME_CHARS`].
    pub fn keepable(&self) -> bool {
        let Self::Place { place, id, name } = self else {
            return true;
        };
        let short = |text: &Option<String>| {
            text.as_ref()
                .is_none_or(|text| text.chars().count() <= DESK_OPENED_NAME_CHARS)
        };
        *place != DeskThreadSource::Conversation && short(id) && short(name)
    }
}

/// 한눈에's two tabs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskGlanceTab"))]
#[serde(rename_all = "snake_case")]
pub enum GlanceTab {
    #[default]
    Sessions,
    Files,
}

impl GlanceTab {
    fn is_sessions(&self) -> bool {
        *self == Self::Sessions
    }
}

/// 한눈에's session groups, each with its fold on its head.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlanceGroup {
    /// 내 차례: the sessions asking the operator.
    Turn,
    /// 일하는 중.
    Working,
    /// 끝남.
    Ended,
}

/// Whether each of 한눈에's session groups is folded. Each is read on its
/// own (`Deserialize` below), so one a later Hide wrote in another shape
/// starts as it would.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskGlanceFolds"))]
pub struct GlanceFolds {
    pub turn: bool,
    pub working: bool,
    pub ended: bool,
}

impl<'de> Deserialize<'de> for GlanceFolds {
    /// Each group's fold is read on its own: one that is missing or is no
    /// bool keeps that group's start ([`GlanceFolds::default`], 끝남 folded),
    /// never `bool`'s false, and the groups written as bools keep their
    /// values; an unreadable one is one diagnostic line.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let mut folds = Self::default();
        let Some(written) = value.as_object() else {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk_store.lane_field_unreadable",
                "field": "glance_groups",
            }));
            return Ok(folds);
        };
        for (key, slot) in [
            ("turn", &mut folds.turn),
            ("working", &mut folds.working),
            ("ended", &mut folds.ended),
        ] {
            match written.get(key) {
                None => {}
                Some(serde_json::Value::Bool(folded)) => *slot = *folded,
                Some(_) => crate::diagnostic!(serde_json::json!({
                    "component": "desk", "kind": "desk_store.lane_field_unreadable",
                    "field": format!("glance_groups.{key}"),
                })),
            }
        }
        Ok(folds)
    }
}

impl Default for GlanceFolds {
    /// 끝남 starts folded; the others open.
    fn default() -> Self {
        Self {
            turn: false,
            working: false,
            ended: true,
        }
    }
}

impl GlanceFolds {
    fn is_initial(&self) -> bool {
        *self == Self::default()
    }

    /// Folds or unfolds `group`.
    pub fn set(&mut self, group: GlanceGroup, folded: bool) {
        match group {
            GlanceGroup::Turn => self.turn = folded,
            GlanceGroup::Working => self.working = folded,
            GlanceGroup::Ended => self.ended = folded,
        }
    }
}

/// Reads one field of the lane on its own: a value this build cannot read
/// (a later Hide's tab, a wrong type) is the field's default and one
/// diagnostic line, and the rest of Desk's store reads as it was.
fn lane_field_leniently<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_else(|error| {
        crate::diagnostic!(serde_json::json!({
            "component": "desk", "kind": "desk_store.lane_field_unreadable",
            "error": error.to_string(),
        }));
        T::default()
    }))
}

/// The widest a stored panel width may be; a wider one is refused
/// `desk_lane_width_invalid`, as is zero.
pub const DESK_LANE_WIDTH_MAX: u32 = 8192;

/// The `session_cards` section: the sessions the open session conversation
/// names, newest first and at most 32, as Desk's cards read from their
/// sidebar rows, so a name in a tab's conversation opens the same card on a
/// rest as one in Desk's, Desk on or off.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "SessionCardsSection"))]
pub struct SessionCardsSnapshot {
    pub cards: Vec<DeskJobSnapshot>,
}

/// The `desk_jobs` section: the sessions Desk started and the ones waiting
/// in its queue, newest first (B20-B24, B36-B39).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskJobsSection"))]
pub struct DeskJobsSnapshot {
    pub jobs: Vec<DeskJobSnapshot>,
    /// The workers of the missions Desk's jobs conduct, as cards of their
    /// own, so the Threads list opens a Conductor to them and a mission map's
    /// node opens a worker's thread (B28, B34); none is Desk's job, and none
    /// is drawn in the chat.
    pub workers: Vec<DeskJobSnapshot>,
    /// The other sessions the newest lines of the conversation name (a
    /// reply's chips, a letter's line), the one open beside Desk and
    /// 한눈에's, as cards of their own read from
    /// their sidebar rows, so a chip's hover card and its thread show what
    /// the row shows (D-86); none is drawn in the chat or listed in Threads.
    pub named: Vec<DeskJobSnapshot>,
    /// The sessions the newest lines name whose pane is gone, as Hide's
    /// record keeps them (feedback 2, frame K): a chip draws its record's
    /// title and opens the record beside Desk. A session with no record has
    /// none, and its chip stays dimmed.
    pub records: Vec<DeskRecordSnapshot>,
    /// The sessions the newest lines name whose pane is gone and that run
    /// now in another pane, the same session on the same machine (one
    /// `이어서 하기` resumed): a chip naming the gone pane is the live
    /// session's, drawn from its row and opening it, and has no record.
    pub moved: Vec<DeskMovedSnapshot>,
    /// 한눈에 at Desk's right.
    pub glance: DeskGlanceSnapshot,
}

/// 한눈에: the sessions Desk started and the ones the operator opened beside
/// Desk, and the Views they and Desk's own agent opened.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskGlance"))]
pub struct DeskGlanceSnapshot {
    /// The sessions by pane, the newest first, at most 32 (Desk's store
    /// keeps them, `Stored::glance`); each has its card in `jobs`, `workers`
    /// or `named`, and one with none (its pane gone, no job of Desk's) is
    /// left out.
    pub sessions: Vec<String>,
    /// The Views those sessions and Desk's agent opened, read from each
    /// View's own record (its openers and whether it was looked at): those
    /// not looked at first, then the newest first, at most 32 of each bot's
    /// (B51) and 32 of those no bot's work opened, which no room lists.
    pub files: Vec<DeskGlanceFile>,
    /// How many more of each bot's Views there are than `files` holds, by
    /// bot id, the list's cut said in the answer; a bot with none past its
    /// 32 is not named. 개요 lists only what `files` holds (the operator's
    /// 12-04 screen), so no screen shows it.
    pub bot_files_more: std::collections::BTreeMap<String, usize>,
}

/// One View 한눈에 lists, with the session that opened it last.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskGlanceFile {
    #[serde(flatten)]
    pub output: DeskJobOutput,
    /// The pane of the session that opened it; none for Desk's own agent.
    pub pane_id: Option<String>,
    /// The Hide Bot thread whose agent opened it, as its opener records
    /// it (PRD Hide Bot 2 D-43, B47, B51); none for a session's file and
    /// for one opened before threads were recorded.
    pub thread: Option<u64>,
    /// The bot of that thread or of that session's thread (B51), so a
    /// room's 개요 lists its own bot's files.
    pub bot: Option<String>,
    /// When an agent last opened it (B51), none for a View stored before
    /// this was kept.
    pub opened_at_unix_ms: Option<u64>,
}

/// A chip's gone pane and the pane its session runs in now.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskMoved"))]
pub struct DeskMovedSnapshot {
    /// The pane the conversation's chips name it by.
    pub pane_id: String,
    /// The pane its session runs in now.
    pub live_pane_id: String,
}

/// A session whose pane is gone, as its record keeps it (frame K): what its
/// chip, its hover card and its read-only thread draw, and where `이어서
/// 하기` resumes it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskRecord"))]
pub struct DeskRecordSnapshot {
    /// The pane the conversation's chips name it by.
    pub pane_id: String,
    pub session: crate::links::ledger::SessionIdentity,
    /// Its Hide agent kind, the one its row had.
    pub agent_kind: String,
    pub title: String,
    pub started_at_unix_ms: Option<u64>,
    pub ended_at_unix_ms: Option<u64>,
    /// Its last turn's line: what it last answered.
    pub line: Option<String>,
    pub pull_requests: Vec<DeskPullRequest>,
    /// The folder it worked in, where a resume starts it again.
    pub cwd: Option<String>,
    /// Its session file, which a resume names.
    pub path: Option<String>,
    pub project: Option<String>,
    /// Whether Hide kept where its conversation is read, so the record opens
    /// as a thread.
    pub thread: bool,
}

/// One session Desk started, or one waiting to start.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskJob"))]
pub struct DeskJobSnapshot {
    /// The spawn's intent, stable from the queue to the end.
    pub id: String,
    /// The ledger agent once it registered.
    pub agent_id: Option<String>,
    pub pane_id: Option<String>,
    pub title: String,
    pub agent_kind: String,
    pub project: DeskJobProject,
    pub location: DeskJobLocation,
    /// Where the job stands for Desk; what its agent does is `activity`.
    pub state: DeskJobState,
    /// What its agent does now, read only from its session's sidebar row
    /// (the value the row's mark and the terminal's status show); absent
    /// while it has no row (queued, starting, closed, archived, or a row not
    /// read yet).
    pub activity: Option<DeskJobActivity>,
    /// Its place in the queue, from 1, while `queued`.
    pub queue_position: Option<usize>,
    /// What the session does now: its pane's second line.
    pub now: Option<String>,
    pub plan: Option<DeskJobPlan>,
    /// What it asks the operator, while `asking`.
    pub question: Option<String>,
    /// What stopped it, while `asking` on a screen only a person ends
    /// (`AskSubject::Screen`), which the window words in place of
    /// `question`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<crate::model::AskSubject>,
    /// The last turn's summary line, once `done`.
    pub summary: Option<String>,
    pub pull_requests: Vec<DeskPullRequest>,
    /// The Views its session opened, newest first, at most 32, then its
    /// pull requests (PRD desk-own-desk B23, B27).
    pub outputs: Vec<DeskJobOutput>,
    /// Whether its session opened more Views than `outputs` lists, the
    /// oldest left out (B27).
    pub outputs_more: bool,
    /// The operator typed into its terminal (B36).
    pub joined: bool,
    pub reason: Option<DeskJobReason>,
    /// Why its start failed, for the failed card's words.
    pub failure: Option<DeskJobFailure>,
    /// What the operator's turn is about while it is `asking`.
    pub ask: Option<DeskAskKind>,
    /// The sidebar row's own mark, drawn by the same `StatusMark`; absent
    /// while it has no row (queued, failed, closed).
    pub mark: Option<crate::agent_state::RowMark>,
    /// The ask its mark shows was read and is still unanswered (hollow `!`).
    pub mark_read: bool,
    /// The device it runs on, when not this machine (B23).
    pub machine: Option<String>,
    pub disconnected: bool,
    pub changed_at_unix_ms: u64,
    /// The operator saw it since it ended.
    pub read: bool,
    pub mission: Option<DeskJobMission>,
    /// The panes of a Conductor's workers, each its thread's key.
    pub workers: Vec<String>,
    /// A failed start that cannot go on, since the pane it made is gone:
    /// `다시 시도` is not offered. Absent for every other card.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_retry: bool,
    /// The Hide Bot thread that started it (D-06, D-28); none for a card
    /// that is no thread's (a named or worker card, or one from before
    /// threads).
    pub thread: Option<u64>,
    /// The bot whose thread started it (PRD Hide Bot 2 B21, B50), with
    /// `thread`, so a room's 개요 lists its own bot's sessions and missions
    /// however old the thread's row is.
    pub bot: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskJobProject {
    pub workspace_id: Option<String>,
    pub label: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskJobLocation {
    pub kind: DeskJobLocationKind,
    /// The branch or worktree folder the card's ⌂ names.
    pub label: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskJobLocationKind {
    Checkout,
    Worktree,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskJobPlan {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskOutput"))]
pub struct DeskJobOutput {
    pub id: String,
    pub kind: DeskOutputKind,
    pub label: String,
    pub thumb: Option<String>,
    pub seen: bool,
    /// A pull request's one state, the PR mark's (`PrState::of`), so it
    /// reads the same on a card, in a thread and in 결과물.
    pub pr_state: Option<crate::model::PrState>,
    /// Where a View's file is read from, so the lane's 보기 column shows it
    /// with the file viewers without opening a View of its own (B31): the
    /// device and the checkout whose View list holds it, and the file. A
    /// page and a pull request carry their address instead.
    pub device_id: Option<String>,
    pub checkout: Option<String>,
    pub path: Option<String>,
    pub url: Option<String>,
}

/// A pull request the job's session holds or made, as its PR mark draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskPullRequest {
    pub number: u32,
    pub state: crate::model::PrState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskOutputKind {
    Image,
    Page,
    Doc,
    Pr,
}

/// The mission a job conducts, as its card's `미션 k/n` chip draws it; the
/// chip's colour is the screen's, from `status` and `turn`, by the rule
/// every mission chip follows.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskMission"))]
pub struct DeskJobMission {
    pub id: String,
    pub title: String,
    pub status: crate::missions::MissionStatus,
    pub done: usize,
    pub total: usize,
    /// What of the open mission waits on the operator, the chip's `!`.
    pub turn: Option<DeskMissionTurn>,
    /// The delay holding the open mission, the chip's grey pause.
    pub delay: Option<String>,
    /// When that delay ends by itself, said by the chip's name with its reason.
    pub delay_until_unix_ms: Option<u64>,
}

/// What of an open mission waits on the operator, as every mission chip
/// marks it (`web/src/missions.ts` `missionTurn`): its decision, else a node
/// raised to the operator.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionTurn"))]
pub enum DeskMissionTurn {
    Decision,
    Attention,
}

/// Where a job stands for Desk: in its queue, starting, open, or ended for
/// Desk by its session's end, a failure, a cancel, the operator's close or
/// move, or the archive. What its agent does is [`DeskJobActivity`], a
/// separate fact.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskJobState {
    Queued,
    /// Desk started it and its session's row is not read yet.
    Starting,
    /// Its session is open where Desk follows it.
    Open,
    /// Its session started and ended: its agent's registration ended and its
    /// pane is gone, whether Hide ended it (`hide agent end`, which keeps its
    /// conversation) or its program ended on its own, which the thread's
    /// session end line says. A start that failed is `Failed`.
    Ended,
    /// Its start failed (`reason`, `failure`); `다시 시도` queues it again.
    Failed,
    Cancelled,
    /// The operator closed its tab (B38).
    Closed,
    /// The operator moved its tab out of the reserved Desk group (B37); its
    /// session goes on, and `activity` still says what it does.
    MovedOut,
    Archived,
}

/// What a job's agent does, as its session's sidebar row reads it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskJobActivity {
    Working,
    /// Its turn is the operator's: a question, an approval or an error.
    Asking,
    Done,
    /// Hide put it to sleep (`hide agent sleep`); a letter wakes it.
    Sleeping,
}

impl DeskJobActivity {
    /// What the agent of `row` does, from the row's own state: the fields its
    /// mark and the session's conversation read (`RowState`). It works while
    /// its work is in progress as every parent reads a row's
    /// (`has_work_in_progress`): its own turn, even while a View it opened
    /// waits to be seen, or the children and subagents it still runs once that
    /// turn ended.
    pub fn of(row: &super::SidebarAgentSnapshot) -> Self {
        if row.sleep.is_some() {
            Self::Sleeping
        } else if row.state.asking {
            Self::Asking
        } else if row.state.working || crate::agent_state::turn::has_work_in_progress(row) {
            Self::Working
        } else {
            Self::Done
        }
    }
}

/// What an asking job waits on the operator for (D-75).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskAskKind {
    Question,
    Approval,
    /// A Conductor's mission waits on a decision.
    Decision,
    PlanReview,
    /// The agent stopped on an error.
    Blocked,
}

impl DeskJobSnapshot {
    /// Whether the job is still to do for the thread that started it: it
    /// waits in Desk's queue or holds a place (D-11, D-28), so the thread
    /// keeps it past its cap of sessions. Whether the thread reads working
    /// is its row's, as every parent reads a child's (`DeskJobActivity::of`).
    pub fn has_work(&self) -> bool {
        self.state == DeskJobState::Queued || self.holds_place()
    }

    /// Whether the job is under way (B21, B22, B37, B38): it
    /// starts, or it is open and its agent has not come to rest (done or
    /// asleep), a device's session whose row is not there while the device
    /// is not connected included. The place is the job's, not a reading of
    /// what its agent does.
    pub fn holds_place(&self) -> bool {
        match self.state {
            DeskJobState::Starting => true,
            DeskJobState::Open => !matches!(
                self.activity,
                Some(DeskJobActivity::Done | DeskJobActivity::Sleeping)
            ),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskJobReason {
    SpawnFailed,
    DeviceDisconnected,
}

/// Why a job's start failed, grouped by what the operator can do about it;
/// the start's own code goes to the diagnostic log.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskJobFailure {
    /// The device it was asked of was not connected.
    DeviceUnavailable,
    /// The agent's CLI is not installed where it would run.
    AgentNotInstalled,
    /// Hide's hook for the agent is not in place where it would run, so it
    /// would start unconnected; that machine's row in Settings says why.
    AgentHookNotReady,
    /// Another worktree holds its branch or folder.
    BranchInUse,
    /// Its project or worktree could not be prepared.
    ProjectUnavailable,
    /// A job with the same task key already started.
    AlreadyStarted,
    /// Hide was starting another session; `다시 시도` works.
    Busy,
    /// Hide could not open or confirm the session.
    NotStarted,
    /// Desk asked for a start Hide does not take.
    InvalidRequest,
    Other,
}

impl DeskJobFailure {
    /// The group a start's failure code falls in.
    pub fn of(code: &str) -> Self {
        let code = code
            .split(|c: char| !(c.is_ascii_lowercase() || c == '_'))
            .next()
            .unwrap_or_default();
        match code {
            "machine_unavailable"
            | "machine_unknown"
            | "device_unreachable"
            | "device_check_failed" => Self::DeviceUnavailable,
            "agent_not_installed" => Self::AgentNotInstalled,
            code if crate::runtime::start_hook::HookRefusal::is_code(code) => {
                Self::AgentHookNotReady
            }
            "branch_in_use" | "checkout_path_conflict" => Self::BranchInUse,
            "repository_unavailable" | "worktree_unconfirmed" => Self::ProjectUnavailable,
            "intent_conflict" => Self::AlreadyStarted,
            "spawn_busy" => Self::Busy,
            "spawn_unavailable"
            | "child_unavailable"
            | "agent_not_started"
            | "snapshot_unavailable"
            | "brief_not_submitted"
            | "native_identity_unavailable"
            | "parent_unavailable"
            | "ledger_unavailable"
            | "delivery_unavailable" => Self::NotStarted,
            "invalid_spawn"
            | "invalid_brief"
            | "invalid_agent_name"
            | "invalid_launch_choice"
            | "beside_other_checkout"
            | "beside_other_machine"
            | "beside_with_parent"
            | "group_with_beside"
            | "group_with_parent"
            | "invalid_group_name"
            | "parent_authority_required"
            | "machine_not_permitted" => Self::InvalidRequest,
            _ => Self::Other,
        }
    }
}

/// The `desk_commands` section, the `/` menus: each agent's commands as it
/// listed them last, in its order, with what Desk leaves out already gone
/// (`hide_desk::commands`). Desk's composer reads its selected agent's, and
/// a session's input its session's agent's (docs/ARCHITECTURE.md, Desk's
/// commands). A list is the agent's last session's, saved in
/// `desk/commands.json` across a restart, so a new conversation's first `/`
/// has it before its session opens, and Hide reads each agent's list ahead
/// of the operator, so an agent Desk never talked to has one too. An agent
/// is absent until it has ever sent a list, with why in `unread`, and its
/// list empty while its open session has sent none.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskCommands"))]
pub struct DeskCommandsSnapshot {
    pub lists: std::collections::BTreeMap<AdapterId, Vec<hide_desk::commands::Command>>,
    /// Why each of Desk's agents absent from `lists` has no list yet, which
    /// the `/` menu says in its one line; Hide reads every agent's list
    /// ahead of the operator (`runtime/desk/lists.rs`).
    pub unread: std::collections::BTreeMap<AdapterId, DeskCommandsUnread>,
}

/// Why an agent has no command list yet.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskCommandsUnread {
    /// Hide is reading it, or will once the agent is in place.
    Reading,
    /// The agent refused to open a session until the operator signs in.
    SignIn,
    /// The agent's program is not on this machine.
    NotInstalled,
    /// The agent is switched off in Settings › Agents, so Hide starts it
    /// for nothing.
    AgentOff,
    /// The agent opened a session and sent no list.
    NoList,
    /// Its adapter could not be prepared, or its process did not answer;
    /// why is in the diagnostic log.
    Failed,
    /// Desk is switched off, and Hide reads lists only while it is on.
    DeskOff,
}

/// The `desk_mentions` section, the `@` menu: recent sessions, then
/// projects (B18).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskMentions"))]
pub struct DeskMentionsSnapshot {
    pub sessions: Vec<DeskMentionSession>,
    pub projects: Vec<DeskMentionProject>,
    /// Each bot's newest threads, at most [`DESK_MENTION_THREADS`] a bot
    /// (D-14, PRD Hide Bot 2 B15).
    pub threads: Vec<DeskMentionThread>,
}

/// The threads the `@` menu lists of each bot (D-14, PRD Hide Bot 2 B15).
pub const DESK_MENTION_THREADS: usize = 200;

/// A thread in the `@` menu: its number, title, first post and state
/// (`deskMentionThread` in `contracts/hided-ws.schema.json`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskMentionThread {
    pub number: u64,
    /// The bot whose room it is in (PRD Hide Bot 2 D-18, B15).
    pub bot: String,
    /// The title its row shows (`DeskThreadRow::title`).
    pub title: String,
    /// Its first post as its row holds it (`DeskThreadRow::text`), which the
    /// menu also matches, so a word only the post has still finds the thread
    /// once Hide AI named it (PRD bot-thread-analysis D-06, B4).
    pub text: String,
    pub state: DeskThreadState,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskMentionSession {
    pub id: String,
    pub name: String,
    pub agent_kind: String,
    pub mark: crate::agent_state::RowMark,
    pub detail: Option<String>,
    /// The pane of the session it was spawned from, always one the menu
    /// lists too, so the menu folds it under that parent (D-84).
    pub parent: Option<String>,
    /// The project its pane sits in, as the sidebar names it.
    pub project: String,
    /// The branch of the checkout its pane sits in; none for a folder or a
    /// pane the navigator has not placed.
    pub branch: Option<String>,
    /// Its latest request, the time the sidebar row shows.
    pub last_prompt_at_unix_ms: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskMentionProject {
    pub id: String,
    pub name: String,
    /// Its sessions running now, which `⇥` lists (B18).
    pub sessions: Vec<String>,
}

/// The agent, its profile, model and effort the next message goes to.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskSelection {
    pub agent: Option<AdapterId>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The agent's profile on this machine by id (mission-132), the one a
    /// bot's session opens in; none for its built-in default profile, as
    /// every selection before profiles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

/// The model menu's explicit ACP read, scoped to one account. Absent on
/// computers that do not support the request.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskModelList {
    Idle,
    Loading,
    SignIn,
    InstallFailed,
    NodeMissing,
    Unavailable,
    Failed,
    Empty,
}

/// One profile of an agent as a bot's box lists it (mission-132): what the
/// start panel's agent menu lists for a pane, with why a bot's session
/// cannot open in it now.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskAgentProfile"))]
pub struct DeskAgentProfileSnapshot {
    /// The catalog distinguishes a confirmed sign-in from an unknown
    /// profile state. Neither prevents a pick in the box.
    #[serde(skip)]
    pub(crate) signed_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_list: Option<DeskModelList>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<DeskChoiceSnapshot>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<DeskChoiceSnapshot>,
    pub id: String,
    pub name: String,
    /// Why it cannot be picked for a bot now; none when it can.
    pub refused: Option<DeskProfileRefusal>,
    /// A message in it waits for its sign-in (`Runtime::desk_login_blocked`):
    /// its list says signed out, or the agent itself refused one for it, which
    /// leaves the profile pickable.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub login_blocked: bool,
    /// The model the agent runs with in this profile when nothing names one,
    /// as its CLI says there; left out until that list was read at the
    /// profile's version now, and where the CLI does not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cli_default_model: Option<String>,
    /// The effort each model runs at in this profile when nothing names one,
    /// from the same read.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub default_efforts: BTreeMap<String, String>,
}

/// Why a bot's session cannot open in a profile, the one judgment the box, a
/// pick and a turn's start read (`Runtime::desk_profile_refusal`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskProfileRefusal {
    /// This machine no longer lists it, or keeps no profiles.
    Gone,
    /// It is being removed, or a start may not take it now
    /// (`ProfilesSnapshot::startable`).
    Removing,
    /// Its account holds no sign-in, as its node found it.
    SignedOut,
    /// It runs a program of its own that does not fit the place the agent's
    /// bot process has for one (`hide_desk::AdapterId::program_slot`).
    Program,
}

impl DeskProfileRefusal {
    /// The code a refused pick or turn names.
    pub fn code(self) -> &'static str {
        match self {
            Self::Gone => "profile_gone",
            Self::Removing => "profile_removing",
            Self::SignedOut => "profile_signed_out",
            Self::Program => "profile_program",
        }
    }
}

/// One agent of Desk's bar: an agent switched on in Hide's catalog that Desk
/// speaks ACP with (D-79), or the selected one after it was switched off.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskAgent"))]
pub struct DeskAgentSnapshot {
    pub id: AdapterId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_list: Option<DeskModelList>,
    /// The catalog's name for it (`Claude Code`, `omp`), or the name its
    /// definition file gives an agent that file adds.
    pub label: String,
    /// Whether Desk can start it: its adapter and its own CLI.
    pub state: DeskAgentState,
    /// What the state names: the Node version found, the install's last
    /// line, the CLI that is missing.
    pub detail: Option<String>,
    /// Whether the operator is signed in to the agent's own CLI, as Settings
    /// reads it (Hide AI's read of that agent on this machine, D-81): `None`
    /// until the read answered, or where it cannot tell. It never follows
    /// the adapter.
    pub signed_in: Option<bool>,
    /// The command that signs the agent in, shown with a `login_needed`
    /// notice.
    pub login_command: String,
    /// The models and efforts the agent's last session offered; empty until
    /// one has opened.
    pub models: Vec<DeskChoiceSnapshot>,
    pub efforts: Vec<DeskChoiceSnapshot>,
    /// The agent's profiles on this machine besides its built-in one, in
    /// the machine's order, each with why a bot cannot take it (mission-132);
    /// absent until the machine's first list is read, which is not a list of
    /// none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profiles: Option<Vec<DeskAgentProfileSnapshot>>,
    /// Whose sign-in its built-in account is, which names it beside the
    /// profiles; absent with none, and where the machine cannot say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskChoice"))]
pub struct DeskChoiceSnapshot {
    pub id: String,
    pub label: String,
    /// The model a session started with this one records where that is not
    /// the id (Claude Code's `opus` runs as `claude-opus-5-5`), as the
    /// agent's model list on this machine says (`model_runs`), so a bar
    /// finds the entry a thread's records name; added as the section is
    /// composed and never kept, as a session offers none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs: Option<String>,
    /// The model the agent runs with when nothing names one, as its CLI says
    /// of its built-in account on this machine (`cli_default_model`); added
    /// as `runs` is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cli_default: bool,
    /// The effort this model runs at when nothing names one, as the CLI says
    /// (`model_efforts`); added as `runs` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskAgentState {
    /// Not looked at yet.
    Checking,
    /// Its adapter or its own CLI is in place; a message starts it.
    Ready,
    /// Its own CLI is in place and its pinned adapter is not yet: the first
    /// message to it fetches the adapter and waits for it (PRD
    /// external-connections B44), so switching Hide Bot on fetches nothing.
    NotFetched,
    /// Its pinned adapter is being installed: the first message to it
    /// started it, or the operator's `다시 받기`.
    Preparing,
    InstallFailed,
    /// No Node 22 or later on the account's `PATH` (B6).
    NodeMissing,
    /// The agent's own CLI is not on the account's `PATH`.
    CliMissing,
    /// Switched off in Settings › Agents while it is still the one chosen:
    /// listed so the bar can name it, and not sent to.
    Off,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeskHostState {
    /// No Desk process runs; the next message starts one.
    Idle,
    Starting,
    /// A session is open and waits for a message.
    Ready,
    /// A turn is under way.
    Thinking,
    /// The process ended on its own or crossed its cap; `다시 시작` starts
    /// it again.
    Stopped,
}

/// A message waiting for the turn before it to end (desk.md: "while a reply
/// is being written, the next message waits"); `desk_queued_remove` takes
/// it out before it goes. It is the whole message: its words, chips and
/// files go together, whether it waits from the start or came back first in
/// line because the agent never took it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskQueuedMessage {
    pub id: u64,
    pub text: String,
    pub at_ms: u64,
    pub mentions: Vec<DeskMention>,
    /// The files sent with it, which reach the agent as paths when it goes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<DeskAttachment>,
    /// It goes ahead of its stopped line, alone (a reply written while the
    /// line is stopped, or `보내기` on one of its messages), while the rest
    /// stay stopped (PRD desk-queue B16).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// What reaches the agent in place of `text`, for an answer to its
    /// question (PRD Hide Bot 2 B18): the question and its session first,
    /// fixed when the answer was taken, so it never depends on the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_agent: Option<String>,
    /// Who wrote it (D-29); the operator when unsaid.
    #[serde(default, skip_serializing_if = "DeskThreadOpener::is_plain_operator")]
    pub author: DeskThreadOpener,
    /// Its author's retry key (PRD external-connections D-31, B10): the same
    /// reply sent again with it answers this message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    /// A message asked with the hotkey, and the window it was asked over
    /// if it carried one (mission-156 round 2, A2): when its turn starts,
    /// that window, or none, is its conversation's for `hide app`
    /// (`Runtime::desk_caller_picked`). It goes with the message, so a
    /// message that waits, is taken back or is cancelled takes its window
    /// along (review N1, N3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<DeskHotkeyAsk>,
    /// Its turn's place in the order its conversation's turns started, for
    /// a message put back in line because its agent never took it: its next
    /// start is that same turn. None for one that never started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    /// It was spoken in talk mode (`DeskItem::User::spoken`), which its
    /// post keeps once it goes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoken: bool,
    /// A bot's call (PRD bot-to-bot-talk 3): its post keeps it
    /// (`DeskItem::User::call`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<DeskCall>,
    /// It stands in the conversation already, as item `id` (a bot's call
    /// placed when it was made, PRD bot-to-bot-talk 3): its turn places
    /// nothing more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub placed: bool,
    /// `지금 전달` gave it to the running turn, and the agent has not said
    /// whether it took it: its seat holds that wait (`Seat::handing`), and
    /// with none there nobody can say any more, so it is never sent again
    /// but by the operator (with-hide/hide#4185).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub handing: bool,
}

/// A waiting message as a page shows it: what can be done with it now.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskWaitingMessage {
    #[serde(flatten)]
    pub message: DeskQueuedMessage,
    /// `지금 전달` gives it to the turn that runs (with-hide/hide#4185).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deliverable: bool,
    /// It is on its way to the running turn.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub delivering: bool,
    /// Why it did not go, as a session's waiting line says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<crate::input_queue::Failure>,
}

/// What a hotkey message carries for `hide app` (`DeskQueuedMessage::hotkey`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskHotkeyAsk {
    /// The window it was asked over; none when it was sent without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<DeskPicked>,
    /// The agent, profile, model and effort the small window showed when
    /// it was sent, which its conversation moves to when its own turn
    /// starts (`Runtime::desk_hotkey_switch`); none from before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<DeskSelection>,
}

/// Messages that wait at once, and messages marked to go ahead of a
/// stopped line at once, each; one more is refused `desk_queued_full`.
pub const DESK_QUEUED_MAX: usize = 8;

/// The bots that take part in one thread at most, its lead among them; one
/// more is refused `desk_thread_bots_full` (mission-194, M1).
pub const DESK_THREAD_BOTS_MAX: u8 = 5;

/// One line of the conversation, kept in Desk's store as it is sent.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskItem {
    /// The next placement starts a separate conversation on the same record.
    Topic { id: u64, at_ms: u64 },
    User {
        id: u64,
        text: String,
        at_ms: u64,
        mentions: Vec<DeskMention>,
        /// The files sent with the message, drawn on its bubble; the agent
        /// got their paths before the words.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<DeskAttachment>,
        /// Who wrote it (PRD external-connections D-29); the operator when
        /// unsaid, as every message kept before authors were.
        #[serde(default, skip_serializing_if = "DeskThreadOpener::is_plain_operator")]
        author: DeskThreadOpener,
        /// Its author's retry key, kept from its wait in the line (B10).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        intent: Option<String>,
        /// A bot's call: the bot it woke and its place in the talk (PRD
        /// bot-to-bot-talk 3); none on every other message, and a reader
        /// from before it reads past it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<DeskCall>,
        /// The operator spoke it in talk mode and Hide sent it as they
        /// stopped (docs/ui-behavior/voice-input.md, Talk mode): every screen
        /// that draws the conversation marks it with 🎤. Absent for a typed
        /// message, and a reader from before it reads past it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        spoken: bool,
    },
    Reply {
        id: u64,
        agent: AdapterId,
        text: String,
        at_ms: u64,
        state: DeskReplyState,
        /// The bot that wrote it when it is not its thread's seat bot: a
        /// guest's reply placed in the thread it takes part in (PRD
        /// bot-to-bot-talk 3). None for the thread's own; a reader from
        /// before it reads past it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
        /// It answers no message of the operator's: a session's letter, an
        /// event or an answer Hide handed the agent, another bot, a
        /// connection or the agent itself began its turn. The operator has no
        /// such reply to read while the thread's work goes on, as a
        /// session's turn a child's letter woke. Saved as `mission_wake`
        /// while only a mission's wakes were told apart.
        #[serde(
            default,
            alias = "mission_wake",
            skip_serializing_if = "std::ops::Not::not"
        )]
        wake: bool,
        /// From the message to the reply's first words: `생각 8초`.
        #[serde(default)]
        thought_ms: Option<u64>,
        /// Why a reply that is `stopped` ended short and how long its turn
        /// worked, which its thread draws as the turn's end line
        /// (mission-132); none for a reply that finished, one a size cap
        /// cut, one whose failure its notice says, and one kept before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<DeskReplyEnd>,
        /// What the agent did in the turn besides its words, in the order it
        /// came: its tool calls, its thoughts and the conversation's own items
        /// that came while it ran (mockup v3 section 8). A reply kept before
        /// they were has none, and an older build reads past them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lines: Vec<DeskTurnLine>,
        /// How many of the turn's oldest lines a cap dropped
        /// (`crate::desk::MAX_TURN_LINES`, `crate::desk::MAX_RECORD_LINES`).
        #[serde(default, skip_serializing_if = "is_zero")]
        lines_cut: u32,
        /// Where the agent compacted during the turn, beside its lines; a
        /// reply kept before them has none, and an older build reads past
        /// them. Compactions do not count as activity lines.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        compactions: Vec<DeskCompaction>,
        /// Written for a screen from before `lines`, read by nothing now.
        #[serde(default, skip_deserializing)]
        #[cfg_attr(test, schemars(with = "std::collections::BTreeMap<String, u8>"))]
        steps: OldSteps,
        /// The sessions the reply names as `@session(<id> <name>)`, each a
        /// chip.
        #[serde(default)]
        mentions: Vec<DeskSessionChip>,
        /// The missions the reply names as `@mission(<id> <title>)`, each
        /// the app's mission chip.
        #[serde(default)]
        missions: Vec<DeskMissionMention>,
        /// The automations the reply names as `@automation(<id> <name>)`,
        /// each the automation's chip (PRD bot-automation B7); none in a
        /// reply kept before them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        automations: Vec<DeskAutomationMention>,
        /// The files the agent opened for the operator in its turn (`hide
        /// file open`), at most [`DESK_REPLY_FILES`], the newest kept (PRD
        /// external-connections D-27, B15); none in a reply kept before them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<DeskReplyFile>,
        /// The automation drafts the agent put on the reply in its turn
        /// (`hide automation draft`, round-3 카드): the card the
        /// operator registers with one press, its blank filled; none in a
        /// reply kept before them, and an older phone draws the words alone.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        automation_drafts: Vec<crate::automations::DraftCard>,
        /// The threads whose results this reply of the main bot tells, each
        /// once in the order they came: a screen heads the reply with their
        /// names. None on any other reply. Its name on the wire is from when
        /// only automations' threads were told so (round-3 decision 13), so
        /// a reader and a file from then read on.
        #[serde(
            default,
            rename = "automation_threads",
            skip_serializing_if = "Vec::is_empty"
        )]
        told_threads: Vec<u64>,
        /// The bot automations its agent changed in its turn (`hide
        /// automation edit` from its seat, round-3 정한 것 3): each one's card
        /// stands under it as it is now, and the older card of it folds. None
        /// on any other reply, and a reader from before it reads past it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        changed_automations: Vec<String>,
    },
    /// A letter Desk sent a session that already runs (B16): work it
    /// handed (`kind` `request`) or word it passed on. It changes no state
    /// and holds no place.
    Handed {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<u64>,
        agent_id: String,
        /// The recipient's pane, where its row and status mark are.
        #[serde(default)]
        pane_id: String,
        name: String,
        project: Option<String>,
        /// The letter's kind: `request`, `block`, `progress` or `report`.
        #[serde(default)]
        letter_kind: String,
        /// The letter's first line.
        #[serde(default)]
        line: String,
        /// The whole letter, cut at `crate::desk::MAX_LETTER_BYTES`, which
        /// its band opens to; empty on one kept before it was.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        body: String,
        #[serde(default)]
        letter_id: Option<String>,
        /// The recipient's runtime took the letter in (`읽음`).
        #[serde(default)]
        read: bool,
        #[serde(default)]
        agent_kind: Option<String>,
        /// The recipient's row mark now, for its chip.
        #[serde(default, skip_deserializing)]
        mark: Option<crate::agent_state::RowMark>,
    },
    /// A letter a session the thread started sent the thread, its parent
    /// seat (PRD Hide Bot 2 B16): drawn as the sender's line, not as the
    /// operator's post; the turn that read it is the reply after it. An
    /// older Hide drops the item and keeps the rest of the conversation.
    Letter {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<u64>,
        /// The sender's registration and pane, where its row and mark are.
        agent_id: String,
        #[serde(default)]
        pane_id: String,
        name: String,
        /// The letter's kind: `request`, `block`, `progress` or `report`.
        letter_kind: String,
        line: String,
        /// The whole letter, cut at `crate::desk::MAX_LETTER_BYTES`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        body: String,
        letter_id: String,
        at_ms: u64,
        #[serde(default)]
        agent_kind: Option<String>,
        /// The sender's row mark now, for its chip.
        #[serde(default, skip_deserializing)]
        mark: Option<crate::agent_state::RowMark>,
    },
    /// The thread's agent answered a prompt of one of its sessions in that
    /// session's pane (PRD Hide Bot 2 D-34, B17): what it typed, or what the
    /// keys it pressed did, one line, so what the bot approved stays in the
    /// thread; keys that only moved the prompt's highlight leave none.
    Answered {
        id: u64,
        /// The session's registration, none while it was still starting.
        #[serde(default)]
        agent_id: Option<String>,
        pane_id: String,
        name: String,
        /// The text typed and then each key by its name (`[down] [enter]`),
        /// what a reader older than `answer` draws. Cut at
        /// `crate::desk::MAX_ANSWERED_BYTES`.
        sent: String,
        /// What the send did (operator 2026-12-04: never a key's name); none
        /// on a line kept before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer: Option<DeskAnswered>,
        /// The text typed, for a line whose `answer` is `typed`. Cut as
        /// `sent` is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        words: Option<String>,
        at_ms: u64,
    },
    /// A session the thread started ended its turn without a letter to the
    /// thread (operator decision 2026-12-03, `runtime::child_ends`): Hide's
    /// line, its status mark, the session, how it ended and when, drawn as a
    /// divider whose press opens the session; it wakes a resting thread and
    /// is read with the thread's next turn. An older Hide drops the item and
    /// keeps the rest of the conversation.
    SessionEnd {
        id: u64,
        /// The session's registration and pane, where its row is.
        agent_id: String,
        pane_id: String,
        name: String,
        end: crate::model::SessionEnd,
        /// When the turn that ended began: with `agent_id`, which end this is.
        turn: u64,
        at_ms: u64,
    },
    /// The operator answered a question of a mission the thread records
    /// (mission-149): the core writes it into the thread's conversation the
    /// moment it takes the answer, from any screen, so it stands in time
    /// order and the thread's agent reads it (`hide thread read`). It starts
    /// no turn and makes nothing unread: the operator made it. An older Hide
    /// drops the item and keeps the rest of the conversation.
    MissionAnswer {
        id: u64,
        /// The mission, by its id.
        mission: String,
        /// The question in its own words (the decision's `--line`), cut at
        /// `crate::desk::MAX_MISSION_QUESTION_BYTES` on a character.
        question: String,
        /// The answer as the mission took it: the option's words, or the
        /// operator's own.
        answer: String,
        /// The option pressed, from 1; none for words of the operator's own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        option: Option<u8>,
        /// The question's key in the mission (`Question::key`): while the
        /// mission holds an answer under it, the line says where it is.
        key: u64,
        /// The plan node the question is about, when it names one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        node: Option<String>,
        at_ms: u64,
    },
    /// The thread's agent asks the operator (PRD Hide Bot 2 D-22, B18,
    /// B46): `hide thread ask`. It waits until the operator answers, across
    /// restarts, or the agent asks again in its place, and the answer goes
    /// to the agent as the thread's next message.
    Ask {
        id: u64,
        question: String,
        /// The answers the agent offers, in its order; the operator may
        /// also write their own (`직접 답하기`).
        #[serde(default)]
        choices: Vec<String>,
        /// The session the question is about, when the agent named one.
        #[serde(default)]
        session: Option<DeskAskSession>,
        at_ms: u64,
        /// What the operator answered: a choice's words or their own;
        /// none while it waits.
        #[serde(default)]
        answer: Option<DeskAskAnswer>,
        /// A later question of the agent took its place before the operator
        /// answered: it waits no more.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        replaced: bool,
        /// Hide's own question for using the screen (mission-156 takeover):
        /// the desktop host's request id, which its mini binds to, raised
        /// when the agent's `hide app` step needs a real mouse or keyboard.
        /// None for the agent's own questions.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screen: Option<String>,
        /// The bot that asks when it is not the thread's lead
        /// ([`crate::desk::thread_store::ThreadAsk::by`]): a guest or the
        /// room's bot of this machine by its id, any of another device by
        /// its `DeskDeviceBot::id`, whose work Hide may ask about (`lost`).
        /// None for the lead's own, and on a card kept from before a bot of
        /// this machine was named, which reads as the lead's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
        /// Hide's own question, not the bot's: its device stopped while it
        /// worked and the work went with it. `choices` holds the two answers
        /// (go on, stop), answered as any question's are; a reader from
        /// before it draws a plain question with the same two.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lost: Option<DeskLostWork>,
        /// Its agent said, as it asked, that the turn finished nothing
        /// (`hide thread ask --no-result`): that turn's reply is no result.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        no_result: bool,
    },
    /// Desk started a job; its card is `jobs`' entry `job_id`.
    Job { id: u64, job_id: String },
    /// The model or effort changed.
    Model {
        id: u64,
        model: Option<String>,
        effort: Option<String>,
    },
    /// The thread's profile changed (mission-132): its next turn opens a
    /// new session in that profile's account, carrying the conversation.
    /// `name` is the profile's name then; none for the built-in one.
    Profile {
        id: u64,
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AdapterId>,
    },
    Approval {
        id: u64,
        card: DeskCardKind,
        /// The command, or the files an edit changes, as the agent asked.
        command: String,
        /// The folder the command runs in, or that holds the files an edit
        /// changes; none where Hide cannot name one.
        folder: Option<String>,
        reason: Option<String>,
        /// The command lines the line would have Hide run in `folder`, each
        /// whole (a `hide wait run`, a plan's run waits; operator decision
        /// D3, mission-151); empty otherwise and on a card kept from before.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        runs: Vec<String>,
        /// The command lines the plan the line reads would have Hide run in
        /// the mission's checkout, each whole; empty otherwise.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        plan_runs: Vec<String>,
        /// The agent's own options, as it names them, in its order (D-92):
        /// what goes back to the agent is the one the operator pressed. None
        /// on a card kept from before they were sent.
        #[serde(default)]
        options: Vec<DeskOption>,
        state: DeskApprovalState,
        /// The kind of the option the operator pressed; none while it waits,
        /// once closed, when `거절…` ended a card that offered no rejecting
        /// option, and on a card kept from before it was sent.
        #[serde(default)]
        chosen: Option<DeskOptionKind>,
        /// The agent's own name for the option pressed, which the answered
        /// line shows for an option Hide has no word for; none where
        /// `chosen` is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer: Option<String>,
        /// The line the operator sent Desk with `거절…` (D-83).
        #[serde(default)]
        refusal: Option<String>,
        /// The bot of another device whose agent asks (`DeskDeviceBot::id`,
        /// PRD bot-other-device): the command runs, and the answer applies,
        /// on that device. None for this machine's bots, and a reader from
        /// before it reads past it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
    },
    Notice {
        id: u64,
        notice: DeskNotice,
        /// The agent the notice is about.
        agent: Option<AdapterId>,
        /// What the notice names: the install's last line, the sign-in
        /// command for `login_needed`, the call that was blocked, the
        /// agent's own reason for `turn_failed` when it gave one.
        detail: Option<String>,
        /// The bot of another device `bot_refused` is about
        /// (`DeskDeviceBot::id`, PRD bot-other-device); none on every other
        /// notice, and a reader from before it reads past it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
        /// On a `turn_failed` whose agent said its account has no usage
        /// left; a reader from before it reads past it and shows `detail`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<DeskLimit>,
    },
}

/// The usage limit a turn ran into, as far as its agent says it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskLimit {
    /// The agent whose account it is.
    pub agent: AdapterId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens_at_unix_ms: Option<u64>,
    /// It opens bit by bit over a rolling window this long.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rolling_hours: Option<u32>,
    /// The agent's own line of it, where nothing Hide could read says when it
    /// opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// The thread runs on its automation's bot's own agent, so no other can
    /// go on in it; a retry is all it offers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// The work of a bot of another device that went when its device stopped
/// (PRD bot-other-device, 화면 5): on the question Hide asks about it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskLostWork {
    /// When this machine heard of it.
    pub at_unix_ms: u64,
}

/// The session a bot's ask is about (PRD Hide Bot 2 B18: `세션으로 가기`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskAskSession {
    /// The session's registration, none while it is still starting.
    #[serde(default)]
    pub agent_id: Option<String>,
    pub pane_id: String,
    pub name: String,
}

/// The answer to a bot's ask (B18, B46): the operator's, or a connection's
/// that replied first (PRD external-connections B12).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskAskAnswer {
    /// The choice pressed, by its place; none for words of their own.
    #[serde(default)]
    pub choice: Option<u32>,
    pub text: String,
    pub at_ms: u64,
    /// The reply that carries the answer to the agent, by its id while it
    /// waits (`DeskQueuedMessage::id`), so its turn names the question.
    #[serde(default)]
    pub message: u64,
    /// Who answered (D-29), which the card's answered line names.
    #[serde(default, skip_serializing_if = "DeskThreadOpener::is_plain_operator")]
    pub author: DeskThreadOpener,
}

impl DeskItem {
    pub fn id(&self) -> u64 {
        match self {
            Self::User { id, .. }
            | Self::Reply { id, .. }
            | Self::Model { id, .. }
            | Self::Topic { id, .. }
            | Self::Profile { id, .. }
            | Self::Handed { id, .. }
            | Self::Letter { id, .. }
            | Self::Answered { id, .. }
            | Self::SessionEnd { id, .. }
            | Self::MissionAnswer { id, .. }
            | Self::Ask { id, .. }
            | Self::Job { id, .. }
            | Self::Approval { id, .. }
            | Self::Notice { id, .. } => *id,
        }
    }

    /// Whether it is a reply that holds only its end: the turn the operator
    /// stopped with ■ before the agent wrote, called or opened anything
    /// leaves one, so the end line stands under the message that began the
    /// turn (with-hide/hide#3820). It is no reply to read: a thread's row
    /// neither counts, previews nor reads it, a wait on the thread goes on,
    /// and the next agent is not told it.
    pub fn holds_only_its_end(&self) -> bool {
        matches!(
            self,
            Self::Reply { text, lines, files, end: Some(_), .. }
                if text.is_empty() && lines.is_empty() && files.is_empty()
        )
    }

    /// Whether it is, in a room's conversation, the answer of a bot the
    /// operator called there with `@`: a copy of a reply of the thread that
    /// bot answers in, which `told_threads` names, under that bot's own name.
    /// A screen reads the same two fields by the same rule (`calledThread`,
    /// web/src/calledAnswers.ts).
    pub fn called_answer(&self) -> bool {
        matches!(
            self,
            Self::Reply { bot: Some(_), told_threads, .. } if !told_threads.is_empty()
        )
    }

    /// Whether it is a reply of the conversation's own turns that holds more
    /// than its end. What a conversation counts, previews, reads and judges
    /// of its replies goes by these: a called bot's answer is counted and
    /// judged in its thread, and ends no turn here.
    pub fn is_own_reply(&self) -> bool {
        matches!(self, Self::Reply { .. }) && !self.holds_only_its_end() && !self.called_answer()
    }

    /// Whether it is the thread's question card still waiting for the
    /// operator: neither answered nor replaced by a newer one.
    pub fn waits_for_answer(&self) -> bool {
        matches!(
            self,
            Self::Ask {
                answer: None,
                replaced: false,
                ..
            }
        )
    }

    /// The bytes the item's text holds, counted against the conversation's
    /// cap.
    pub fn text_bytes(&self) -> usize {
        match self {
            Self::User {
                text,
                mentions,
                attachments,
                ..
            } => {
                text.len()
                    + mentions
                        .iter()
                        .map(|mention| mention.id.len() + mention.name.len())
                        .sum::<usize>()
                    + attachments
                        .iter()
                        .map(|file| file.name.len() + file.path.len())
                        .sum::<usize>()
            }
            Self::Reply { text, mentions, .. } => {
                text.len()
                    + mentions
                        .iter()
                        .map(|chip| chip.pane_id.len() + chip.name.len())
                        .sum::<usize>()
            }
            Self::Approval {
                command,
                folder,
                reason,
                options,
                answer,
                refusal,
                ..
            } => {
                command.len()
                    + options
                        .iter()
                        .map(|option| option.id.len() + option.name.len())
                        .sum::<usize>()
                    + [folder, reason, answer, refusal]
                        .into_iter()
                        .map(|text| text.as_ref().map_or(0, String::len))
                        .sum::<usize>()
            }
            Self::Notice { detail, .. } => detail.as_ref().map_or(0, String::len),
            Self::Model { model, effort, .. } => {
                model.as_ref().map_or(0, String::len) + effort.as_ref().map_or(0, String::len)
            }
            Self::Topic { .. } => 0,
            Self::Profile { name, .. } => name.as_ref().map_or(0, String::len),
            Self::Handed {
                name,
                agent_id,
                project,
                line,
                body,
                ..
            } => {
                name.len()
                    + agent_id.len()
                    + project.as_ref().map_or(0, String::len)
                    + line.len()
                    + body.len()
            }
            Self::Job { job_id, .. } => job_id.len(),
            Self::SessionEnd {
                agent_id,
                pane_id,
                name,
                ..
            } => agent_id.len() + pane_id.len() + name.len(),
            Self::MissionAnswer {
                mission,
                question,
                answer,
                node,
                ..
            } => {
                mission.len() + question.len() + answer.len() + node.as_ref().map_or(0, String::len)
            }
            Self::Letter {
                agent_id,
                pane_id,
                name,
                line,
                body,
                letter_id,
                ..
            } => {
                agent_id.len()
                    + pane_id.len()
                    + name.len()
                    + line.len()
                    + body.len()
                    + letter_id.len()
            }
            Self::Answered {
                agent_id,
                pane_id,
                name,
                sent,
                words,
                ..
            } => {
                agent_id.as_ref().map_or(0, String::len)
                    + pane_id.len()
                    + name.len()
                    + sent.len()
                    + words.as_ref().map_or(0, String::len)
            }
            Self::Ask {
                question,
                choices,
                session,
                answer,
                ..
            } => {
                question.len()
                    + choices.iter().map(String::len).sum::<usize>()
                    + session.as_ref().map_or(0, |session| {
                        session.agent_id.as_ref().map_or(0, String::len)
                            + session.pane_id.len()
                            + session.name.len()
                    })
                    + answer.as_ref().map_or(0, |answer| answer.text.len())
            }
        }
    }
}

/// A file the operator dropped, pasted or picked into Desk's composer
/// (PRD desk-2-ui B41): its name and size as the composer showed them, and
/// the path the window's hided staged it at, which the agent was given.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskAttachment {
    pub name: String,
    pub bytes: u64,
    pub path: String,
}

/// A file a reply carries: one its agent opened in its turn, on machine
/// `device` in the checkout at `root` there, by its absolute `path` (PRD
/// external-connections D-27, B15). An outside connection reads it as a path
/// of the core's machine, a device's file copied into Hide Bot's files.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskReplyFile {
    pub device: String,
    pub root: String,
    pub path: String,
}

/// The files one reply carries at most: a turn that opens more keeps the
/// newest.
pub const DESK_REPLY_FILES: usize = 8;

/// A session or project the operator named with `@`; the message's text
/// holds it as `@session(<id> <name>)` or `@project(<path> <name>)`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskMention {
    pub kind: DeskMentionKind,
    pub id: String,
    pub name: String,
}

/// A session a line of the conversation names, drawn as a chip with the
/// row's mark as the sidebar draws it now.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskSessionChip {
    pub pane_id: String,
    pub name: String,
    #[serde(default, skip_deserializing)]
    pub agent_kind: Option<String>,
    #[serde(default, skip_deserializing)]
    pub mark: Option<crate::agent_state::RowMark>,
}

/// A mission a reply names: its id, and the title the reply wrote, shown
/// while the app holds no mission of that id.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskMissionMention {
    pub id: String,
    pub title: String,
}

/// An automation a reply names (PRD bot-automation B7): its id, and the name
/// the reply wrote, shown while the app holds no automation of that id.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskAutomationMention {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskMentionKind {
    Session,
    Project,
    /// A Hide Bot thread, `@thread(<number> <title>)` (D-14).
    Thread,
}

/// How a stopped reply's turn ended: the operator's stop (`interrupted`) or
/// its program ending under it (`exited`), and how long it worked, from the
/// message that began it, else its start, to the end.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskReplyEnd {
    pub reason: crate::model::SessionEnd,
    pub worked_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskReplyState {
    Done,
    /// The operator stopped it, or the process ended under it.
    Stopped,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskCardKind {
    Command,
    Edit,
    /// A file read or search.
    Read,
    Other,
}

/// One option the agent's request offers (`hide_desk::permission::Choice`).
pub type DeskOption = hide_desk::permission::Choice;

/// The kind of an option (`hide_desk::permission::ChoiceKind`).
pub type DeskOptionKind = hide_desk::permission::ChoiceKind;

/// What a Hide Bot thread's agent did in one of its sessions' prompts
/// (`DeskItem::Answered`): typed words, picked with Enter, or refused with
/// Esc or Ctrl-C. Which choice it picked is not named: nothing the core holds
/// establishes the row its keys landed on (operator 2026-12-04).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskAnswered {
    Typed,
    Chose,
    Refused,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskApprovalState {
    Waiting,
    /// One of the agent's allowing options; `chosen` says which kind. A
    /// store from before D-92 says `allowed_conversation` for a card it
    /// allowed for the rest of its conversation.
    #[serde(alias = "allowed_conversation")]
    Allowed,
    Rejected,
    /// A new conversation, a restart or the process's end closed it
    /// unanswered, which the agent read as a refusal (D-52).
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskNotice {
    /// The agent's adapter is being installed.
    Preparing,
    /// The process ended; `다시 시작` starts it again.
    HostStopped,
    /// The session before could not be resumed, so a new one started.
    ResumeFailed,
    LoginNeeded,
    /// A profile's account refused the sign-in (mission-132): the detail is
    /// the profile's name; it signs in from Settings › Agents, since its
    /// account is the profile's and no one command reaches it on every agent.
    ProfileLoginNeeded,
    InstallFailed,
    /// The turn failed; the detail is the agent's own one-line reason, when
    /// it gave one.
    TurnFailed,
    /// A file the message named was gone, so the agent was not asked and the
    /// message went back to the operator's input (PRD desk-2-ui B41).
    AttachmentsGone,
    /// The message starts with a command Desk keeps from this agent (its
    /// definition's `[desk] left_out`), so it was not sent.
    CommandLeftOut,
    /// The message starts with a command its agent listed that starts the
    /// session over (`[desk] restart`), in the room, so it was not sent: the
    /// room starts over with `새 주제로 시작` (mission-163).
    RestartInRoom,
    /// The agent the operator picked for the thread could not open its
    /// session (mission-163): the thread stays on its own agent, held, and
    /// `다시 시작` goes on there while another pick tries again.
    SwitchFailed,
    /// An older part of this conversation could not be read.
    HistoryGap,
    /// A bot joined the thread as a guest (PRD bot-to-bot-talk 3, 화면
    /// 7); the detail is its id. An older reader drops it.
    GuestJoined,
    /// A bot that took part left, deleted (PRD bot-to-bot-talk 5); the
    /// detail is its id, and what it said stays.
    GuestLeft,
    /// A call to a guest waited five minutes for a seat and was taken
    /// back, its count returned (PRD bot-to-bot-talk 5); the detail is the
    /// guest's id.
    SeatsFull,
    /// A call to a guest was taken back, its count returned, as the guest's
    /// agent could not run for five minutes (signed out, switched off or not
    /// installed; mission-194); the detail is the guest's id. An older phone
    /// reads past it.
    BotHeld,
    /// A message never reached `bot`, a bot of another device (PRD
    /// bot-other-device 5): the detail is the code its device, or this one,
    /// refused it with (`desk_bot_unknown`, `desk_off`, `agent_not_ready`,
    /// `machine_not_permitted`), or a call was taken back from `bot`, whose
    /// device was away for five minutes. The count of a call that reached no
    /// one went back.
    BotRefused,
    /// A notice this build no longer makes or does not know, read from a
    /// store written by another (`blocked` and `no_ask_mode` before D-92):
    /// reading the store drops it, so it is never sent.
    #[serde(other)]
    #[cfg_attr(test, schemars(skip))]
    Retired,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskLocation {
    /// The agent picks per task, as its instructions say.
    #[default]
    Desk,
    /// Every task on a new worktree.
    Worktree,
    /// Every task in the checkout as it is.
    Checkout,
}

/// Settings › 봇: what every Hide bot shares. The snapshot carries it as
/// it is; the store writes it through [`settings_file`], which keeps the
/// fields an older Hide reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskSettings {
    /// Settings › Bots' Hide Bot switch: on for an install that never saved
    /// Desk's settings, and as saved otherwise (PRD external-connections
    /// D-41, B43). While off no entry to Desk is drawn, its process does not
    /// run and every `desk_*` event but this setting is refused; its
    /// sessions stay ordinary sessions.
    pub enabled: bool,
    /// The default bot's agent, copied here only for an older Hide, which
    /// reads it as the agent a new conversation starts with (B8); the bot's
    /// ⚙ is where it is chosen, so no window reads it.
    #[serde(skip_serializing)]
    pub default_agent: Option<AdapterId>,
    pub location: DeskLocation,
    /// Hide Bot's conversations answering at once, each in a seat of its
    /// own (PRD hide-bot-threads D-07): 1 to [`DESK_THREADS_CAP_MAX`], or
    /// none for no limit, the default (mission-135). With no limit only the
    /// seats' memory together, half the machine's (`max_seats_rss_bytes`,
    /// `runtime/desk/seats.rs`), holds how many run.
    pub threads_cap: Option<u16>,
}

/// The most a typed conversation cap takes: every thread a store keeps
/// (`crate::desk::thread_store::MAX_THREADS`), past which a number limits
/// nothing.
pub const DESK_THREADS_CAP_MAX: u16 = 1000;

/// The most Hide Bot boxes the core holds as written in, each of which may
/// open a seat ahead of its message (mission-132).
pub const DESK_MAX_WRITING: usize = 16;

impl Default for DeskSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            default_agent: None,
            location: DeskLocation::Desk,
            threads_cap: None,
        }
    }
}

/// [`DeskSettings`] as `desk.json` keeps them (mission-135). An older Hide
/// requires `cap` (its sessions cap, gone since) and reads `threads_cap` as
/// 1..8, so both are written as it reads them: `cap` 8, its default, and
/// `threads_cap` the conversation cap, or 8, its most, for no limit and for
/// any number past it. This Hide's own value is `threads_limit`, `"none"` or
/// a number; a store without it, which an older Hide wrote, reads
/// `threads_cap` 8 (its default and most) as no limit and a smaller number
/// as that number.
pub(crate) mod settings_file {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{AdapterId, DESK_THREADS_CAP_MAX, DeskLocation, DeskSettings};

    /// An older Hide's most, and its default, for both of its caps.
    const OLDER_MOST: u8 = 8;

    #[derive(Serialize, Deserialize)]
    struct File {
        #[serde(default)]
        enabled: bool,
        default_agent: Option<AdapterId>,
        location: DeskLocation,
        /// Read by an older Hide only.
        #[serde(default = "older_most", skip_deserializing)]
        cap: u8,
        // An old file may include "permission". Like any unknown field
        // it is ignored on input and never written back.
        #[serde(default = "older_most")]
        threads_cap: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        threads_limit: Option<Limit>,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Limit {
        At(u16),
        Word(NoLimit),
    }

    #[derive(Serialize, Deserialize)]
    enum NoLimit {
        #[serde(rename = "none")]
        None,
    }

    fn older_most() -> u8 {
        OLDER_MOST
    }

    pub(crate) fn serialize<S: Serializer>(
        settings: &DeskSettings,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        File {
            enabled: settings.enabled,
            default_agent: settings.default_agent,
            location: settings.location,
            cap: OLDER_MOST,
            threads_cap: settings.threads_cap.map_or(OLDER_MOST, |cap| {
                u8::try_from(cap).map_or(OLDER_MOST, |cap| cap.min(OLDER_MOST))
            }),
            threads_limit: Some(
                settings
                    .threads_cap
                    .map_or(Limit::Word(NoLimit::None), Limit::At),
            ),
        }
        .serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<DeskSettings, D::Error> {
        let file = File::deserialize(deserializer)?;
        let threads_cap = match file.threads_limit {
            Some(Limit::Word(NoLimit::None)) => None,
            // A number out of range, written by hand, is held to the range.
            Some(Limit::At(cap)) => Some(cap.clamp(1, DESK_THREADS_CAP_MAX)),
            None if file.threads_cap >= OLDER_MOST => None,
            None => Some(u16::from(file.threads_cap.max(1))),
        };
        Ok(DeskSettings {
            enabled: file.enabled,
            default_agent: file.default_agent,
            location: file.location,
            threads_cap,
        })
    }
}

/// The replies being written: each running turn's text so far.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskLive"))]
pub struct DeskLiveSnapshot {
    /// Each thread's turn being written, by thread number (PRD
    /// hide-bot-threads D-06).
    pub threads: std::collections::BTreeMap<u64, DeskLiveTurn>,
    /// The boxes whose seat opens ahead of their post (mission-132).
    #[serde(skip_serializing_if = "DeskOpening::is_empty")]
    pub opening: DeskOpening,
}

/// The boxes whose seat's process opens while they are written in, before
/// any post of theirs (mission-132): each says `준비 중` until it is ready.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskOpening {
    /// Threads' reply boxes, by number.
    pub threads: Vec<u64>,
    /// Bots' boxes for a new post, by bot id.
    pub bots: Vec<String>,
}

impl DeskOpening {
    pub fn is_empty(&self) -> bool {
        self.threads.is_empty() && self.bots.is_empty()
    }
}

/// What Desk's agent does with its newest tool call, in the working line's
/// words.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskStepKind {
    Sessions,
    Files,
    Letters,
    Starts,
    Other,
}

impl From<hide_desk::permission::Step> for DeskStepKind {
    fn from(step: hide_desk::permission::Step) -> Self {
        use hide_desk::permission::Step;
        match step {
            Step::Sessions => Self::Sessions,
            Step::Files => Self::Files,
            Step::Letter => Self::Letters,
            Step::Start => Self::Starts,
            Step::Other => Self::Other,
        }
    }
}

/// Where Desk's agent compacted its conversation during a turn, as the
/// reader of its record marks it (`_meta.hide.compaction`): `at`, the bytes
/// of the turn's words written before it, `before`, how many of the turn's
/// lines stand before it, and `at_ms`, when the record wrote it. It is kept
/// beside the lines, never among them, so an older screen, which cuts the
/// words at every line, draws the turn as it did (mission-124
/// compaction-line).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskCompaction {
    pub at: usize,
    pub before: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
}

/// One thing Desk's agent did in a turn besides its words, in the order it
/// came (mockup v3 section 8), with where in the reply's words it came
/// (`at`, the bytes of `text` written before it): the screen cuts the words
/// there and folds the calls between them as a session's thread folds its
/// own (`conversationTurns` in `web/src/components/conversation/rows.ts`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskTurnLine {
    /// A tool call in the shape a session's thread keeps it: an ACP
    /// `tool_call` update with every update of it merged in, cut to what a
    /// line shows (`crate::desk::kept_call`). Or where the agent's
    /// background work started or ended, as its own record says it: the
    /// session reader's `bg:<task>` update, which no ACP stream carries
    /// (`crate::desk::kept_mark`). An `agent_message_chunk` here is
    /// the agent's progress before a call, kept at its place on the rail.
    Tool {
        at: usize,
        #[cfg_attr(test, schemars(with = "super::session_thread::ThreadUpdate"))]
        call: serde_json::Value,
    },
    /// A thought the agent showed, its pieces joined and cut at
    /// `crate::desk::MAX_THOUGHT_BYTES`.
    Thought { at: usize, text: String },
    /// The conversation's item `id` came here, while the turn ran: a
    /// session Desk started, a letter it sent, a card it asked.
    Item { at: usize, id: u64 },
}

impl DeskTurnLine {
    pub fn at(&self) -> usize {
        match self {
            Self::Tool { at, .. } | Self::Thought { at, .. } | Self::Item { at, .. } => *at,
        }
    }

    pub(crate) fn rebase(&mut self, start: usize) {
        match self {
            Self::Tool { at, .. } | Self::Thought { at, .. } | Self::Item { at, .. } => {
                *at = at.saturating_sub(start);
            }
        }
    }

    /// The bytes it holds, counted against the turn's and the record's line
    /// caps.
    pub fn bytes(&self) -> usize {
        match self {
            Self::Tool { call, .. } => desk_value_bytes(call),
            Self::Thought { text, .. } => text.len(),
            Self::Item { .. } => 0,
        }
    }
}

/// The text a JSON value holds: its keys and strings, each number and
/// literal counted as eight bytes.
pub(crate) fn desk_value_bytes(value: &serde_json::Value) -> usize {
    use serde_json::Value;
    match value {
        Value::String(text) => text.len(),
        Value::Array(items) => items.iter().map(desk_value_bytes).sum(),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, value)| key.len() + desk_value_bytes(value))
            .sum(),
        Value::Null | Value::Bool(_) | Value::Number(_) => 8,
    }
}

/// The step counts a reply carried before its `lines`, written as zeros
/// (`{"sessions":0,…}`) on the wire and in the record, and never read back.
/// A screen loaded before `lines` came is not reloaded when the core is
/// replaced, and it reads `steps[kind]` on every reply (`DeskReplySteps`,
/// removed in mission-115), so without it that screen throws on Desk's first
/// reply. Remove it once no such screen can still be open.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OldSteps;

impl Serialize for OldSteps {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(5))?;
        for kind in ["sessions", "files", "letters", "starts", "other"] {
            map.serialize_entry(kind, &0)?;
        }
        map.end()
    }
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

/// A Hide Bot thread's one state, decided once by the core (PRD
/// hide-bot-threads D-11), in the order the first that holds wins.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskThreadState {
    /// It puts up a 내 차례 line, the one value its `확인할 것` shows: a
    /// card waits in it, it or Hide AI asks a question, a mission it records
    /// asks, or a session it keeps calls the operator (with-hide/hide#3838).
    Asking,
    /// Its seat starts, or Hide Bot writes its answer.
    Thinking,
    /// It waits for a seat (`wait` is its place).
    Waiting,
    /// Its process died or a cap ended it, its agent refused its sign-in,
    /// its line is stopped with ■, or a failed turn was not tried again.
    Stopped,
    /// A session it started waits, starts, works, or is open on a device
    /// that is not connected, or work its bot left running after its turn
    /// goes on.
    Working,
    Done,
}

/// Why a thread's agent cannot take a reply now (D-10).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskThreadBlocked {
    AgentOff,
    NotInstalled,
    SignedOut,
    NodeMissing,
    InstallFailed,
}

/// Where a bot's source conversation comes from (mission-156, decision E2):
/// one thread per bot and source that every message from that place joins,
/// kept off the room's center list, which holds only the threads a person
/// started in Hide (E3). Its line's `source` says so; a thread with none is
/// an ordinary thread.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskThreadSource {
    /// Asked with the hotkey from the small window over another app.
    Hotkey,
    /// The bot's lasting conversation in the room.
    Conversation,
    /// The following places label outside posts. A window cannot select them.
    Connection,
    Program,
    Terminal,
}

/// The first send of a draft names its conversation item. A shortcut
/// instead places the item and starts its thread together.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum DeskThreadStart {
    #[serde(rename = "new")]
    New,
    #[serde(untagged)]
    Message { conversation: u64, item: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskThreadOpenedBy {
    Operator,
    Bot,
    Automation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskThreadAskedIn {
    Conversation,
    Thread,
}

/// The item id survives paging and archival. The opener and the place
/// work was requested are independent of the author of that item.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadOrigin {
    pub conversation: u64,
    pub item: u64,
    pub opened_by: DeskThreadOpenedBy,
    pub asked_in: DeskThreadAskedIn,
}

/// The most bytes of what a source message tells its agent alone about
/// where it was asked (`DeskThreadSend::context`): a hotkey's bundle is cut
/// at 16,000 characters of text and 80 elements before it is written as
/// lines (`web/src/hostAsk.ts`, `ASK_LIMITS`), well under this.
pub const DESK_CONTEXT_BYTES: usize = 128 * 1024;

/// Who wrote a post (PRD external-connections D-29): the operator, an
/// automation whose time wrote it (PRD bot-automation D-07), or an outside
/// connection. A thread's opener (D-20) is its first post's author, which
/// the threads' index keeps beside its title.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskThreadOpener {
    Operator {
        /// Display attribution only. Older readers still see an operator.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    /// The automation `id`, with its name and the day it posted (`MM-DD` on
    /// the machine's wall clock) as they were then: the thread's title
    /// (D-16), which a later rename of the automation leaves as it was.
    Automation {
        id: String,
        name: String,
        day: String,
        /// The run whose message this is in the automation's one thread, and
        /// how it ended as its agent reported (round-3, ADR 0070); none on a
        /// post from before one thread per automation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run: Option<crate::automations::RunMark>,
    },
    /// The connection `id` (`hide_core::access`), with its name as it was
    /// when it wrote, which a later disconnect leaves as it was (B11).
    Connection {
        id: String,
        name: String,
    },
    Bot {
        id: String,
        name: String,
    },
}

impl Default for DeskThreadOpener {
    fn default() -> Self {
        Self::Operator { from: None }
    }
}

impl DeskThreadOpener {
    /// Whether the operator wrote it in Hide themselves, through no program.
    pub(crate) fn is_plain_operator(&self) -> bool {
        matches!(self, Self::Operator { from: None })
    }

    /// The automation and the number of its run whose message this is; none
    /// for every other author, and for an automation's post from before one
    /// thread per automation, whose run ended as it was posted.
    pub(crate) fn run(&self) -> Option<(&str, u64)> {
        match self {
            Self::Automation {
                id, run: Some(run), ..
            } => Some((id, run.number)),
            _ => None,
        }
    }

    pub(crate) fn program(&self) -> Option<&str> {
        match self {
            Self::Operator { from } => from.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn connection_name(&self) -> Option<&str> {
        match self {
            Self::Connection { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Its name as `hide thread` prints it (D-20).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Operator { .. } => "operator",
            Self::Automation { .. } => "automation",
            Self::Connection { .. } => "connection",
            Self::Bot { .. } => "bot",
        }
    }

    /// Whether the operator wrote it, including through a local program.
    pub fn is_operator(&self) -> bool {
        matches!(self, Self::Operator { .. })
    }

    /// Whether `other` is the same writer, whatever name each kept.
    pub fn same_writer(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Operator { from: one }, Self::Operator { from: two }) => one == two,
            (Self::Automation { id: one, .. }, Self::Automation { id: two, .. })
            | (Self::Bot { id: one, .. }, Self::Bot { id: two, .. })
            | (Self::Connection { id: one, .. }, Self::Connection { id: two, .. }) => one == two,
            _ => false,
        }
    }

    /// The connection that wrote it, if one did.
    pub fn connection(&self) -> Option<&str> {
        match self {
            Self::Connection { id, .. } => Some(id),
            Self::Operator { .. } | Self::Automation { .. } | Self::Bot { .. } => None,
        }
    }

    /// The automation that opened it, if one did.
    pub fn automation(&self) -> Option<&str> {
        match self {
            Self::Automation { id, .. } => Some(id),
            Self::Operator { .. } | Self::Connection { .. } | Self::Bot { .. } => None,
        }
    }
}

/// What a thread's row shows under its post (B7): the last reply's words
/// from their first line, at most 200 characters, whose first line with
/// words once Markdown marks are dropped the row draws; or for a reply with
/// no words its session card or handed letter.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskThreadPreview {
    Text { text: String },
    Job { job_id: String },
    Handed { name: String, line: String },
}

/// One thread as the center list and every reader of it shows it (D-16).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadRow {
    pub number: u64,
    /// The bot whose room it is in (PRD Hide Bot 2 D-06).
    pub bot: String,
    pub opener: DeskThreadOpener,
    /// The place its bot's source conversation comes from (mission-156):
    /// such a row is not in the center list's rows but in the section's
    /// `sources`; absent for an ordinary thread and from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<DeskThreadSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<DeskThreadOrigin>,
    pub at_unix_ms: u64,
    pub last_at_unix_ms: u64,
    /// When the operator last wrote in it themselves
    /// (`ThreadLine::operator_at`): ⌘K's 이어서 lists by it. Absent when
    /// they never did, and from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator_at_unix_ms: Option<u64>,
    /// When Hide Bot sent the reply used for this row's preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reply_at_unix_ms: Option<u64>,
    /// The agent it runs to its end; none only for the thread moved from an
    /// earlier Desk that named none, until its first reply.
    pub agent: Option<AdapterId>,
    /// Hide AI's short title of the thread, the goal of its conversation
    /// as a session's title is, renamed when its flow changes (PRD
    /// bot-thread-analysis D-05, B1); its first post's first line, at most
    /// 120 characters, with no line break or control character
    /// (`thread_title`), before Hide AI named it, while Hide AI is off, and
    /// for an automation's thread, which its name and day title (D-13, B3).
    pub title: String,
    /// Its first post, cut at 400 bytes; chips read as their names. The
    /// title's hover shows it and the searches match it (D-06, B2, B4).
    pub text: String,
    pub text_cut: bool,
    /// Hide AI's line for the turn its bot runs now, its turn start's as a
    /// session's working line is (D-07, B6); absent before that line came,
    /// once the turn ended, and with Hide AI off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_line: Option<String>,
    /// The files its first post carried.
    pub files: u32,
    /// The first of them, at most three, which the row draws (D-31); the
    /// rest are counted from `files`.
    pub attachments: Vec<DeskAttachment>,
    pub preview: Option<DeskThreadPreview>,
    /// Hide AI's one line about the reply `preview` shows (D-30); none
    /// before its read lands, with Hide AI off or failing, and for a reply
    /// with no words.
    pub summary: Option<String>,
    /// The operator's messages after the first and Hide Bot's replies.
    pub replies: u32,
    /// The projects the thread worked in, the core's record, each once, in
    /// the order it recorded them (operator decision 2026-12-04): its bot's
    /// start folder at the start, the projects its sessions started in and
    /// those whose files and pages its bot opened, at most
    /// `MAX_THREAD_PROJECTS`; the row names those other than its bot's start
    /// folder (drawing ⑫), and the room's filter reads them; none from a
    /// core before them.
    #[serde(default)]
    pub projects: Vec<DeskThreadProject>,
    /// `projects` is not every project the thread worked in: its record lost
    /// one at its cap (`MAX_THREAD_PROJECTS`, review round 1 O1). No screen
    /// shows it, as the operator cannot act on it; absent while whole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projects_cut: bool,
    /// The sessions it started, the cancelled left out.
    pub sessions: u32,
    /// Its sessions that still run (a mission's Conductor one of them
    /// became, and its workers, among them), which keep running as the
    /// operator's own when the thread is deleted; none from a core before it.
    #[serde(default)]
    pub running: u32,
    /// What `스레드 지우기…` offers to end with it and what it leaves
    /// (with-hide/hide#3784), while any of its sessions runs; none
    /// otherwise and from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<DeskThreadEnding>,
    /// The work its agent started in the background and its record has not
    /// said ended, while the process that runs it lives (mission-135
    /// running-tray-bot): what the `도는 중` line over its box lists after
    /// its sessions, as a session's conversation lists its own.
    #[serde(flatten)]
    pub work: DeskRunningWork,
    pub state: DeskThreadState,
    /// ■ stops something in it on this machine: its seat runs a turn, a card
    /// it waits on and its opening included, as `desk_live` says, which a
    /// phone is not sent, or a guest's seat runs one or is about to. Absent
    /// otherwise and from a core before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answering: bool,
    /// Its place in the seat line, from 1, while `waiting`.
    pub wait: Option<u32>,
    /// Since when it waits for a seat, while `waiting` and before a turn
    /// starts: the time the room's reply bar counts its working line from,
    /// as the thread's own conversation does (mission-132; a running turn's
    /// `desk_live` gives its own). None otherwise and from a core before it.
    #[serde(default)]
    pub waiting_since_unix_ms: Option<u64>,
    /// It holds something for the operator to read, by the rule its mark
    /// follows: over work of its own that goes on, only a finished answer to
    /// them, a mission's end or a reply they marked unread.
    pub unread: bool,
    /// Its state as the sidebar's status mark draws a task row's (D-30), read
    /// as a session whose parent is its bot: `turn` while it asks, `going`
    /// while its bot thinks, `waiting` while it waits for its bot to take a
    /// message or a session it started works, `done` (green) or `unread` at
    /// rest with a reply not read, as a session's finished turn to read,
    /// `quiet` otherwise (stopped is a word on its last line); it is the
    /// thread's one dot (operator decision 2026-12-06).
    pub mark: crate::agent_state::RowMark,
    /// A `turn` drawn hollow: the ask has left Needs You because the operator
    /// read it (its bot's question, or a reply or a session's ask Hide AI
    /// read as one), as a session's question does. A card that waits, a
    /// session's call and a mission's question stay filled, read or not,
    /// until answered, or for a session's call folded.
    pub mark_read: bool,
    pub blocked: Option<DeskThreadBlocked>,
    /// The usage limit its last turn stopped at, until it goes on; absent
    /// otherwise and from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<DeskLimit>,
    /// It stands stopped and left no answer unfinished: the operator stopped
    /// the mission it conducts, or its process ended with everything
    /// answered. A screen then says no failure and offers no `다시 시도`;
    /// absent otherwise and from a core before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_settled: bool,
    /// What the sessions it started made, which its head draws as
    /// `뷰 N · 미션 · PR` on every screen (`DeskThreadMade`); absent while
    /// they made nothing and from a core before it.
    #[serde(default, skip_serializing_if = "DeskThreadMade::is_empty")]
    pub made: DeskThreadMade,
    /// The missions its line records that ask the operator now, the one
    /// that asked first first, none the operator put away
    /// (with-hide/hide#3802): the one choice its 내 차례 line, its card over
    /// the box and the missions' own lines all read, whatever `made` cuts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asking_missions: Vec<String>,
    /// Every mission its line records, oldest first, at most
    /// `MAX_THREAD_MISSIONS` (with-hide/hide#3802): each finished one
    /// leaves its completion card in the thread, which the head's chips,
    /// cut to the open and the newest, would lose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<String>,
    /// The missions its row stands for on the operator's lists, each worn
    /// as its chip (operator decision 2026-12-11, mission-147): those still
    /// open as `child_work` orders them, then those that closed since a
    /// window last showed the thread, oldest first, which make it a line to
    /// read. The one list every screen's thread row draws.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_missions: Vec<String>,
    /// When it last moved, or a session of a mission it stands for did
    /// (mission-147): the time its row at work shows, the Conductor's own row
    /// having said how long since that session moved. `last_at_unix_ms` while
    /// it stands for no mission.
    #[serde(default)]
    pub moved_at_unix_ms: u64,
    /// When the newest of the missions it has to read the end of closed
    /// (`ended_missions`, mission-147), the time its line to read stands by
    /// when later than its last reply; absent while none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
    /// What its missions and the sessions it started do now while any of
    /// them works or waits on the operator, which its reply bar's lines
    /// under it show whatever its bot does (operator decision 2026-12-10,
    /// child-working-9 B); absent while none does and from a core before it.
    #[serde(default, skip_serializing_if = "DeskThreadChildWork::is_empty")]
    pub child_work: DeskThreadChildWork,
    /// The bot that leads it when it is not its room's bot (PRD
    /// bot-to-bot-talk 3): its replies wear that bot's face, and a message
    /// with no `@` goes to it. Absent when the room's bot leads, and from a
    /// core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// The operator called its lead with `@` in the room's conversation,
    /// where that bot answers under its own name: a screen draws the thread
    /// under that bot's message there, not under the operator's. Absent on
    /// every other thread, and from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_room: Option<DeskThreadInRoom>,
    /// The bots taking part in it, its lead first, while more than its
    /// room's own bot alone does: at most [`DESK_THREAD_BOTS_MAX`]. Absent
    /// otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<DeskThreadParticipant>,
    /// Its talk between bots and the count it used (`주고받기 n / N`,
    /// `받으면 끝`, PRD 3, 4); absent while bots never called each other in
    /// it, and from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk: Option<DeskThreadTalk>,
    /// The bots of other devices that take or took part in it (PRD
    /// bot-other-device), each by the id its lead, participants, replies,
    /// calls and cards name it by: its name, face and device, and why it
    /// cannot be reached now. Kept once it left, so what it wrote stays its
    /// own. Absent while there are none and from a core before them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub device_bots: Vec<DeskDeviceBot>,
    /// The device whose connection it waits for (화면 4): a bot of that
    /// device has work, an answer or a card of this thread under way there
    /// while the two are not connected. It goes on by itself, and a card of
    /// that device takes no answer meanwhile. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconnecting: Option<DeskReconnecting>,
    /// Where its conversation stands (`ThreadLine::stand`): it moves when
    /// something is said or asked in it and for nothing else, which a phone
    /// compares before words said with no link go by themselves
    /// (mission-186). Empty while the core does not know it, and from a core
    /// before it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stand: String,
    /// Moves on every change of the thread, so a window holding it reads it
    /// again.
    pub rev: u64,
}

impl DeskThreadRow {
    /// When its line to read stands by: its last reply, or the end of a
    /// mission it has to read when that is later (mission-147).
    pub(crate) fn read_since_unix_ms(&self) -> u64 {
        self.last_reply_at_unix_ms
            .unwrap_or(self.last_at_unix_ms)
            .max(self.ended_at_unix_ms.unwrap_or_default())
    }
}

/// What a thread answered in its room's conversation
/// ([`DeskThreadRow::in_room`]).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadInRoom {
    /// Its answers there, the newest last; absent until one came.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<DeskRoomAnswer>,
    /// Its last reply is that answer, so a line under it has nothing new to
    /// say of a reply.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub current: bool,
}

/// Item `item` of a room's conversation is a copy of reply `reply` of the
/// thread.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskRoomAnswer {
    pub item: u64,
    pub reply: u64,
}

/// The device a thread waits for ([`DeskThreadRow::reconnecting`]).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskReconnecting {
    pub device_id: String,
    pub device: String,
}

/// A bot taking part in a thread (PRD bot-to-bot-talk 3, 4).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadParticipant {
    pub bot: String,
    pub role: DeskParticipantRole,
    /// What it does there now, its own seat's state; the thread's `state`
    /// is all of them together.
    pub state: DeskThreadState,
}

/// How a bot takes part in a thread.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskParticipantRole {
    /// It takes the person's messages with no `@`, or with several, in its
    /// own seat, and answers for the thread.
    Lead,
    /// A person's `@` or a bot's call brought it in, in a seat of its own.
    Guest,
    /// The room's bot that called the lead from its conversation, where it
    /// speaks.
    Caller,
}

/// A thread's talk between bots as every screen draws it (PRD 3, 4).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadTalk {
    /// The calls it made, `주고받기 used / total`.
    pub used: u32,
    pub total: u32,
    /// What ends it, as its first call said (`받으면 끝`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
    /// The bot that made its first call, which writes the question when its
    /// count runs out (`<starter>의 질문`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter: Option<String>,
    /// The message of the call the count stopped (`주고받기를 다 써서
    /// 멈춤`), which `more` sends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<u64>,
    /// Its count is used up with no conclusion: only a question to the
    /// person is left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub out: bool,
    /// `3번 더` stands on its question, with a call held or none: a press
    /// (`talk_more`) adds three calls and sends the call the count stopped,
    /// or, with none held, wakes the bot that asked to call again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// The reply that concluded it, a turn that called nobody, which went
    /// back to the bot that called (`결론`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
}

/// A bot's message that woke another bot in a thread (PRD 3, `@로 깨움 · k`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskCall {
    /// The bot it woke, by id.
    pub to: String,
    /// Its place in the talk, from 1.
    pub n: u32,
}

/// What a thread's missions and the sessions it started do now
/// ([`DeskThreadRow::child_work`]), read by the same pass that reads its
/// state (`SpawnedFacts`), so its lines and its dot never disagree.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadChildWork {
    /// The missions its line records that are still open (planning, running
    /// or waiting on a merge), those that ask the operator first, the one
    /// that asked first first, then the newest; the screen draws each from
    /// the mission's own record.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<String>,
    /// The sessions it started that conduct none of those missions and
    /// work, newest started first, after the one its 내 차례 line calls the
    /// operator about, which stands first with what it asks; a session that
    /// asks only its bot, which takes it up, is not listed, so this line
    /// and the row's dot never disagree on whose turn it is (operator,
    /// 2026-12-10). At most `MAX_SPAWNED`, a thread's own cap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<DeskThreadChildSession>,
}

impl DeskThreadChildWork {
    pub fn is_empty(&self) -> bool {
        self.missions.is_empty() && self.sessions.is_empty()
    }
}

/// One session a thread started that works or that its thread calls the
/// operator about, as its card names it: what a press opens (`pane_id`, none
/// while it waits in Desk's queue or starts), its name and agent, and what
/// it waits for.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadChildSession {
    /// Its card's id, the spawn's intent.
    pub job: String,
    pub pane_id: Option<String>,
    pub title: String,
    pub agent_kind: String,
    /// Its sidebar row's mark, as every list draws the session; none while
    /// it has no row (waiting in Desk's queue, starting).
    pub mark: Option<crate::agent_state::RowMark>,
    /// What it asks the operator, while its thread's 내 차례 line calls the
    /// operator about it; none while it works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<DeskAskKind>,
    /// When its thread started it.
    pub started_at_unix_ms: u64,
}

/// The most Views a thread's row carries of what its sessions made, those
/// not looked at first, then the newest; past it `more` says the rest were
/// left out, and the phone's 볼 것 list of the thread reads them all
/// (`Runtime::thread_looks`).
pub const DESK_THREAD_MADE_OUTPUTS: usize = 12;
/// The most missions and pull requests a thread's row carries of what its
/// sessions made, the open ones first, then the newest; a cut is said in
/// `cut`.
pub const DESK_THREAD_MADE_MISSIONS: usize = 8;
pub const DESK_THREAD_MADE_PULLS: usize = 12;

/// What the sessions a Hide Bot thread started made (PRD Hide Bot 2 D-43,
/// B47; mission-135), decided once in the core and read by the desktop's
/// thread head and the phone's alike: the Views each session opened and the
/// ones the thread's bot opened in it, each file or page once, not a pull
/// request; the missions they lead, each once; and their pull requests with
/// their descendants', each once, with the pane of the session whose list
/// holds it. Each list has what the operator would still act on first
/// (`made.rs`, `Gather::done`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadMade {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<DeskThreadOutput>,
    /// Older Views were left out of `outputs`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// The missions, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pulls: Vec<DeskThreadPull>,
    /// Missions or pull requests past their cap were left out; no screen
    /// shows it, as the operator cannot act on it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

impl DeskThreadMade {
    pub fn is_empty(&self) -> bool {
        self.outputs.is_empty() && self.missions.is_empty() && self.pulls.is_empty()
    }
}

/// One View a thread's sessions or its bot opened, with the project of the
/// session that opened it, which a press opens it in; none for the bot's.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadOutput {
    #[serde(flatten)]
    pub output: DeskJobOutput,
    #[serde(default)]
    pub project: Option<String>,
}

/// One pull request a thread's sessions made, with the pane of the session
/// whose list holds it, which a press opens it as.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadPull {
    #[serde(flatten)]
    pub pull: crate::agent_state::work::family::SessionPull,
    pub pane: String,
}

/// The work an agent runs in the background, counted and named as a pane
/// row counts and names its subagents (`SidebarAgentSnapshot::subagents`
/// and `subagent_rows`), with one type for each: its subagents, then its
/// commands and watches, each counted whole and named oldest first, no more
/// than it counts; the ones counted and not named are a row's `외 n개`. A
/// thread's agent's comes from its record, the starts no end named since
/// (`runtime/desk/record.rs`), and the subagents its running turn waits on
/// from that turn's calls (`runtime/desk/seat.rs`); an agent that says
/// neither has none. Absent while empty.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskRunningWork {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub subagents: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subagent_rows: Vec<crate::model::SubagentRowSnapshot>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub background: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub background_rows: Vec<crate::model::SubagentRowSnapshot>,
}

impl DeskRunningWork {
    /// Whether a piece of it is named by its start, which its end takes off:
    /// work only counted may have ended without saying which it was.
    pub fn named(&self) -> bool {
        !self.subagent_rows.is_empty() || !self.background_rows.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.subagents == 0 && self.background == 0
    }
}

/// A project a thread worked in as every screen names it: the catalog's id,
/// which the room's filter keeps, the catalog's name while Hide lists it,
/// else the name it was recorded under, and `gone` while it is one of this
/// machine's the catalog no longer lists (`GoneProjects`, the one judge; a
/// device's never is), which a screen draws dimmed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadProject {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub gone: bool,
}

/// What a Hide Bot thread asks the operator (D-29). Read back by the phone's
/// page of a thread (`tally::phone::bot_thread`), which reads its question in
/// this one shape.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskThreadAskKind {
    /// A card waits; it stays until it is answered or closed.
    Approval { card: DeskCardKind },
    /// Hide AI read the last reply as a question; it leaves Needs You once
    /// read and stays the thread's open question until answered or folded.
    Question { line: String },
    /// The thread's agent asks the operator with its card (`hide thread
    /// ask`, PRD Hide Bot 2 B18); it leaves Needs You once read, as a
    /// session's question does, and stays the thread's open question until
    /// answered or folded.
    Bot { line: String },
    /// A session the thread started asks and the thread cannot answer it
    /// (it is stopped or its agent signed out, B19), its turn ended with
    /// the question still standing (B45), or it is a step only a person
    /// takes (a sign-in or a permission, B17); it leaves once the session
    /// no longer asks, or the thread's turn takes it up again.
    Session {
        name: String,
        pane_id: String,
        line: String,
        /// What stopped it, while it stands on a screen only a person ends
        /// (`AskSubject::Screen`, the session row's own `ask_subject`),
        /// which the window words in place of `line`, then empty.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subject: Option<crate::model::AskSubject>,
        /// What it waits on, as the session's card says it (a question,
        /// an approval, a block), which a window words after the name
        /// while `line` says nothing (mission-147: a native approval left no
        /// words); none for a letter.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asks: Option<DeskAskKind>,
    },
    /// A mission a session the thread started conducts asks the operator
    /// (with-hide/hide#3802, operator decision 2026-12-09): in 내 차례 the
    /// question calls once, as its thread's line, and the mission's own line
    /// stands there only while Hide Bot calls no one. `line` is its
    /// decision's words, none for a gate, a merge or a raise, which the
    /// thread's card shows. It leaves once the mission asks nothing.
    Mission {
        mission: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<String>,
    },
}

/// A Hide Bot thread's Needs You line (D-29), by thread, oldest first; the
/// scope's `desk_asks` counts it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadAsk {
    /// The ask's own name, `desk:<thread>:<item>`, the item being the
    /// waiting card's or the reply read as a question: a new card or a new
    /// question is a new id, so a window tells each once (structure 5.3).
    pub id: String,
    pub thread: u64,
    /// The bot whose thread asks, whose face its line wears (B18).
    pub bot: String,
    pub title: String,
    pub since_unix_ms: u64,
    pub ask: DeskThreadAskKind,
    pub menu: DeskThreadAskMenu,
    /// Every mission the thread conducts that asks the operator now, the
    /// first asked first (with-hide/hide#3802): while the line calls, each
    /// calls as this line and not as its own. Kept on the ask, which no row
    /// cap drops, so the missions' lines and their notices read one fact.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<String>,
    /// Hide's own question for using the screen (`DeskItem::Ask::screen`):
    /// the desktop host's request, which the notice list names as its own
    /// kind and the screen mini binds to (mission-156 takeover).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// A talk's last question, on which `3번 더` stands (PRD bot-to-bot-talk 4).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// The bot that asks when it is not the room's own: the thread's lead,
    /// its guest, or the room's bot on a talk's last turn, whose face the
    /// line wears (PRD bot-to-bot-talk 5); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asker: Option<String>,
    /// The thread a guest's card stands in, when `thread` is the guest's
    /// own seat, which the card is answered on (PRD bot-to-bot-talk 5,
    /// 손님 봇의 허락 카드); absent for every other line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_thread: Option<u64>,
    /// `asker` when it is a bot of another device (PRD bot-other-device):
    /// its name, face and device, and why no answer reaches it now. Absent
    /// for this machine's bots.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_bot: Option<DeskDeviceBot>,
    /// Hide asks about work that went when its device stopped
    /// (`DeskItem::Ask::lost`); absent for every other line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost: Option<DeskLostWork>,
}

/// One thing that waits on the operator over a bot's main box (`확인할 것`),
/// its main conversation's own or one of its threads': read or not, it
/// stands until it is answered or put away, but for a reply Hide AI read as
/// a question, which leaves once the operator read it in its thread. The
/// core decides what is on the list and in what order
/// (`Runtime::desk_checks`), and every screen draws it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskCheck {
    /// Its own name. A thread's is `desk:<thread>:<item>`, the name the
    /// thread's own `확인할 것` lists it by and `desk_ask_fold` takes.
    pub id: String,
    /// Where its answer goes: the thread that asks, a guest's own seat for a
    /// guest's card. None for an automation stopped before it had a thread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<u64>,
    /// The thread it stands in when `thread` is a guest's seat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_thread: Option<u64>,
    /// The thread's title as its row shows it, the automation's name for a
    /// stopped automation.
    pub title: String,
    pub since_unix_ms: u64,
    pub what: DeskCheckKind,
    /// `×` puts it away (`desk_ask_fold`); a card, a mission's question and
    /// Hide's own question for the screen stand until answered.
    pub folds: bool,
    /// An automation wakes the thread, so its name wears the bolt.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub automation: bool,
    /// The bot that asks when it is not the room's own
    /// ([`DeskThreadAsk::asker`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asker: Option<String>,
    /// `asker` when it is a bot of another device, with why no answer
    /// reaches it now ([`DeskThreadAsk::device_bot`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_bot: Option<DeskDeviceBot>,
    /// Hide asks about work that went when its device stopped
    /// ([`DeskThreadAsk::lost`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost: Option<DeskLostWork>,
}

/// What a [`DeskCheck`] asks and how it is answered. The kinds a thread's
/// 내 차례 line has too keep that line's fields ([`DeskThreadAskKind`]), so a
/// screen words both alike.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeskCheckKind {
    /// The question whole, answered by a choice or in the operator's words,
    /// which go to `thread`: its agent's card `item`, or, with no `item`, a
    /// reply Hide AI read as a question.
    Question {
        question: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        choices: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        item: Option<u64>,
        /// The operator's own words answer it. Not so for a question whose
        /// choices are Hide's own to act on: the use of the screen, an
        /// automation's call, work lost with a device.
        writes: bool,
        /// `3번 더` stands on it ([`DeskThreadAsk::more`]).
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        more: bool,
    },
    /// A card that waits, answered in its thread, where what it approves is
    /// read.
    Approval { card: DeskCardKind },
    /// A session the thread started asks and the thread left it to the
    /// operator, who answers it there.
    Session {
        name: String,
        pane_id: String,
        line: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        subject: Option<crate::model::AskSubject>,
        #[serde(skip_serializing_if = "Option::is_none")]
        asks: Option<DeskAskKind>,
    },
    /// A mission the thread conducts asks, answered on the mission alone.
    Mission {
        mission: String,
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<String>,
    },
    /// What waits in the thread cannot go until the operator acts outside
    /// it: a sign-in, an agent that is off or not installed.
    Blocked { line: String },
    /// The thread's turn failed or its process ended: `다시 시도`
    /// ([`DeskThreadCall::Retry`]), or, past its agent's limit, another agent
    /// first ([`DeskThreadSend::continue_with`]).
    Stopped {
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<DeskLimit>,
    },
    /// An automation of the bot's stopped for a person: `다시 켜기`.
    AutomationStopped {
        id: String,
        reason: crate::automations::PauseReason,
        /// What its last run said of itself.
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
}

/// The menu facts for each ask/resting row, including the ones beyond
/// the thread row cap. The phone ask projection does not use these.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadAskMenu {
    pub replies: u32,
    pub unread: bool,
    pub running: u32,
    /// The row's `ending`, which the line's `스레드 지우기…` asks with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending: Option<DeskThreadEnding>,
}

/// How many threads stand in each of the groups a session's row stands in
/// (operator decision 2026-12-10, thread #85), each thread in one: 내 차례
/// (`asking`), 읽을 것 (`reads`) and 작업 중 (`active`), as the section's
/// lists of the same names hold them. Counted in one place,
/// `desk_thread_counts` (`hide-core/src/runtime/desk/threads.rs`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadCounts {
    pub asking: u32,
    pub reads: u32,
    pub active: u32,
}

/// The `desk_threads` section: Hide Bot's threads as every window shares
/// them (D-11, D-16, D-18, D-29). A thread's body is read by a window's own
/// call, never sent here.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadsSection {
    /// The newest threads, at most [`DESK_THREAD_ROWS`], oldest first.
    pub rows: Vec<DeskThreadRow>,
    /// Older threads exist before `rows`.
    pub more: bool,
    /// Live threads older than `rows` (work left, unread, an ask), oldest
    /// first, at most [`DESK_LIVE_ROWS`]; never drawn in the list.
    pub live_rows: Vec<DeskThreadRow>,
    /// Live rows left out past [`DESK_LIVE_ROWS`].
    pub live_more: u32,
    /// Every bot's source conversations (mission-156, E3), by bot then
    /// source, one per bot and source but Hide & Peek's, of which a bot has
    /// many, the one that moved last first, at most [`DESK_HOTKEY_ROWS`]
    /// at rest: never in `rows`, `live_rows` or
    /// a `list` page, so the center list holds only threads a person started
    /// in Hide, while 개요's `외부 대화`, the sidebar's lists and
    /// every reader of a thread by its number still find them here.
    pub sources: Vec<DeskThreadRow>,
    /// A bot's Hide & Peek conversations at rest left out of `sources` past
    /// [`DESK_HOTKEY_ROWS`], by bot, a bot with none left out not named: the
    /// list of them says so, since a list cut at a cap says it was cut.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub sources_more: std::collections::BTreeMap<String, u32>,
    /// Moves each time threads are swept, so a window reads again every
    /// thread it holds in neither list.
    pub sweep_rev: u64,
    /// Every bot's threads in each group; each bot's own are its `counts`.
    pub counts: DeskThreadCounts,
    /// 내 차례: the threads whose 내 차례 line asks (`asks`), when each
    /// began asking, oldest first, each once, a guest's card counting as the
    /// thread it takes part in; a line the operator read (`resting`) stands
    /// in no group.
    pub asking: Vec<u64>,
    /// 작업 중: the threads thinking, waiting for a seat or with a session
    /// they started at work that stand in neither 내 차례 nor 읽을 것
    /// (`reads`), oldest first.
    pub active: Vec<u64>,
    /// 읽을 것 holds a thread (`reads`).
    pub unread: bool,
    /// The threads' 내 차례 lines, oldest first.
    pub asks: Vec<DeskThreadAsk>,
    /// The lines the operator read, which left 내 차례 and rest in the 태스크
    /// list's 쉬는 중 (a question Hide AI read, the thread's own or a
    /// session's), oldest first, until answered or the thread's next turn;
    /// none of a thread in `reads`, whose newer reply stands over it.
    pub resting: Vec<DeskThreadAsk>,
    /// The threads that hold a finished reply no window has read, each a
    /// line to read as a session's finished turn is, the thread being a
    /// session whose parent is its bot (mission-132 bot-reads): unread and
    /// asking nothing but a question the operator read before that reply, a
    /// finished reply over a session it started at work
    /// included, by when that reply came, oldest first; 읽을 것, and the
    /// scope's `desk_reads` lists them.
    pub reads: Vec<u64>,
    /// No thread can be read or posted: the folder holds an index this build
    /// cannot read.
    pub unreadable: bool,
    /// Each bot's threads as its tile and its room's head show them (PRD
    /// Hide Bot 2 B2, B7), in `desk.bots`'s order, a bot with no thread
    /// included.
    pub bots: Vec<DeskBotThreads>,
}

/// One bot's threads, over all of them, not only the rows the section
/// carries.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskBotThreads {
    pub bot: String,
    /// The lasting conversation's number, even before it has a row.
    pub desk: u64,
    /// Absent on an older host, null until the first message.
    pub conversation: Option<DeskThreadRow>,
    /// The latest row revision of this bot, including rows left out of a frame.
    pub rows_rev: u64,
    /// 읽을 것 holds a thread of it (`reads`), one from outside included
    /// (B2).
    pub unread: bool,
    /// A thread of it stands in Needs You (B2's orange dot).
    pub turn: bool,
    /// What waits on the operator over its main box, the oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<DeskCheck>,
    /// Its threads in 내 차례, 읽을 것 and 작업 중, from the section's lists.
    /// One written from outside counts in 내 차례 alone: its place is 외부
    /// 대화 (bot contract B17).
    pub counts: DeskThreadCounts,
    /// Its threads older than the section's rows, which `list` with its
    /// `bot` reads (B7).
    pub more: bool,
    /// Its room's 개요, one part per project (operator 2026-12-04, drawing
    /// `overview-by-project`), composed from every thread of the bot, not
    /// only the rows the section carries: its start folder first, even with
    /// no thread, then the projects its threads worked in by how many, then
    /// by name, the project its room is filtered to among them even with
    /// none, at most [`DESK_BOT_PARTS`] of them; then the threads that worked
    /// in no project, while there is one. Every thread the 스레드 tab lists
    /// counts: talk from outside and the hotkey's conversations too.
    pub parts: Vec<DeskBotPart>,
    /// Projects left out past [`DESK_BOT_PARTS`], the fewest threads'
    /// first; the start folder and the filtered project never are. Absent
    /// while none is.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub parts_more: u32,
    /// How many threads `모든 스레드` lists: every one started in Hide, so
    /// neither its lasting conversations nor what was written from outside.
    pub listed: u32,
    /// Its threads by where each was opened, as the 스레드 tab's `거르기`
    /// counts them (mission-168 T1), every project's.
    pub opened: DeskOpenedCounts,
    /// Where talk from outside came from, its hotkey first, then the one
    /// that moved last first (`외부 대화`, bot contract B17), at most
    /// [`DESK_OUTSIDE_PLACES`].
    pub outside: Vec<DeskOutsidePlace>,
    /// Places left out past [`DESK_OUTSIDE_PLACES`], the quietest first and
    /// never a connection that stands; their threads are still read by
    /// `threads`, each naming where it came from.
    /// Absent while none is.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub outside_more: u32,
    /// A thread written from outside has an answer no window has read,
    /// which 개요's 외부 대화 line says, since it counts nowhere else there.
    pub outside_unread: bool,
}

/// A bot's threads by where each was opened ([`DeskThreadsOpened`]):
/// `room` and `automation` add up to `listed`, and `outside` counts what was
/// written from outside, the hotkey's conversations among it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskOpenedCounts {
    pub room: u32,
    pub automation: u32,
    pub outside: u32,
}

/// One place a bot's talk from outside comes from, with how many of its
/// threads came from there. A connection that was cut stays while it has a
/// thread.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskOutsidePlace {
    /// The hotkey, a connection, a program of this computer or a terminal.
    pub place: DeskThreadSource,
    /// A connection's id, the same one its threads' `opener` names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// A connection's or a program's name, as its newest thread says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub threads: u32,
    pub last_at_unix_ms: u64,
    /// The title of the newest thread that came from there, which 개요's
    /// row shows under its name (mission-168, frame 17).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_words: Option<String>,
}

/// The outside places one bot's `외부 대화` lists. A core holds 16 live
/// connections, and use adds only the cut ones and the programs' names, so
/// twice that shows every place in use and the newest of the rest; past it
/// the quietest places go and `outside_more` counts them.
pub const DESK_OUTSIDE_PLACES: usize = 32;

/// One part of a bot room's 개요: a project, or no project for the threads
/// that worked in none, with how many of the bot's threads worked there and
/// the newest of them.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskBotPart {
    /// None for `프로젝트 없음`.
    pub project: Option<DeskThreadProject>,
    /// The project is the bot's start folder (`시작 폴더`).
    pub start: bool,
    /// Every thread `listed` counts that worked there.
    pub threads: u32,
    /// The newest of them by when each last moved, newest first, at most
    /// [`DESK_PART_THREADS`]: `threads` past its length were cut, which the
    /// part's `스레드 n` says and its press lists in the room.
    pub recent: Vec<DeskPartThread>,
}

/// A thread in a part of 개요 as its row there draws it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskPartThread {
    pub number: u64,
    pub title: String,
    pub replies: u32,
    pub last_at_unix_ms: u64,
}

/// The projects one bot's 개요 lists (`DeskBotThreads::parts`). It counts
/// the distinct projects the bot's threads worked in, which use adds (a gone
/// project stays recorded); past it the projects with the fewest threads
/// are left out and `parts_more` counts them, while the start folder, the
/// filtered project and `프로젝트 없음` always stand. 32 parts are already
/// a long panel, as 32 of a bot's files are (`MAX_GLANCE_FILES`).
pub const DESK_BOT_PARTS: usize = 32;
/// The newest threads one part of 개요 carries (`DeskBotPart::recent`): it
/// draws three, and `› n개 더`, counting every thread past them, opens the
/// rest in place when these are all of them, else lists them all in the
/// room through its filter. A thread here is at most about 420 bytes (a
/// 120-character Korean title is 360), and one bot has at most 34 parts
/// (32, the filtered one past them and `프로젝트 없음`), so the parts of one
/// bot are at most about 140 KB and of [`DESK_BOTS_MAX`] bots about 4.6 MB,
/// each entry also a thread and project the index records (at most
/// `MAX_THREADS` threads); a few KB in use. `desk_threads` carries them
/// whole each time it is composed again.
pub const DESK_PART_THREADS: usize = 10;

/// The newest threads the section lists (D-18).
pub const DESK_THREAD_ROWS: usize = 50;
/// The live rows past the newest the section carries.
pub const DESK_LIVE_ROWS: usize = 200;

/// A bot's Hide & Peek conversations `desk_threads.sources` holds, the
/// newest; an older one that works, asks or has an answer to read stays.
pub const DESK_HOTKEY_ROWS: usize = 20;

/// One turn being written, per thread, in `desk_live.threads`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskLiveTurn {
    pub text: String,
    pub started_at_ms: u64,
    /// When the operator sent the message it answers, which its working
    /// line counts from, its wait for a seat and its process's open
    /// included (mission-132); its start for a turn no message began.
    pub sent_at_ms: u64,
    /// Its seat's process still opens: the working line says `불러오는 중`
    /// until the agent has its message (mission-132).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub loading: bool,
    pub step: Option<DeskStepKind>,
    pub lines: Arc<Vec<DeskTurnLine>>,
    pub lines_cut: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub compactions: Vec<DeskCompaction>,
    pub mentions: Vec<DeskSessionChip>,
    pub missions: Vec<DeskMissionMention>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub automations: Vec<DeskAutomationMention>,
    /// How full the thread's session context is, as its agent last told
    /// it, newer than its page's while the turn runs; absent while unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<DeskContextUsage>,
}

/// A call on Hide Bot's threads (`desk_thread_call` from a window, `hide
/// thread` from an agent): exactly one of its kinds.
// A call is read once from its frame and answered; its send's size is a
// window's message, no list holds many.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DeskThreadCall {
    Send(DeskThreadSend),
    Read(DeskThreadRead),
    List(DeskThreadListCall),
    /// One bot's threads, the one that moved last first, or those a word
    /// finds (bot contract B20): 개요's `모든 스레드` and `외부 대화`.
    Threads(DeskThreadsRead),
    /// The find a list started is no longer wanted (`DeskThreadsRead::search`).
    ThreadsStop(DeskThreadsSearch),
    /// The items of one thread whose words hold a term, newest first, by the
    /// rule of a window's find in it (`session_thread_find` with `bot`): a
    /// phone steps through them itself, so no window's find moves.
    Find(DeskThreadFind),
    Cancel(DeskThreadCancel),
    /// ■ on a thread's turn, answered with the message it gives back to the
    /// box when the agent had done nothing yet (mission-135).
    Stop(DeskThreadStop),
    /// The words ■ gave back stand in the window's box.
    StopTaken(DeskThreadStopTaken),
    /// A thread deleted for good with its conversation; the sessions it
    /// started keep running as the operator's own.
    Delete(DeskThreadDelete),
    /// `새 주제로 시작` from a bot room's more menu (mission-163): the room's
    /// next message starts a new topic, its record and Memory kept.
    Topic(DeskThreadTopic),
    /// A thread a window names to open with nothing sent (the small window's
    /// ⌘Enter on an empty box, mission-156): refused for a gone one, and its
    /// bot's kept side moves to it, so a window opened after this lands on
    /// it; hided brings this machine's windows forward on it.
    Open(DeskThreadOpen),
    /// Which of the threads named are gone, at most
    /// [`DESK_THREAD_GONE_MAX`]: a window checks the chips of the replies
    /// it holds after a sweep, older ones the core no longer keeps too
    /// (review round 3, C3).
    Gone(DeskThreadGone),
    /// A bot made (PRD Hide Bot 2 B4); answered with its id.
    BotCreate(DeskBotEdit),
    /// A bot's settings changed; only the fields it names change.
    BotEdit(DeskBotEdit),
    /// A bot deleted with its threads and Memory (B28, B29).
    BotDelete(DeskBotDelete),
    /// `3번 더` on the question a talk's last turn asked (PRD
    /// bot-to-bot-talk 4): three more calls for that talk and the call the
    /// count stopped goes, with no answer turn for the bot that asked;
    /// answered with the thread, refused `desk_talk_not_out` when its talk
    /// has calls left or none.
    TalkMore(DeskThreadTalkMore),
    /// `지금 전달` on a waiting message: the running turn reads it, without
    /// ending (with-hide/hide#4185).
    Deliver(DeskThreadDeliver),
    /// `다시 시도` on a thread that stopped ([`DeskCheckKind::Stopped`]): its
    /// last message goes again, an automation's run runs again, and a thread
    /// whose process ended goes on.
    Retry(DeskThreadRetry),
    /// An answer to an approval card in a thread (`desk_approval`, the
    /// window's own event, asked as a call so its refusal comes back): a
    /// phone answers a card with it. Answered with the thread, or refused as
    /// the event is: `approval_unknown` for a card already answered or
    /// closed, `approval_option`, `approval_text`.
    Approval(DeskThreadApproval),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadFind {
    pub thread: u64,
    pub term: String,
}

/// The answer to approval card `id` of thread `thread`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadApproval {
    pub thread: u64,
    pub id: u64,
    /// The option of the agent's pressed, by its id; none is `거절…` on a
    /// card that offers no refusing option.
    #[serde(default)]
    pub option: Option<String>,
    /// The line written with a refusal.
    #[serde(default)]
    pub text: Option<String>,
}

/// The waiting message `지금 전달` gives to the running turn, by its item id.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadDeliver {
    pub thread: u64,
    pub id: u64,
}

/// The thread `다시 시도` was pressed on. `since` names the stop as its
/// check does (`DeskCheck::since_unix_ms`), so a press sent again after a
/// lost answer sends nothing twice; a line and a notice of the thread name
/// none.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadRetry {
    pub thread: u64,
    #[serde(default)]
    pub since: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadTalkMore {
    pub thread: u64,
}

/// A bot's settings as its window sends them (B4, B8, B9, B25, B26): each
/// field it names is set, each it leaves out stays (a new bot's start from
/// the default bot's agent). `photo_file` is hided's alone: it commits the
/// window's staged `photo` and writes the file here, so a path a window
/// wrote never becomes a bot's face.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskBotEdit {
    /// The bot an edit changes; a create names none.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// `null` reads the face from the name again; either drops a photo.
    #[serde(default, deserialize_with = "some_or_null")]
    pub look: Option<Option<DeskBotLook>>,
    /// The staging id of the picture the window staged for its face.
    #[serde(default)]
    pub photo: Option<String>,
    #[serde(default)]
    pub photo_file: Option<DeskAttachment>,
    #[serde(default, deserialize_with = "some_or_null")]
    pub agent: Option<Option<AdapterId>>,
    #[serde(default, deserialize_with = "some_or_null")]
    pub model: Option<Option<String>>,
    #[serde(default, deserialize_with = "some_or_null")]
    pub effort: Option<Option<String>>,
    /// The agent's profile by id, `default` or `null` for its built-in one
    /// (mission-132).
    #[serde(default, deserialize_with = "some_or_null")]
    pub profile: Option<Option<String>>,
    /// The registered Project's id; `null` clears it.
    #[serde(default, deserialize_with = "some_or_null")]
    pub project: Option<Option<String>>,
    #[serde(default)]
    pub words: Option<String>,
    /// How it answers; empty is the default alone.
    #[serde(default)]
    pub answer_style: Option<String>,
    #[serde(default)]
    pub memory: Option<bool>,
    /// How many times bots may call each other in a talk that starts in its
    /// room, 0 to 20 (PRD bot-to-bot-talk 3); a larger one is refused
    /// `desk_bot_talk_limit`.
    #[serde(default)]
    pub talk_limit: Option<u8>,
    /// A create's key from its window: a create sent again with it, before
    /// or after a restart, answers the bot the first one made (B52).
    #[serde(default)]
    pub intent: Option<String>,
    /// hided's own ask before it commits a create's picture. The bot
    /// `intent` already made, or an empty id if the settings pass. A check
    /// changes nothing. A window never sends it.
    #[serde(default)]
    pub check: bool,
}

/// A field that is `null` is `Some(None)`, one left out `None`.
fn some_or_null<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskBotDelete {
    pub id: String,
}

/// The answer to a bot's create or edit: its id.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct DeskBotSaved {
    pub bot: String,
}

/// A post, or with `thread` a reply (D-02). `files` and `check` are hided's
/// alone: it commits a window's staged files and writes their paths here,
/// after a `check` that sends nothing, so a path a window wrote never
/// reaches an agent.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadSend {
    #[serde(default)]
    pub thread: Option<u64>,
    /// The bot a post goes to (PRD Hide Bot 2 D-06); none is the default
    /// bot, and a reply goes to its thread's.
    #[serde(default)]
    pub bot: Option<String>,
    pub text: String,
    #[serde(default)]
    pub mentions: Vec<DeskMention>,
    #[serde(default)]
    pub files: Vec<DeskAttachment>,
    /// Files a cancelled post gave back to the box, by path (B24).
    #[serde(default)]
    pub kept: Vec<String>,
    /// `다시 시도`: the message whose files go again when none are sent.
    #[serde(default)]
    pub again: Option<u64>,
    /// The question card this reply answers, pressed on it (PRD Hide Bot 2
    /// B18, B46): refused unless that card still waits, so a choice on a
    /// card a newer question replaced never answers the newer one.
    #[serde(default)]
    pub ask: Option<u64>,
    /// How the card was answered: a choice pressed, or words of the
    /// operator's own, which stay theirs even when they spell a choice
    /// (B52). A window that does not say is read by the words.
    #[serde(default)]
    pub way: Option<DeskAnswerWay>,
    /// The operator answered thread `thread` in its bot's main conversation,
    /// over its box or in its words, so what comes of it is told there; left
    /// out, they said it in the thread, which keeps it. A phone
    /// sends it only to a computer whose hello says `from_conversation`,
    /// since an older one refuses a field it does not know.
    #[serde(default)]
    pub from_conversation: bool,
    /// A new thread's key from its window: a post sent again with it,
    /// before or after a restart, answers the thread the first one made
    /// (B52).
    #[serde(default)]
    pub intent: Option<String>,
    /// A post with no `thread` to its bot's source conversation from this
    /// place (mission-156, E2): it joins that thread, made by the first one.
    /// A reply names its thread and leaves this out.
    #[serde(default)]
    pub source: Option<DeskThreadSource>,
    #[serde(default)]
    pub start: Option<DeskThreadStart>,
    /// The operator's choice for a blocked conversation or thread reply.
    #[serde(default)]
    pub continue_with: Option<AdapterId>,
    /// What its agent alone reads after the words, about where it was asked
    /// (a hotkey's window or region, as `askBundleText` writes it), never
    /// drawn in the conversation; at most [`DESK_CONTEXT_BYTES`].
    #[serde(default)]
    pub context: Option<String>,
    /// The window a source message was asked over (mission-156 round 2,
    /// A2): `hide app` acts on it by default for its conversation
    /// (`Runtime::desk_caller_picked`); only a source message carries it.
    #[serde(default)]
    pub picked: Option<DeskPicked>,
    /// A hotkey message's agent, profile, model and effort, as its small
    /// window showed them at Enter: the message is checked and runs on
    /// them, and its conversation moves to them at its own turn; only a
    /// hotkey message carries it, and none leaves it on its conversation's.
    #[serde(default)]
    pub pick: Option<Box<DeskSelection>>,
    /// The words were spoken in talk mode and sent as the operator stopped
    /// (`DeskItem::User::spoken`). A screen sends it only to a core whose
    /// snapshot says it keeps it (`DeskSnapshot::spoken_posts`), since an
    /// older core refuses a field it does not know.
    #[serde(default)]
    pub spoken: bool,
    /// The bots the person picked with `@` in the box, by id, a bot of
    /// another device by its `DeskDeviceBot::id` (PRD bot-to-bot-talk 3, PRD
    /// bot-other-device). One takes the message: in a room it leads a new
    /// thread, and in a thread it answers there, brought in as a guest when
    /// it takes no part yet. Several are the thread's lead's to hand the work
    /// to, the room's own bot in a room. None is the thread's lead, or the
    /// room's own bot. The words' `@name` is drawn, never read. A screen
    /// sends it only to a core whose snapshot says `bot_talk`, and as many as
    /// its `thread_bots`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<String>,
    /// hided's alone: once the message is taken, the windows of this
    /// machine come forward on its thread (`window_call`, the small
    /// window's ⌘Enter). The core reads nothing of it.
    #[serde(default)]
    pub open: bool,
    /// A Hide & Peek message that starts a new conversation of its bot's
    /// (the small window's `+`, or its press 30 minutes after the last
    /// message); one naming no thread without it joins the conversation
    /// that moved last. Refused with a thread or another source.
    #[serde(default)]
    pub new_conversation: bool,
    #[serde(default)]
    pub check: bool,
    /// How many staged files the check stands for, which `files` holds
    /// once hided committed them.
    #[serde(default)]
    pub staged: usize,
    /// Who sends it: the operator from a window, or an outside connection,
    /// which only `Core::desk_thread_talk` sets, never a window's call (PRD
    /// external-connections D-29).
    #[serde(skip)]
    pub author: DeskThreadOpener,
    /// Asks only whether a message with this `intent` was taken, from a phone
    /// whose link was lost as it sent one: answered as that message was, or
    /// refused `not_known`, and nothing is ever posted for it, whatever else
    /// it carries. Set by hided alone, never a window's call.
    #[serde(skip)]
    pub known: bool,
    /// Captured off the owner lock, never accepted from the caller.
    #[serde(skip)]
    pub(crate) initial: Option<Box<crate::desk::Initial>>,
}

/// The window a hotkey message was asked over, as the desktop host's
/// reader named it (`DeskThreadSend::picked`), each field at most
/// [`DESK_PICKED_BYTES`].
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeskPicked {
    pub app: String,
    pub pid: i64,
    pub window_id: String,
    pub title: String,
}

/// What `hide app` acts for when a Desk seat calls it (mission-156
/// round 2): the seat's thread, the window its conversation was last asked
/// over (the default target), and the place of the turn under way in the
/// order the conversation's turns started, when an operator's message began
/// it: reads and the write lock are bound to that turn until a later one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeskCallerConversation {
    pub thread: u64,
    pub picked: Option<DeskPicked>,
    pub turn: Option<u64>,
}

/// The most of one [`DeskPicked`] field, in bytes.
pub const DESK_PICKED_BYTES: usize = 1024;

impl DeskPicked {
    pub(crate) fn fits(&self) -> bool {
        [&self.app, &self.window_id, &self.title]
            .iter()
            .all(|field| field.len() <= DESK_PICKED_BYTES)
    }
}

/// How a question card was answered (`DeskThreadSend::way`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeskAnswerWay {
    Choice,
    Direct,
}

/// A page of a thread, by number or by a pane one of its sessions runs in
/// (B15); `before` an item id reads the page before it, and `through` an
/// item id reaches back at least to that item whatever the page's bounds,
/// so a find's hit on an older page comes in one read.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadRead {
    #[serde(default)]
    pub thread: Option<u64>,
    #[serde(default)]
    pub pane: Option<String>,
    #[serde(default)]
    pub before: Option<u64>,
    #[serde(default)]
    pub through: Option<u64>,
    /// Only the items after this one, oldest first, so a connection that
    /// read through it misses none that came since (PRD
    /// external-connections D-31, B8); `newer` says the page left some out.
    #[serde(default)]
    pub after: Option<u64>,
}

/// The threads older than `before` (D-18, B46).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadListCall {
    pub before: u64,
    /// Refresh only rows that have moved since the caller's cache.
    #[serde(default)]
    pub since: Option<u64>,
    /// Only this bot's threads (B7); none lists every bot's.
    #[serde(default)]
    pub bot: Option<String>,
    /// Reaches back at least to this thread number, whatever the page's
    /// bound, so a find's hit on an older post comes in one read.
    #[serde(default)]
    pub through: Option<u64>,
}

/// One bot's threads by when each last moved, newest first, at most
/// [`DESK_THREAD_ROWS`] a page (bot contract B17, B20). Its lasting
/// conversation and its hotkey's stand in the section, never here.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadsRead {
    pub bot: String,
    #[serde(default)]
    pub place: DeskThreadsPlace,
    #[serde(default)]
    pub filter: Option<DeskBotFilter>,
    /// Only the threads opened as this says (the 스레드 tab's kept
    /// `bot_opened`); none takes every one the place holds.
    #[serde(default)]
    pub opened: Option<DeskThreadsOpened>,
    /// Words to find, in either case: in a thread's title, its first post,
    /// the line under its title or anything the operator and the bot wrote
    /// in it, or its number (`#12` finds 12 and 120).
    #[serde(default)]
    pub find: Option<String>,
    /// Where the page before ended (its `next`); none from the newest.
    #[serde(default)]
    pub from: Option<DeskThreadSpot>,
    /// Only the threads that changed after this, the `rev` of a page read
    /// earlier: what a list read before has to catch up on, since a thread
    /// that moves stands ahead of every `from`. A change is counted, never
    /// timed, so none shares another's or comes before it.
    #[serde(default)]
    pub since: Option<u64>,
    /// Only the threads in 읽을 것 (`desk_threads.reads`).
    #[serde(default)]
    pub unread: bool,
    /// Only the threads that go on (`true`: in 내 차례, 읽을 것 or 작업 중,
    /// the section's `asking`, `reads` and `active`) or only the others
    /// (`false`), the 스레드 tab's `진행 중` and `끝남`.
    #[serde(default)]
    pub ongoing: Option<bool>,
    /// Which list asks, and which of its turns this is: the next read of
    /// the same turn, any read of a later one, or a `threads_stop` ends what
    /// the list still has reading, which answers `desk_threads_stopped`.
    #[serde(default)]
    pub search: Option<DeskThreadsSearch>,
}

/// One turn of one list on one screen. The calls of a window are answered
/// side by side, so a later one can come first: a turn that ended or was
/// passed never reads again, and a stop never reaches a later turn.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadsSearch {
    /// A name no other list on any screen has, at most
    /// [`DESK_SEARCH_CHARS`] characters.
    pub list: String,
    /// Grows each time the list is asked for something else.
    pub turn: u64,
}

/// The characters a list's name holds at most.
pub const DESK_SEARCH_CHARS: usize = 64;

/// Which of a bot's threads a read takes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeskThreadsPlace {
    /// `모든 스레드`: every one started in Hide, by the operator, the bot or
    /// an automation.
    #[default]
    Room,
    /// `외부 대화`: those a connection, a program or a terminal wrote.
    Outside,
    /// The 스레드 tab (mission-168 T1): every one, started in Hide or
    /// written from outside, the hotkey's conversations among them, as the
    /// filter's `opened` narrows it.
    All,
}

/// A place in a bot's threads by when each last moved. Reading goes on after
/// it; with `part`, a find goes on in that same thread, from that part of
/// its record back.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeskThreadSpot {
    pub at_unix_ms: u64,
    pub thread: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<u64>,
}

/// A page of [`DeskThreadsRead`].
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadsPage {
    /// The one that moved last first.
    pub rows: Vec<DeskThreadRow>,
    /// Where the words of a find stand, for a row they stand in past its
    /// title and number.
    pub hits: Vec<DeskThreadHit>,
    /// Where to go on reading; none once every thread was read. A find
    /// reads a bounded part of the record at a time, so a page can hold few
    /// rows or none and still have a `next`.
    pub next: Option<DeskThreadSpot>,
    /// How far the threads had changed when this was answered, which a
    /// later read takes as `since`; counted anew by each core that starts.
    pub rev: u64,
    /// Threads where the search encountered a gap. A readable part of
    /// the same thread may also have supplied a hit.
    pub unreadable: Vec<u64>,
    /// How many threads the read takes, its words aside: what a group's
    /// head counts before every page was read. None for a find, whose
    /// count is what it found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
}

/// The line of a thread a find's words stand in.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadHit {
    pub thread: u64,
    /// The message it is in, which a press opens the thread at; none for a
    /// first post from before its item was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    /// That line as it was written, cut around the words, at most
    /// [`DESK_FOUND_CHARS`] characters.
    pub text: String,
}

/// The characters of a found line a hit carries: what one row draws.
pub const DESK_FOUND_CHARS: usize = 200;

/// The characters of a find's words that count.
pub const DESK_FIND_CHARS: usize = 256;

/// A post that still waits for a seat, taken back (B24).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadCancel {
    pub thread: u64,
}

/// ■ on a thread's turn under way: it stops with its cards, and the
/// messages waiting behind it stop with it (PRD desk-queue D-10).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadStop {
    pub thread: u64,
}

/// The bot whose room starts a new topic, the default bot's when none.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadTopic {
    #[serde(default)]
    pub bot: Option<String>,
}

/// What ■ gave back: the operator's message that began the turn when the
/// agent had done nothing but think, its files held as a cancelled post's;
/// none otherwise, or when no turn was under way. The message leaves the
/// thread once the window says its box holds it ([`DeskThreadStopTaken`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadStopped {
    pub back: Option<DeskThreadCancelled>,
    /// That message's item, which `stop_taken` names; none with no `back`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    /// The thread holds nothing but that message and leaves with it, so its
    /// box is no place for the words.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub thread_leaves: bool,
}

/// The window's box holds the message ■ gave back, item `item` of `thread`:
/// it may leave the thread. The same said again changes nothing.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadStopTaken {
    pub thread: u64,
    pub item: u64,
}

/// What deleting a thread can end with it (with-hide/hide#3784): the
/// sessions the thread started itself, which `세션도 끝내기` ends as `hide
/// agent end` would. Its mission can be taken over by another session.
/// What a listed session delegated follows `hide agent end`'s rule and runs
/// on.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadEnding {
    pub sessions: Vec<DeskThreadEndingSession>,
}

/// A session `세션도 끝내기` ends, as its sidebar row shows it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadEndingSession {
    pub pane_id: String,
    pub title: String,
    pub mark: crate::agent_state::RowMark,
    pub project: String,
    /// Its work goes on now, which ending it stops: its own turn, what it
    /// started, or a background task or checks it waits on
    /// (`has_work_in_progress`, `progressing`).
    pub working: bool,
}

/// A thread deleted from its row's right-click (`스레드 지우기…`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadDelete {
    pub thread: u64,
    /// `세션도 끝내기` (with-hide/hide#3784): the sessions its row's
    /// `ending` lists end with it, each as `hide agent end` ends one, in the
    /// same event; false, its sessions run on as the operator's own.
    #[serde(default)]
    pub end_sessions: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadOpen {
    pub thread: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThreadGone {
    pub threads: Vec<u64>,
}

/// Thread numbers one `gone` call asks about at most.
pub const DESK_THREAD_GONE_MAX: usize = 100;

/// The answer to a send: the thread it is in.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct DeskThreadSent {
    pub thread: u64,
    /// The message, by its item id: a post's first one or the reply, which
    /// a connection reads on from (`hide bot read --after`, B10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
}

/// The first post, whole.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskThreadHead"))]
pub struct DeskThreadHeadSnapshot {
    pub author: DeskThreadOpener,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_start: bool,
    /// Its item id, which `다시 시도` names as `again` when the first
    /// post's turn failed, since `items` leaves the head out.
    pub item: u64,
    pub text: String,
    pub mentions: Vec<DeskMention>,
    pub attachments: Vec<DeskAttachment>,
    pub at_unix_ms: u64,
}

/// A quotation from the message a thread was opened on, read from its
/// conversation even if the message is now in an older part.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskStartingMessage {
    pub item: u64,
    pub author: DeskThreadOpener,
    pub agent: Option<AdapterId>,
    pub text: String,
    pub mentions: Vec<DeskMention>,
    pub attachments: Vec<DeskAttachment>,
    pub at_unix_ms: u64,
}

/// A session the thread started, with its card while Hide Bot shows one.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeskThreadSpawned"))]
pub struct DeskThreadSpawnedSnapshot {
    pub job_id: String,
    pub pane_id: Option<String>,
    pub card: Option<DeskJobSnapshot>,
}

/// One page of a thread (D-02, D-28): its row, its first post, the newest
/// items (or those before `before`), what waits, the sessions it started
/// and the cards of the sessions its items name.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadPage {
    pub row: DeskThreadRow,
    pub agent: Option<AdapterId>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The agent's profile the thread's session opens in, by id; none for
    /// its built-in one (mission-132).
    pub profile: Option<String>,
    /// A hotkey conversation's own choice for its next messages
    /// (`ThreadLine::next`); none until chosen and on every other thread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<DeskSelection>,
    /// Another agent the operator chose for the thread, which its next turn
    /// opens (`ThreadLine::switch`, mission-163); none while it runs on its
    /// own. A window that does not know it draws the thread's agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub switch: Option<DeskSelection>,
    /// The room's new topic asked for while its answer runs, which stands
    /// once that answer ended (`ThreadLine::topic_due`, mission-163).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub topic_due: bool,
    /// The model and the effort its box's bar shows, each with where it came
    /// from: `model` and `effort` as picked, else what its session's records
    /// name ([`crate::model::ThreadChoice::of`], the rule a pane's session
    /// bar shows by); absent where neither says.
    #[serde(skip_serializing_if = "crate::model::ThreadChoice::is_empty")]
    pub choice: crate::model::ThreadChoice,
    /// The first post, which is never among `items` or `queued`.
    pub head: DeskThreadHeadSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<DeskStartingMessage>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<DeskThreadRow>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub threads_more: bool,
    /// Oldest first: at most [`DESK_THREAD_PAGE_ITEMS`] or the call's
    /// bytes ([`DESK_THREAD_PAGE_BYTES`] for a window,
    /// [`DESK_THREAD_READ_BYTES`] for `hide thread read`).
    pub items: Vec<DeskItem>,
    /// Older items exist before `items`.
    pub more: bool,
    /// The replies waiting their turn; a post still waiting for a seat is
    /// taken back with `cancel`, not from here.
    pub queued: Vec<DeskWaitingMessage>,
    pub queued_max: usize,
    pub queued_paused: bool,
    pub queued_held: bool,
    pub queued_cleared: Option<crate::model::InputQueueCleared>,
    pub spawned: Vec<DeskThreadSpawnedSnapshot>,
    pub cards: Vec<DeskJobSnapshot>,
    pub records: Vec<DeskRecordSnapshot>,
    /// Threads its items name that are gone (B20).
    pub gone_threads: Vec<u64>,
    /// What the thread asks the operator now, read or not, which stands
    /// over its input box (`확인할 것`) until answered or folded (final.html
    /// 4): its one 내 차례 pick, the one its state reads, so a thread that
    /// asks always shows what (with-hide/hide#3838): its agent's own
    /// question, a reply Hide AI read as one, a card that waits, a mission's
    /// question or a session's ask or call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<DeskThreadAsk>,
    /// `×` folds `question`: a question the thread holds (its agent's own,
    /// a reply or a session's ask Hide AI read) or a session's call, put away
    /// with nothing sent to the session (with-hide/hide#4058); never a card
    /// that waits or a mission's question, which their answer ends.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub question_folds: bool,
    /// The question the thread holds, read or not, while `question` is
    /// another ask that comes before it (a card that waits, a mission's
    /// question or a session's call): the tray lists it under that ask, and
    /// `×` folds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_question: Option<DeskThreadAsk>,
    /// The question cards (`DeskItem::Ask`) on this page the operator
    /// folded with `×` (`desk_ask_fold`), by item: each draws as its one
    /// `다시 보기` line, in every window, on the phone and after a restart,
    /// until it is opened again, answered or replaced.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folded_asks: Vec<u64>,
    /// How full the thread's session context is, as its agent last told
    /// it, which its reply box draws; absent while unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<DeskContextUsage>,
    /// A read `after` an item left newer items out at the page's bounds:
    /// reading on after its last item brings them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub newer: bool,
    /// Why a connection's wait on the thread ended (`hide bot read --wait`,
    /// PRD external-connections D-31, B8); absent for every other read and
    /// while nothing ends it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<DeskWaitEnd>,
}

/// Why `hide bot read --wait` stopped waiting (PRD external-connections
/// D-31, B8, B13, B27, B29): the first four the thread says, the rest the
/// connection and Hide Bot, and `timeout` after [`DESK_WAIT_MS`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeskWaitEnd {
    /// A reply came after the item read through, and the thread's agent has
    /// nothing under way or waiting.
    Replied,
    /// The thread's agent asks with its question card, which the
    /// connection may answer with a reply (B12).
    Question,
    /// A card waits for the operator, which only Hide answers (B13).
    Approval,
    /// The thread stopped: its line was stopped or its turn failed.
    Stopped,
    BotDeleted,
    Disconnected,
    HideBotOff,
    Timeout,
}

/// How long `hide bot read --wait` waits at most (D-31).
pub const DESK_WAIT_MS: u64 = 10 * 60 * 1000;

/// The posts and replies one outside connection has going at once, waiting
/// in a line or with their turn under way, and the reads it waits on (PRD
/// external-connections D-30, B17): a tool that waits for each answer needs
/// one, and one that works several threads at once a few; past one
/// thread's line ([`DESK_QUEUED_MAX`]) a tool would hold Hide Bot's seats
/// and lines from the operator's own posts. A finished one counts no more.
pub const DESK_CONNECTION_IN_FLIGHT: usize = DESK_QUEUED_MAX;

/// How full a Hide Bot thread's session context is: `used` tokens of its
/// model's window, `size`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskContextUsage {
    pub used: u64,
    pub size: u64,
}

impl From<hide_desk::context::Usage> for DeskContextUsage {
    fn from(usage: hide_desk::context::Usage) -> Self {
        Self {
            used: usage.used,
            size: usage.size,
        }
    }
}

/// Items a page carries at most.
pub const DESK_THREAD_PAGE_ITEMS: usize = 100;
/// Bytes of item text a page carries at most.
pub const DESK_THREAD_PAGE_BYTES: usize = 256 * 1024;

/// Older threads, oldest first, at most [`DESK_THREAD_ROWS`].
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadListPage {
    pub rows: Vec<DeskThreadRow>,
    pub more: bool,
}

/// `hide thread list|read|ask` (PRD hide-bot-threads D-05, B40, B41; PRD
/// Hide Bot 2 B18): what an agent, the operator's terminal or a bot reads of
/// Reads of Hide Bot, its agents' own commands and connection posts.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DeskThreadCommand {
    /// The newest threads first, at most `limit`, from 1 to
    /// [`DESK_THREAD_LIST_MAX`]; [`DESK_THREAD_LIST_DEFAULT`] when none.
    /// With `bot` (its id or name), only that bot's (PRD
    /// external-connections B9).
    List {
        limit: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
    },
    /// Words in one local bot's room and work threads. A seat supplies
    /// its own bot, other callers name one explicitly.
    Search {
        words: String,
        bot: Option<String>,
        device: Option<String>,
        cursor: Option<String>,
    },
    /// A thread's first post and its newest replies within
    /// [`DESK_THREAD_READ_BYTES`], those before item `before` when given,
    /// or the oldest after item `after` (B8). A `device` names the machine
    /// whose core keeps the thread, as a thread's copied reference does: a
    /// core that is not that machine's refuses rather than read its own
    /// thread of the same number. `wait` is hided's: it reads again as the
    /// thread moves until one of [`DeskWaitEnd`] holds (D-31).
    Read {
        thread: u64,
        before: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<u64>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wait: bool,
    },
    /// The bots a connection may talk with, the default first (B9).
    Bots {},
    /// An outside connection's post (PRD external-connections B6): a new
    /// thread in bot `bot`'s room, by its id or name, the default bot's
    /// when none. `files` are paths on this machine, which hided copies into
    /// Hide Bot's files before the core sees the post (B14). The same
    /// `intent` from the same connection answers the first post (B10).
    Send {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        #[serde(default)]
        bot: Option<String>,
        text: String,
        #[serde(default)]
        files: Vec<String>,
        #[serde(default)]
        intent: Option<String>,
    },
    /// An outside connection's reply in thread `thread` (B7), which answers
    /// its waiting question card (B12) and never a card only the operator
    /// answers (B13).
    Reply {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        thread: u64,
        text: String,
        #[serde(default)]
        files: Vec<String>,
        #[serde(default)]
        intent: Option<String>,
    },
    /// A conversation hands the work of its current turn to its own bot.
    Open {
        brief: String,
        intent: String,
    },
    Stop {
        thread: u64,
    },
    /// A bot calls another bot by its id with a message (PRD
    /// bot-to-bot-talk 3, 4): from its room conversation, a new thread
    /// that bot leads, or with `thread` one that room opened; from a
    /// thread's seat, in that thread. Counted once per `intent` in the
    /// thread's talk; `expect` is what ends the talk (`받으면 끝`), taken
    /// from the talk's first call. `device` names the device whose bot it
    /// is, none this one (PRD bot-other-device).
    Call {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<String>,
        bot: String,
        body: String,
        intent: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expect: Option<String>,
    },
    /// The caller's thread asks the operator (`DeskItem::Ask`): only a
    /// Hide Bot thread's agent, in its own thread, offering `options` as
    /// the card's choices, about one of its own sessions when it names its
    /// `pane`.
    Ask {
        question: String,
        #[serde(default)]
        options: Vec<String>,
        #[serde(default)]
        pane: Option<String>,
        /// From a room's conversation, the thread it opened whose talk ran
        /// out, where the question stands (PRD bot-to-bot-talk 4).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<u64>,
        /// The turn that asks finished nothing (`DeskItem::Ask::no_result`).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        no_result: bool,
    },
    /// The caller's main conversation passes the operator's words of the
    /// message it answers now to question `item` of thread `thread`, which
    /// stands over its box: the core reads the words, never the caller.
    /// `said` is the message the question's name came with, whose words
    /// they are; none is the newest the turn was given.
    Answer {
        thread: u64,
        item: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        said: Option<u64>,
    },
}

impl DeskThreadCommand {
    /// Whether the command is one a caller could have meant: a limit past
    /// its range or thread 0 is refused, not shortened, as `hide session`
    /// refuses its own.
    pub fn valid(&self) -> bool {
        match self {
            Self::List { limit, bot } => {
                bot.as_ref().is_none_or(|bot| !bot.is_empty())
                    && limit.is_none_or(|limit| (1..=DESK_THREAD_LIST_MAX).contains(&limit))
            }
            Self::Search {
                words,
                bot,
                device,
                cursor,
            } => {
                !words.trim().is_empty()
                    && !words.chars().any(char::is_control)
                    && words.chars().count() <= DESK_FIND_CHARS
                    && [bot, device, cursor]
                        .into_iter()
                        .flatten()
                        .all(|s| !s.trim().is_empty())
            }
            Self::Read {
                thread,
                before,
                after,
                ..
            } => *thread > 0 && (before.is_none() || after.is_none()),
            Self::Open { brief, intent } => {
                !brief.trim().is_empty()
                    && brief.len() <= crate::desk::MAX_MESSAGE_BYTES
                    && !intent.trim().is_empty()
                    && !intent.starts_with('-')
                    && crate::delivery::valid_key(intent)
            }
            Self::Stop { thread } | Self::Answer { thread, .. } => *thread > 0,
            Self::Call {
                device,
                bot,
                body,
                intent,
                thread,
                expect,
            } => {
                !bot.trim().is_empty()
                    && device
                        .as_ref()
                        .is_none_or(|device| !device.trim().is_empty())
                    && !body.trim().is_empty()
                    && body.len() <= crate::desk::MAX_MESSAGE_BYTES
                    && !intent.starts_with('-')
                    && crate::delivery::valid_key(intent)
                    && thread.is_none_or(|thread| thread > 0)
                    && expect.as_ref().is_none_or(|expect| {
                        !expect.trim().is_empty() && !expect.chars().any(char::is_control)
                    })
            }
            Self::Bots {} => true,
            Self::Send {
                text,
                files,
                intent,
                ..
            }
            | Self::Reply {
                text,
                files,
                intent,
                ..
            } => {
                !matches!(self, Self::Reply { thread: 0, .. })
                    && text.len() <= crate::desk::MAX_MESSAGE_BYTES
                    && (!text.trim().is_empty() || !files.is_empty())
                    && files.iter().all(|file| !file.is_empty())
                    && intent.as_ref().is_none_or(|intent| {
                        !intent.is_empty() && intent.len() <= DESK_BOT_VALUE_BYTES
                    })
            }
            Self::Ask {
                question,
                options,
                pane,
                thread,
                ..
            } => {
                thread.is_none_or(|thread| thread > 0)
                    && !question.trim().is_empty()
                    && question.trim().len() <= DESK_ASK_BYTES
                    && options.len() <= DESK_ASK_OPTIONS_MAX
                    && options.iter().all(|option| {
                        !option.trim().is_empty() && option.trim().len() <= DESK_ASK_OPTION_BYTES
                    })
                    && pane.as_ref().is_none_or(|pane| !pane.is_empty())
            }
        }
    }
}

/// `hide thread ask`'s question at most, in bytes (PRD Hide Bot 2 B18).
pub const DESK_ASK_BYTES: usize = 2 * 1024;
/// The options `hide thread ask` offers at most.
pub const DESK_ASK_OPTIONS_MAX: usize = 6;
/// Each option's words at most, in bytes.
pub const DESK_ASK_OPTION_BYTES: usize = 200;

/// Threads `hide thread list` shows when it names no `--limit`.
pub const DESK_THREAD_LIST_DEFAULT: u32 = 20;
/// The most threads `hide thread list` shows.
pub const DESK_THREAD_LIST_MAX: u32 = 100;
/// Bytes of item text `hide thread read` carries at most.
pub const DESK_THREAD_READ_BYTES: usize = 64 * 1024;

/// `hide thread list`'s answer: the newest threads first.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeskThreadNewest {
    pub threads: Vec<DeskThreadRow>,
    /// Older threads were left out.
    pub more: bool,
}

/// A cancelled post, given back to the box.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DeskThreadCancelled {
    pub text: String,
    pub mentions: Vec<DeskMention>,
    /// Its files, held for [`DESK_KEPT_MS`] so the box can send them again.
    pub kept: Vec<DeskAttachment>,
}

/// How long a cancelled post's files are held for the box.
pub const DESK_KEPT_MS: u64 = 10 * 60 * 1000;
/// Cancelled posts whose files are held at once; past it the oldest hold
/// ends.
pub const DESK_KEPT_MAX: usize = 8;

/// One screen question as written by the desktop, for the mini and the thread.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Deserialize)]
pub struct ScreenAsk {
    #[serde(default)]
    pub line: String,
    /// Absent on hosts that leave the choice to the core.
    pub language: Option<super::InterfaceLanguage>,
    pub confirm: Option<ScreenConfirm>,
}

/// What a confirmation card says beside its line, as the desktop host wrote
/// it in the operator's language (`confirmWords`,
/// `desktop/src/main/ask/physical/index.ts`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Deserialize)]
pub struct ScreenConfirm {
    /// The words that go with the step, exactly as they stand in the app.
    pub text: String,
    /// What of them could not be shown; empty when all are.
    pub note: String,
    /// The word of the button that does it.
    pub yes: String,
}

/// How a screen question of Hide's settled (mission-156 takeover): the
/// desktop host's request `id`, and whether its step may run. The core
/// tells it once the answer is on disk (`Core::on_screen_answer`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ScreenAnswer {
    pub id: String,
    /// The thread whose question it was: its conversation is told when the
    /// host no longer holds the request.
    pub thread: u64,
    pub allow: bool,
    /// `choice`: a choice pressed; `words`: the operator's own words, which
    /// never allow; `replaced`: the agent asked something else first.
    pub how: &'static str,
}
