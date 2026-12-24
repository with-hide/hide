//! The settings one machine may copy onto another that runs its own Hide
//! (mission-121), and what the receiving machine shows of a copy.
//!
//! The button is on the Settings of a computer the operator's window shows
//! (B, a server); the copy comes from the window's computer (A). B's core
//! asks A's core for [`Settings`] on the stream the two cores share
//! (`hide_peer_protocol::core::Ask::Settings`), and A answers only a machine
//! it holds an active grant to open (`access::settings_admit`). Both sides
//! build the value with one function (`Runtime::copyable_settings`): A to
//! hand it, B to compare each item with its own, so a row reads `same`
//! exactly when copying it would change nothing.
//!
//! What crosses holds no secret: no sign-in, no token, no pairing, and an
//! agent profile's variables by name only, whose values stay on each
//! machine's node. A profile and a device are named by what holds across
//! machines: a profile by its agent and its name, never its id, and every
//! item lands on the receiving machine itself.
//!
//! A's store of skills and MCP servers is one item too ([`Item::Skills`]):
//! the answer lists what A's store holds, with no file and no key value, and
//! only once the operator copies it does B ask for the store itself
//! (`Ask::Store`), which A hands on a stream of its own and B's kit worker
//! takes in as one pass of `Receive` changes.
//!
//! The copy is once: nothing follows A afterwards. B keeps one copy per
//! machine in memory, while that machine is connected, and forgets it with
//! the connection.

#[cfg(test)]
use schemars::JsonSchema;
use std::collections::BTreeSet;

use hide_kit::store::{ItemKind, Source, StoreRefusalCause};
use serde::{Deserialize, Serialize};

use crate::missions::{MissionScope, Strength};
use crate::model::{ColorTheme, ThemePreference};

/// One part of the settings a copy carries, as a row of its preview names
/// it, in the order the preview lists them.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SettingsCopyItem"))]
pub enum Item {
    Appearance,
    Mission,
    Models,
    HideAi,
    SleepAfter,
    IssueLink,
    Labs,
    Skills,
    Agents,
    Profiles,
}

impl Item {
    pub const ALL: [Self; 10] = [
        Self::Appearance,
        Self::Mission,
        Self::Models,
        Self::HideAi,
        Self::SleepAfter,
        Self::IssueLink,
        Self::Labs,
        Self::Skills,
        Self::Agents,
        Self::Profiles,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Mission => "mission",
            Self::Models => "models",
            Self::HideAi => "hide_ai",
            Self::SleepAfter => "sleep_after",
            Self::IssueLink => "issue_link",
            Self::Labs => "labs",
            Self::Skills => "skills",
            Self::Agents => "agents",
            Self::Profiles => "profiles",
        }
    }
}

/// A machine's settings another machine may copy, each item as this
/// machine has it now. An item it cannot say (its profiles not read yet)
/// is left out. The reader reads each item on its own ([`Settings::read`]):
/// an item a later build adds, or a value a later build adds inside one,
/// is one an earlier reader leaves out, and the other items still read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedSettings"))]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission: Option<Mission>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<Model>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_ai: Option<HideAi>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_after: Option<SleepAfter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_link: Option<IssueLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labs: Option<Labs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<StoreItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<AgentOn>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profiles: Option<Vec<Profile>>,
}

/// Settings › General › Appearance: the palette, the mode, the accent, the
/// interface and terminal text, the terminal font and the tool-icon numbers.
/// The interface language is not here: another computer's screen follows
/// the window's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedAppearance"))]
pub struct Appearance {
    pub color_theme: ColorTheme,
    pub theme: ThemePreference,
    pub accent_hex: String,
    pub font_size: f32,
    pub terminal_font_size: f32,
    pub terminal_font_family: String,
    pub rail_counts_shown: bool,
}

/// Settings › Mission: what a new mission starts from.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedMissionSettings"))]
pub struct Mission {
    pub concurrency: u8,
    pub default_scope: MissionScope,
    pub clean_merged: bool,
    pub default_strength: Strength,
}

/// One row of Settings › Models by purpose, its profile by name.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedModel"))]
pub struct Model {
    pub agent: String,
    /// The profile's name; `None` for the agent's built-in default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default)]
    pub purpose: String,
}

/// Settings › Hide AI: whether it is used, the item that answers and the
/// items asked when it cannot, each run on the machine itself.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedHideAi"))]
pub struct HideAi {
    pub enabled: bool,
    /// `None` until an item was chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_on: Option<AiItem>,
    #[serde(default)]
    pub fallback: Vec<AiItem>,
}

