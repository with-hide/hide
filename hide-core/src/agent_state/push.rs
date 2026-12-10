//! The one list every notice reads: 내 차례 as the core classifies it
//! (operator decision 2026-12-03, mission-126). A notice goes out only for a
//! line that enters this list and is withdrawn when the line leaves it; the
//! daemon's notifier (`hided/src/notifier.rs`) owns when, where and how
//! often, and reads nothing else.
//!
//! A line is a root agent that waits on the operator's answer (a question, an
//! approval, a block, a raised ask, a person's turn or an unread failure,
//! never a finished turn or a View alone), or a line no agent row carries
//! (`OWN_GROUPS` names which of those stand in 내 차례: a mission's own row, an
//! automation stopped for a person, a Hide Bot thread that asks, a connection
//! request that waits). Each line
//! carries what its notice says, where a tap opens (its key), since when it
//! waits, and the asks it stands for, each under a key that stays the same
//! across a restart of the daemon (`TurnRow::asks`), so a line once rung is
//! never rung again for the same ask.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::tally::phone::{AgentKey, PhoneAgent, PhoneAsk, PhoneBotAskKind, PhoneBots, Projection};
use super::tally::scope::OWN_GROUPS;
use super::turn::human_key;
use crate::agent_state::AgentGroup;
use crate::automations::AutomationsSnapshot;

/// The device word of a line no agent row carries, by its kind: with the
/// line's id as the pane, the pair a notice opens on the phone
/// (`web/src/mobile/pushOpen.ts`) and its tag. No node id spells one (a node
/// id has no `:`), so it never meets an agent's key.
pub const OWN_BOT: &str = "hide:bot";
pub const OWN_MISSION: &str = "hide:mission";
pub const OWN_AUTOMATION: &str = "hide:automation";
/// A connection request's line, which only this machine's windows are told of
/// (PRD external-connections B21, B22).
pub const OWN_CONNECTION: &str = "hide:connection";
/// A notice that stands for several lines that came at once: its tap opens
/// 내 차례 itself.
pub const OWN_LIST: &str = "hide:list";

const OWN: [&str; 5] = [
    OWN_BOT,
    OWN_MISSION,
    OWN_AUTOMATION,
    OWN_CONNECTION,
    OWN_LIST,
];

/// Whether a notice's key is a line's no agent row carries, or a batch's.
pub fn is_own(key: &AgentKey) -> bool {
    OWN.contains(&key.device_id.as_str())
}

/// What a line of 내 차례 is, which a receiver opens it by.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Agent,
    Mission,
    Bot,
    Automation,
    Connection,
    /// Several lines that came within one settle window, one notice.
    List,
}

impl LineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Mission => "mission",
            Self::Bot => "bot",
            Self::Automation => "automation",
            Self::Connection => "connection",
            Self::List => "list",
        }
    }

    /// Whether the line is this machine's windows' alone: never in a batch
    /// with other lines, never a phone's or another computer's, which can
    /// neither list nor approve it.
    pub fn stays_here(self) -> bool {
        self == Self::Connection
    }
}

/// The states a notification announces; the wire value is also the key of
/// the receiver's translated word for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoticeState {
    NeedsYou,
    /// A new phone paired with this computer, told to the phones already
    /// paired and the computers that may open it (PRD device-connect-iroh
    /// D-70); it names no line and stands outside 내 차례.
    PhonePaired,
}

impl NoticeState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeedsYou => "needs_you",
            Self::PhonePaired => "phone_paired",
        }
    }
}

/// One notification. It carries data only: the title and the place are the
/// operator's own words, the state is a key the receiver words in its own
/// language.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notice {
    /// Where a tap opens, and the tag a later notice or a clear names it by.
    pub key: AgentKey,
    pub kind: LineKind,
    /// How many lines it stands for: one, or a batch's count, which the
    /// receiver words as "내 차례 N건 · <title> 외 N-1건".
    pub count: usize,
    /// The line's title; a batch's is its first line's.
    pub title: String,
    pub state: NoticeState,
    /// The row's own status code and already-chosen second-line sentence.
    pub status_code: Option<String>,
    pub detail: Option<String>,
    /// What the core asks on the row for the agent, which the receiver
    /// words in its own language.
    pub subject: Option<crate::model::AskSubject>,
    /// The project (`project`, or the part of `project · branch` before the
    /// branch separator); empty when the line has no place.
    pub place: String,
}