/// An agent, by Hide AI's id for it, one of its profiles by name, and the
/// model it is asked for there; empty is the agent's own default model.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedAiItem"))]
pub struct AiItem {
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    pub model: String,
}

/// Settings › Agents › Sleep after: hours, or `None` for Off.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedSleepAfter"))]
pub struct SleepAfter {
    pub hours: Option<u32>,
}

/// Settings › Agents › Starting work: link the issue in pull requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedIssueLink"))]
pub struct IssueLink {
    pub closes_instruction: bool,
}

/// Settings › Bots (once Labs; the wire keeps the `labs` id).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedLabs"))]
pub struct Labs {
    pub desk: bool,
}

/// Settings › Skills & MCP: one item of the machine's store as its own
/// report lists it, with no file and no key value. A repository's address
/// is as it may cross (`Source::carried`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedStoreItem"))]
pub struct StoreItem {
    pub kind: ItemKind,
    pub name: String,
    pub source: Source,
    pub on: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub off_for: BTreeSet<String>,
    /// The digest of a skill's files or of an MCP server's spec, never of
    /// a key value: the same item on two machines has the same one.
    pub digest: String,
}

/// One agent the machine's kit lists, and whether it is on there.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedAgentOn"))]
pub struct AgentOn {
    pub agent: String,
    pub on: bool,
}

/// One agent profile: its name, its program and the names of its
/// variables, never a value.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "CopiedProfile"))]
pub struct Profile {
    pub agent: String,
    pub name: String,
    /// Its own account as `hide agent profile add --account` takes it, so
    /// it means the same on another machine: a folder under the home as
    /// `~/…`, another folder as it is, or omp's profile name. `None` runs in
    /// the agent's default account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    #[serde(default)]
    pub variables: Vec<String>,
}

/// The most rows of a list item one machine hands another: past the most
/// any machine keeps (16 models, every adapter, a machine's profiles).
const MAX_ROWS: usize = 64;
/// The longest name, model, program or path a copy carries.
const MAX_TEXT: usize = 512;
/// The longest purpose a model row carries (`missions::Candidate`).
const MAX_PURPOSE: usize = 600;

fn text_fits(text: &str) -> bool {
    text.len() <= MAX_TEXT && !text.chars().any(char::is_control)
}

fn name_fits(text: &str) -> bool {
    !text.trim().is_empty() && text_fits(text)
}

fn source_fits(source: &Source) -> bool {
    match source {
        Source::Git {
            url,
            path,
            reference,
            commit,
            tag,
        } => {
            name_fits(url)
                && text_fits(path)
                && text_fits(commit)
                && reference.as_deref().is_none_or(text_fits)
                && tag.as_deref().is_none_or(text_fits)
        }
        Source::Folder { path } => name_fits(path),
        Source::Copy { from } => text_fits(from),
        Source::Pasted => true,
    }
}

impl Settings {
    /// Another machine's answer, read one item at a time: an item that
    /// does not read here, or is not within what a machine keeps of
    /// another's copy, is left out and named, and the others are offered.
    /// `None` when the answer is not an object at all.
    pub fn read(answer: serde_json::Value) -> Option<(Self, Vec<Item>)> {
        fn take<T: serde::de::DeserializeOwned>(value: serde_json::Value, slot: &mut Option<T>) {
            *slot = serde_json::from_value(value).ok();
        }
        let serde_json::Value::Object(mut fields) = answer else {
            return None;
        };
        let mut settings = Settings::default();
        let mut left_out = Vec::new();
        for item in Item::ALL {
            let Some(value) = fields.remove(item.as_str()) else {
                continue;
            };
            match item {
                Item::Appearance => take(value, &mut settings.appearance),
                Item::Mission => take(value, &mut settings.mission),
                Item::Models => take(value, &mut settings.models),
                Item::HideAi => take(value, &mut settings.hide_ai),
                Item::SleepAfter => take(value, &mut settings.sleep_after),
                Item::IssueLink => take(value, &mut settings.issue_link),
                Item::Labs => take(value, &mut settings.labs),
                Item::Skills => take(value, &mut settings.skills),
                Item::Agents => take(value, &mut settings.agents),
                Item::Profiles => take(value, &mut settings.profiles),
            }
            if !settings.bounded(item) {
                settings.leave_out(item);
            }
            if !settings.says(item) {
                left_out.push(item);
            }
        }
        Some((settings, left_out))
    }

    /// Whether `item`, when this value says it, is within what a machine
    /// keeps of another's copy: an answer from another machine is checked
    /// before any of it is shown or kept. Each owner checks its own values
    /// again as it writes.
    fn bounded(&self, item: Item) -> bool {
        let optional = |text: &Option<String>| text.as_deref().is_none_or(name_fits);
        let ai_item = |item: &AiItem| {
            name_fits(&item.agent) && optional(&item.profile) && text_fits(&item.model)
        };
        match item {
            Item::Appearance => self.appearance.as_ref().is_none_or(|appearance| {
                appearance.accent_hex.len() <= 16
                    && text_fits(&appearance.accent_hex)
                    && text_fits(&appearance.terminal_font_family)
                    && appearance.font_size.is_finite()
                    && appearance.terminal_font_size.is_finite()
            }),
            Item::Models => self.models.as_ref().is_none_or(|models| {
                models.len() <= MAX_ROWS
                    && models.iter().all(|model| {
                        name_fits(&model.agent)
                            && optional(&model.profile)
                            && optional(&model.model)
                            && optional(&model.effort)
                            && model.purpose.len() <= MAX_PURPOSE
                    })
            }),
            Item::HideAi => self.hide_ai.as_ref().is_none_or(|ai| {
                ai.runs_on.as_ref().is_none_or(ai_item)
                    && ai.fallback.len() <= MAX_ROWS
                    && ai.fallback.iter().all(ai_item)
            }),
            Item::Agents => self.agents.as_ref().is_none_or(|agents| {
                agents.len() <= MAX_ROWS && agents.iter().all(|agent| name_fits(&agent.agent))
            }),
            // A variable is added here as `NAME=` with no value, so a name
            // holding `=` would carry a value; it is refused.
            Item::Profiles => self.profiles.as_ref().is_none_or(|profiles| {
                profiles.len() <= MAX_ROWS
                    && profiles.iter().all(|profile| {
                        name_fits(&profile.agent)
                            && name_fits(&profile.name)
                            && optional(&profile.program)
                            && optional(&profile.account)
                            && profile.variables.len() <= MAX_ROWS
                            && profile
                                .variables
                                .iter()
                                .all(|name| name_fits(name) && !name.contains('='))
                    })
            }),
            Item::Skills => self.skills.as_ref().is_none_or(|items| {
                items.len() <= hide_kit::store::ITEM_LIMIT
                    && items.iter().all(|item| {
                        name_fits(&item.name)
                            && item.digest.len() <= 128
                            && text_fits(&item.digest)
                            && item.off_for.len() <= MAX_ROWS
                            && item.off_for.iter().all(|column| name_fits(column))
                            && source_fits(&item.source)
                    })
            }),
            Item::Mission | Item::SleepAfter | Item::IssueLink | Item::Labs => true,
        }
    }

    fn says(&self, item: Item) -> bool {
        match item {
            Item::Appearance => self.appearance.is_some(),
            Item::Mission => self.mission.is_some(),
            Item::Models => self.models.is_some(),
            Item::HideAi => self.hide_ai.is_some(),
            Item::SleepAfter => self.sleep_after.is_some(),
            Item::IssueLink => self.issue_link.is_some(),
            Item::Labs => self.labs.is_some(),
            Item::Skills => self.skills.is_some(),
            Item::Agents => self.agents.is_some(),
            Item::Profiles => self.profiles.is_some(),
        }
    }

    fn leave_out(&mut self, item: Item) {
        match item {
            Item::Appearance => self.appearance = None,
            Item::Mission => self.mission = None,
            Item::Models => self.models = None,
            Item::HideAi => self.hide_ai = None,
            Item::SleepAfter => self.sleep_after = None,
            Item::IssueLink => self.issue_link = None,
            Item::Labs => self.labs = None,
            Item::Skills => self.skills = None,
            Item::Agents => self.agents = None,
            Item::Profiles => self.profiles = None,
        }
    }

    /// The items this value says, in the preview's order.
    pub fn items(&self) -> impl Iterator<Item = Item> + '_ {
        Item::ALL.into_iter().filter(|item| self.says(*item))
    }
}

/// Where a copy onto this machine stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SettingsCopyState"))]
pub enum CopyState {
    /// This machine asked the other for its settings.
    Asking,
    /// The other machine's settings are here, each row compared with this
    /// machine's.
    Offered,
    /// The other machine did not hand its settings; why is in the log.
    Failed,
    /// The chosen items are being written.
    Applying,
    /// Every chosen item was written or failed; the rows say which.
    Applied,
}

/// How one chosen item ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SettingsCopyOutcome"))]
pub enum Outcome {
    Copied,
    /// Its owner refused it, or it could not be written; why is in the log,
    /// and choosing it again tries again.
    Failed,
}