/// A notice's subject as another machine sent it, when this build can read
/// it: a window words only a subject it knows (PRD device-connect-iroh D-60).
pub fn known_subject(subject: serde_json::Value) -> Option<serde_json::Value> {
    serde_json::from_value::<crate::model::AskSubject>(subject)
        .ok()
        .and_then(|subject| serde_json::to_value(subject).ok())
}

/// One line of 내 차례.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnRow {
    /// What its notice says now; its key is the line's.
    pub notice: Notice,
    /// The asks it stands for, each a key that names this line and that ask
    /// and stays the same across a restart: an agent's by the core's
    /// `RowState::ask_keys` and its persons' turns, a mission's by each ask
    /// and since when, a Hide Bot thread's by its question, an automation's
    /// by when it stopped. The line rings while one of them was never rung.
    pub asks: Vec<String>,
    /// What each of its asks that a person's turn declares says, by ask.
    pub subjects: BTreeMap<String, crate::model::AskSubject>,
    /// Since when it waits, when the core knows.
    pub since_unix_ms: Option<u64>,
}

impl TurnRow {
    pub fn key(&self) -> &AgentKey {
        &self.notice.key
    }

    /// Whether the line rings: it stands for an ask `rung` does not know.
    pub fn rings(&self, rung: impl Fn(&str) -> bool) -> bool {
        self.asks.iter().any(|ask| !rung(ask))
    }

    /// What its ring says: its notice, unless the line leads with a
    /// person's turn already rung while another is new, which it then says
    /// (B5, B17: a second person's turn on a waiting root is news).
    pub fn worded(&self, rung: impl Fn(&str) -> bool) -> Notice {
        let new: Vec<&crate::model::AskSubject> = self
            .subjects
            .iter()
            .filter(|(ask, _)| !rung(ask))
            .map(|(_, subject)| subject)
            .collect();
        match new.first() {
            Some(subject)
                if !new
                    .iter()
                    .any(|new| Some(*new) == self.notice.subject.as_ref()) =>
            {
                Notice {
                    subject: Some((*subject).clone()),
                    ..self.notice.clone()
                }
            }
            _ => self.notice.clone(),
        }
    }
}

/// 내 차례 as one pass reads it: its lines by key, and the agent roots the
/// projection lists, so an agent line that left the list while its root is
/// gone from it (a device that dropped) is told apart from one the operator
/// answered.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TurnList {
    rows: BTreeMap<AgentKey, TurnRow>,
    roots: BTreeSet<AgentKey>,
}

impl TurnList {
    /// The lines of 내 차례 from the phone projection (every machine's agent
    /// roots, which it never caps), the Hide Bot questions (`desk_threads.asks`,
    /// which the bots frame never caps) and this machine's missions and
    /// automations read in full (`OwnAsks`).
    pub fn of(agents: &Projection, bots: &PhoneBots, own: &OwnAsks) -> Self {
        let mut list = Self::default();
        for agent in agents.agents() {
            let key = agent.key();
            if agent.root_pane_id != agent.pane_id {
                continue;
            }
            list.roots.insert(key.clone());
            if waits(agent) {
                list.insert(agent_row(key, agent));
            }
        }
        if OWN_GROUPS.desk_asks == AgentGroup::NeedsYou {
            for row in bot_rows(bots) {
                list.insert(row);
            }
        }
        for row in &own.rows {
            list.insert(row.clone());
        }
        list
    }

    fn insert(&mut self, row: TurnRow) {
        self.rows.insert(row.key().clone(), row);
    }

    pub fn get(&self, key: &AgentKey) -> Option<&TurnRow> {
        self.rows.get(key)
    }