/// One row of a copy's preview: an item the other machine has, whether
/// this machine has it the same already, and, once chosen, how it ended.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "SettingsCopyRow"))]
pub struct CopyRow {
    pub item: Item,
    pub same: bool,
    pub outcome: Option<Outcome>,
    /// For `agents`: the agents the other machine has on that are not
    /// installed here, which the copy cannot turn on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_installed: Vec<String>,
    /// For `skills`, once it failed: each skill or MCP server that did not
    /// arrive, with the store's own reason, the rest having arrived.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_copied: Vec<NotCopied>,
    /// For `skills`, once it failed whole: why, when the operator can act
    /// on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<RowFailure>,
}

/// One item of a store copy that did not arrive, and the store's reason.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "SettingsNotCopied"))]
pub struct NotCopied {
    pub kind: ItemKind,
    pub name: String,
    pub cause: StoreRefusalCause,
}

/// Why a row failed whole.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SettingsCopyRowFailure"))]
pub enum RowFailure {
    /// The connection to the other machine ended, or it did not hand what
    /// was asked in time.
    ConnectionEnded,
    /// Anything else; why is in the log.
    Failed,
}

/// What is left to do on this machine after a copy, each read from what
/// this machine already knows; a fact it does not read lists nothing.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SettingsCopyFollowUp"))]
pub enum FollowUp {
    /// An agent the copy turned on reads as signed out here, and its
    /// definition says how it signs in (`[sign_in]`, the adapters contract).
    AgentSignIn { agent: String },
    /// A variable of a profile the copy wrote has no value here.
    ProfileVariable {
        agent: String,
        profile: String,
        variable: String,
    },
    /// A checkout of this machine reads its code host as signed out, and
    /// that host's command that signs in.
    CodeHostSignIn { host: String, command: String },
    /// An MCP server the copy brought holds no value here for a key it
    /// names.
    McpKey { server: String, key: String },
}

/// One machine's copy onto this one (`status.settings_copy`, by that
/// machine's key).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct SettingsCopy {
    pub state: CopyState,
    /// The other machine's settings, as it handed them; the rows' words.
    pub from: Option<Settings>,
    pub rows: Vec<CopyRow>,
    pub follow_ups: Vec<FollowUp>,
    /// While a copy is written: the items chosen, and the store pass that
    /// takes in the other machine's store, which ends the copy.
    #[serde(skip)]
    pub(crate) applying: Option<Applying>,
}

/// The copy being written: what was chosen, and the request of the store
/// pass the `skills` row waits on, once it is queued.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Applying {
    pub(crate) chosen: Vec<Item>,
    pub(crate) store_request: Option<String>,
    /// The items the other machine left out, each failing alone.
    pub(crate) left_out: Vec<NotCopied>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer one Hide hands another, as a build of this shape writes
    /// it: a later build reads it, so a field renamed or retyped here fails.
    const ANSWER: &str = include_str!("../tests/fixtures/settings-copy/answer.json");

    #[test]
    fn an_answer_of_the_committed_shape_reads_every_item_and_writes_back_the_same() {
        let sample: serde_json::Value = serde_json::from_str(ANSWER).unwrap();
        let (settings, left_out) = Settings::read(sample.clone()).unwrap();
        assert_eq!(left_out, []);
        assert_eq!(settings.items().collect::<Vec<_>>(), Item::ALL);
        assert_eq!(serde_json::to_value(&settings).unwrap(), sample);
    }

    #[test]
    fn an_item_that_does_not_read_here_is_left_out_and_the_others_are_offered() {
        let mut answer: serde_json::Value = serde_json::from_str(ANSWER).unwrap();
        // A palette a later build adds, a variable that would carry a value,
        // and an item a later build adds.
        answer["appearance"]["color_theme"] = "sepia".into();
        answer["profiles"][0]["variables"][0] = "ANTHROPIC_API_KEY=sk-a".into();
        answer["shortcuts"] = serde_json::json!({"save": "cmd+s"});
        let (settings, left_out) = Settings::read(answer).unwrap();
        assert_eq!(left_out, [Item::Appearance, Item::Profiles]);
        assert_eq!(
            settings.items().collect::<Vec<_>>(),
            [
                Item::Mission,
                Item::Models,
                Item::HideAi,
                Item::SleepAfter,
                Item::IssueLink,
                Item::Labs,
                Item::Skills,
                Item::Agents,
            ]
        );
        assert_eq!(Settings::read(serde_json::json!([])), None);
    }
}