    pub fn rows(&self) -> impl Iterator<Item = &TurnRow> {
        self.rows.values()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many lines a phone's 내 차례 has: every line but the ones that
    /// stay on this machine.
    pub fn phone_len(&self) -> usize {
        self.rows
            .values()
            .filter(|row| !row.notice.kind.stays_here())
            .count()
    }

    /// Whether `key` is an agent root the projection lists, in 내 차례 or
    /// not: one that is not is gone from the list, not answered.
    pub fn lists_root(&self, key: &AgentKey) -> bool {
        self.roots.contains(key)
    }
}

/// Whether a root agent waits on the operator's answer: it stands in Needs
/// You by the group notices follow (`notice_group`: a raised descendant
/// already moved it there) and its ask is unread. A read ask is read: it
/// clears a notice and never rings again (needs-you-cleanup D-10, B12).
fn waits(agent: &PhoneAgent) -> bool {
    agent.notice_group == "needs_you" && !agent.read
}

/// The notice a root agent's line says, worded from its row as it is now.
pub fn agent_notice(key: &AgentKey, agent: &PhoneAgent) -> Notice {
    Notice {
        key: key.clone(),
        kind: LineKind::Agent,
        count: 1,
        title: agent.title.clone(),
        state: NoticeState::NeedsYou,
        status_code: Some(agent.status_code.clone()),
        detail: agent.detail.clone(),
        subject: agent.subject.clone(),
        place: agent
            .place
            .as_deref()
            .map(|place| place.split(" · ").next().unwrap_or(place).to_owned())
            .unwrap_or_default(),
    }
}

fn agent_row(key: AgentKey, agent: &PhoneAgent) -> TurnRow {
    let tag = key.tag();
    let mut asks: BTreeSet<String> = agent
        .ask_keys
        .iter()
        .cloned()
        .chain(agent.human_turns.keys().map(|id| human_key(id)))
        .collect();
    if asks.is_empty() {
        // A row from a core before ask keys is known by when it last moved.
        asks.insert(format!(
            "since:{}",
            agent.changed_at_unix_ms.unwrap_or_default()
        ));
    }
    TurnRow {
        notice: agent_notice(&key, agent),
        asks: asks.into_iter().map(|ask| format!("{tag}#{ask}")).collect(),
        subjects: agent
            .human_turns
            .iter()
            .map(|(id, subject)| (format!("{tag}#{}", human_key(id)), subject.clone()))
            .collect(),
        since_unix_ms: agent.changed_at_unix_ms,
    }
}

fn own_row(
    kind: LineKind,
    device: &str,
    id: &str,
    title: &str,
    detail: Option<String>,
    asks: impl IntoIterator<Item = String>,
    since_unix_ms: Option<u64>,
) -> TurnRow {
    let key = AgentKey {
        device_id: device.to_owned(),
        pane_id: id.to_owned(),
    };
    let tag = key.tag();
    TurnRow {
        notice: Notice {
            key,
            kind,
            count: 1,
            title: title.to_owned(),
            state: NoticeState::NeedsYou,
            status_code: None,
            detail,
            subject: None,
            place: String::new(),
        },
        asks: asks.into_iter().map(|ask| format!("{tag}#{ask}")).collect(),
        subjects: BTreeMap::new(),
        since_unix_ms,
    }
}

/// A Hide Bot thread that asks: its ask id is new for each question, so a
/// new one is a new line (PRD Hide Bot 2 B37).
fn bot_rows(bots: &PhoneBots) -> impl Iterator<Item = TurnRow> + '_ {
    bots.asks.iter().map(|ask| {
        let name = bots
            .bot(&ask.bot)
            .map_or(ask.bot.as_str(), |bot| bot.name.as_str());
        let line = match &ask.ask {
            PhoneBotAskKind::Question { line } | PhoneBotAskKind::Bot { line } => {
                Some(line.clone())
            }
            // A session stopped on a screen only a person ends is said by
            // its subject, which each window words in its language.
            PhoneBotAskKind::Session {
                subject: Some(_), ..
            } => None,
            PhoneBotAskKind::Session { line, .. } => Some(line.clone()),
            PhoneBotAskKind::Approval { .. } => None,
            // A thread's mission: its title, and its decision's words when
            // it asks one (with-hide/hide#3802).
            PhoneBotAskKind::Mission { title, line, .. } => Some(match line {
                Some(line) => format!("{title} · {line}"),
                None => title.clone(),
            }),
        };
        let detail = line.map_or_else(|| name.to_owned(), |line| format!("{name} · {line}"));
        let mut row = own_row(
            LineKind::Bot,
            OWN_BOT,
            &ask.id,
            &ask.title,
            Some(detail),
            [String::from("ask")],
            Some(ask.since_unix_ms),
        );
        if let PhoneBotAskKind::Session { subject, .. } = &ask.ask {
            row.notice.subject.clone_from(subject);
        }
        row
    })
}

/// This machine's missions and automations that stand in 내 차례, read in
/// full from the core's own inputs before any screen or channel caps them:
/// the phone's frames keep at most `MAX_OPEN` missions and
/// `MAX_AUTOMATIONS` automations, and a line past those still rings.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OwnAsks {
    rows: Vec<TurnRow>,
    /// The project each asking mission works in, by mission id, as its row
    /// names it from the catalog; what this machine tells the machines that
    /// may open it (`peer_work::told`) and nothing it rings.
    places: BTreeMap<String, String>,
}

/// What a mission's line reads of the core's mission (`MissionView`).
#[derive(Deserialize)]
struct MissionAsksIn {
    id: String,
    title: String,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    asks: Vec<PhoneAsk>,
}

impl OwnAsks {
    /// The lines from the core's `rest` (`missions` and the device scope's
    /// `mission_asks`, `automation_asks`, `automation_looks` and
    /// `connection_requests`) and its
    /// automations section, each in the group `OWN_GROUPS` names.
    pub fn read(rest: &Value, automations: Option<&AutomationsSnapshot>) -> Self {
        let ids = |field: &str| -> Vec<&str> {
            rest.pointer(&format!("/navigator/agent_scope/{field}"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect()
        };
        let mut rows = Vec::new();
        let mut places = BTreeMap::new();
        if OWN_GROUPS.mission_asks == AgentGroup::NeedsYou {
            let asking = ids("mission_asks");
            let missions = rest
                .pointer("/missions/items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|item| {
                    item.get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| asking.contains(&id))
                });
            for item in missions {
                match MissionAsksIn::deserialize(item) {
                    Ok(mission) => {
                        if let Some(place) = catalog_label(rest, &mission) {
                            places.insert(mission.id.clone(), place);
                        }
                        rows.push(mission_row(&mission));
                    }
                    Err(error) => crate::diagnostic!(serde_json::json!({
                        "component": "notices", "kind": "notice.mission_unreadable",
                        "message": error.to_string(),
                    })),
                }
            }
        }
        if let Some(section) = automations {
            for (field, what, group) in [
                ("automation_asks", "paused", OWN_GROUPS.automation_asks),
                ("automation_looks", "look", OWN_GROUPS.automation_looks),
            ] {
                if group != AgentGroup::NeedsYou {
                    continue;
                }
                for id in ids(field) {
                    if let Some(automation) = section.items.iter().find(|item| item.id == id) {
                        rows.push(automation_row(automation, what));
                    }
                }
            }
        }
        if OWN_GROUPS.connection_requests == AgentGroup::NeedsYou {
            let requests = rest
                .pointer("/navigator/agent_scope/connection_requests")
                .and_then(Value::as_array)
                .into_iter()
                .flatten();
            for request in requests {
                match ConnectionRequestIn::deserialize(request) {
                    Ok(request) => rows.push(connection_row(&request)),
                    Err(error) => crate::diagnostic!(serde_json::json!({
                        "component": "notices", "kind": "notice.connection_unreadable",
                        "message": error.to_string(),
                    })),
                }
            }
        }
        Self { rows, places }
    }

    /// The project the asking mission `id` works in, when the catalog names it.
    pub fn mission_place(&self, id: &str) -> Option<&str> {
        self.places.get(id).map(String::as_str)
    }
}

/// The label of the project a mission works in, from this machine's catalog
/// and its connected devices' (`catalogWorkspaces` on the screen), matched by
/// the project's id and its device.
fn catalog_label(rest: &Value, mission: &MissionAsksIn) -> Option<String> {
    let id = mission.workspace_id.as_deref()?;
    let local = rest
        .pointer("/navigator/workspaces")
        .and_then(Value::as_array);
    let remote = rest
        .pointer("/status/remote")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| row.pointer("/session/workspaces").and_then(Value::as_array));
    local
        .into_iter()
        .chain(remote)
        .flatten()
        .find(|workspace| {
            workspace.get("id").and_then(Value::as_str) == Some(id)
                && (mission.device_id.is_none()
                    || workspace.get("device_id").and_then(Value::as_str)
                        == mission.device_id.as_deref())
        })
        .and_then(|workspace| workspace.get("label").and_then(Value::as_str))
        .filter(|label| !label.is_empty())
        .map(str::to_owned)
}

/// What a connection request's line reads of the core's
/// `ConnectionRequestLine`.
#[derive(Deserialize)]
struct ConnectionRequestIn {
    line: String,
    name: String,
    #[serde(default)]
    bot: Option<String>,
    since_unix_ms: u64,
}

/// A connection request's line: keyed by the line a newer request of the name
/// keeps, so it rings once however often the tool asks again (B22). Its detail
/// is the bot it asks to talk with, absent for a full connection; the window
/// words both.
fn connection_row(request: &ConnectionRequestIn) -> TurnRow {
    own_row(
        LineKind::Connection,
        OWN_CONNECTION,
        &request.line,
        &request.name,
        request.bot.clone(),
        [String::from("ask")],
        Some(request.since_unix_ms),
    )
}

/// A mission's one row (`runtime::mission_asks`): each thing it asks is its
/// own ask, by kind, the nodes it is about and since when, so a second
/// decision rings again and the same one never does.
fn mission_row(mission: &MissionAsksIn) -> TurnRow {
    let mut asks: Vec<String> = mission
        .asks
        .iter()
        .map(|ask| {
            let nodes = ask
                .node
                .iter()
                .chain(&ask.nodes)
                .cloned()
                .collect::<Vec<_>>()
                .join(",");
            format!("{}:{nodes}@{}", ask.kind, ask.since_unix_ms)
        })
        .collect();
    if asks.is_empty() {
        // A core before the mission's asks names the mission alone.
        asks.push(String::from("ask"));
    }
    let since = mission.asks.iter().map(|ask| ask.since_unix_ms).min();
    own_row(
        LineKind::Mission,
        OWN_MISSION,
        &mission.id,
        &mission.title,
        None,
        asks,
        since,
    )
}

/// An automation's line of one kind: stopped for a person (`paused`, by
/// when it stopped) or a once run that ended (`look`, by its run).
fn automation_row(automation: &crate::automations::AutomationSnapshot, what: &str) -> TurnRow {
    let (ask, since) = match what {
        "paused" => {
            let at = automation.paused.as_ref().map(|pause| pause.at_unix_ms);
            (format!("paused@{}", at.unwrap_or_default()), at)
        }
        _ => (
            format!("look:{}", automation.look_run.unwrap_or_default()),
            None,
        ),
    };
    own_row(
        LineKind::Automation,
        OWN_AUTOMATION,
        &automation.id,
        &automation.name,
        None,
        [ask],
        since,
    )
}

/// The lines a test reads one projection after another as the notifier
/// would ring them: the first pass seeds and rings nothing; later ones ring
/// each line that stands for an ask never rung, and say which lines left.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Rings {
    rung: BTreeSet<String>,
    last: Option<BTreeSet<AgentKey>>,
}

#[cfg(test)]
impl Rings {
    pub(crate) fn observe(&mut self, projection: &Projection) -> (Vec<Notice>, BTreeSet<AgentKey>) {
        let list = TurnList::of(projection, &PhoneBots::default(), &OwnAsks::default());
        let now: BTreeSet<AgentKey> = list.rows().map(|row| row.key().clone()).collect();
        let seeding = self.last.is_none();
        let left = self
            .last
            .replace(now)
            .unwrap_or_default()
            .into_iter()
            .filter(|key| list.get(key).is_none())
            .collect();
        let mut rang = Vec::new();
        for row in list.rows() {
            if !seeding && row.rings(|ask| self.rung.contains(ask)) {
                rang.push(row.worded(|ask| self.rung.contains(ask)));
            }
            self.rung.extend(row.asks.iter().cloned());
        }
        (rang, left)
    }
}
