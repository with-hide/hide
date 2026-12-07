//! What the operator is shown, and where: every kind of item a notice can be
//! about against every surface that shows one (mission-132 notice-table,
//! operator decision 2026-12-05: "the table is the contract").
//!
//! [`row`] is a `match` over [`NoticeKind`] that names, for each surface,
//! the group or mark the item stands in there, or that it is not there. A
//! new kind does not compile until its row is written, and a new surface
//! does not compile until every row says where it stands on it.
//! `contracts/notice-surfaces.json` is [`contract`] written out; the test
//! below fails until the committed file equals it, and the web shell's
//! `web/src/noticeSurfaces.test.ts` reads that file to check the screen's
//! own derivations, as `runtime::tests::notice_table` checks the core's
//! lists.
//!
//! [`KNOWN_GAPS`] are the cells where a surface does not show an item as
//! its row says today, each with its number on the notice map and why. The
//! tests hold each one to what it shows today, so a gap that closes fails
//! until it is struck from the list, and the list only shrinks: a gap past
//! the ones pinned there fails too (`docs/CODE_REVIEW.md`, Fragmentation).

use serde::Serialize;
use serde_json::{Value, json};

use super::AgentGroup;

/// Defines an enum of unit variants with a wire name and a line each, and
/// `ALL`, every variant in declaration order, so no list of them is kept
/// by hand.
macro_rules! listed {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $wire:literal, $says:literal;)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Its name in the contract file.
            pub fn wire(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire),+
                }
            }

            /// What it is, in the words of the notice map.
            pub fn says(self) -> &'static str {
                match self {
                    $(Self::$variant => $says),+
                }
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.wire())
            }
        }
    };
}

listed! {
    /// Every kind of item the operator can be shown.
    NoticeKind {
        AgentTurn = "agent_turn", "An agent session waits on the operator: a question, an approval or a block";
        AgentDone = "agent_done", "An agent session finished a turn not read yet";
        DeviceAgentTurn = "device_agent_turn", "An agent session on a connected device waits on the operator";
        AgentWorking = "agent_working", "An agent session at work";
        AgentResting = "agent_resting", "An agent session read and resting";
        MissionAsk = "mission_ask", "An open mission asks the operator";
        FinishedMissionAsk = "finished_mission_ask", "A finished mission still asks the operator";
        PutAwayMissionAsk = "put_away_mission_ask", "A mission that asks, put away by the operator";
        AutomationPaused = "automation_paused", "An automation stopped for a person to fix";
        AutomationPausedByOperator = "automation_paused_by_operator", "An automation the operator paused";
        AutomationLook = "automation_look", "A once automation's ended run, not opened yet";
        AutomationRest = "automation_rest", "An automation's run the operator looked at";
        AutomationUnseenRun = "automation_unseen_run", "A repeating automation's run with results not seen yet";
        AutomationPastPhoneFrame = "automation_past_phone_frame", "An automation stopped for a person, past the phone frame's cap";
        BotAutomationPosted = "bot_automation_posted", "A bot automation's run that wrote a post in its bot's room";
        BotAutomationNoPost = "bot_automation_no_post", "A bot automation's once run that ended without a post";
        BotAutomationPaused = "bot_automation_paused", "A bot automation stopped for a person to fix";
        BotThreadAsks = "bot_thread_asks", "A Hide Bot thread asks the operator";
        BotThreadUnreadReply = "bot_thread_unread_reply", "A Hide Bot thread's finished reply not read yet";
        BotThreadReadQuestion = "bot_thread_read_question", "A Hide Bot thread's question the operator read, not answered";
        BotThreadWorking = "bot_thread_working", "A Hide Bot thread at work";
        BotThreadAsksWhileOff = "bot_thread_asks_while_off", "A Hide Bot thread that asks, with Hide Bot turned off";
        BotThreadReadWhileOff = "bot_thread_read_while_off", "A Hide Bot thread's read question, with Hide Bot turned off";
        ConnectionRequest = "connection_request", "A connection request waits for the operator's approval";
        PeerAgentTurn = "peer_agent_turn", "A paired machine's agent session waits on the operator";
        PeerOwnLine = "peer_own_line", "A paired machine's mission, automation or Hide Bot line in its 내 차례";
    }
}

listed! {
    /// Every surface that shows the operator an item.
    Surface {
        Sidebar = "sidebar", "The sidebar's 내 차례 and 읽을 것";
        Tasks = "tasks", "The task list's groups, 쉬는 중 included";
        RowMark = "row_mark", "The status mark on the item's row, a mission's chip or a bot group's head";
        BotTile = "bot_tile", "The dot on a bot's tile in the sidebar";
        AutomationCount = "automation_count", "The number on the sidebar's automation line";
        Missions = "missions", "The 내 차례 of the Missions screen and the mission map";
        // The phone's list stands apart from the desktop's screen, which
        // reads the notice list ahead of it (mission-135 desktop).
        PhoneMissions = "phone_missions", "The 내 차례 of the phone's Missions list";
        Phone = "phone", "The phone's lists";
        PhoneTab = "phone_tab", "The number on the phone's 알림 tab";
        Push = "push", "A notice: the desktop's, another computer's or the phone's";
        AppBadge = "app_badge", "The number on the app icon and the phone's icon";
        DeviceTile = "device_tile", "The machine's tile on the device rail: its number or done dot";
    }
}

/// Where an item stands on one surface: the group of a list, the tone of a
/// mark or dot (`NeedsYou` a turn, `Done` to read, `Working` at work, `Seen`
/// quiet or dimmed), or, on a surface that only counts or rings, `Counted`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Place {
    Group(AgentGroup),
    Counted,
}

impl Place {
    pub const NEEDS_YOU: Self = Self::Group(AgentGroup::NeedsYou);
    pub const DONE: Self = Self::Group(AgentGroup::Done);
    pub const WORKING: Self = Self::Group(AgentGroup::Working);
    pub const SEEN: Self = Self::Group(AgentGroup::Seen);

    pub fn wire(self) -> &'static str {
        match self {
            Self::Group(group) => group.name(),
            Self::Counted => "counted",
        }
    }
}

impl Serialize for Place {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire())
    }
}

/// One kind's row: where it stands on each surface, `None` where it is not.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub sidebar: Option<Place>,
    pub tasks: Option<Place>,
    pub row_mark: Option<Place>,
    pub bot_tile: Option<Place>,
    pub automation_count: Option<Place>,
    pub missions: Option<Place>,
    pub phone_missions: Option<Place>,
    pub phone: Option<Place>,
    pub phone_tab: Option<Place>,
    pub push: Option<Place>,
    pub app_badge: Option<Place>,
    pub device_tile: Option<Place>,
}

impl Row {
    /// The cell on `surface`.
    pub fn on(&self, surface: Surface) -> Option<Place> {
        match surface {
            Surface::Sidebar => self.sidebar,
            Surface::Tasks => self.tasks,
            Surface::RowMark => self.row_mark,
            Surface::BotTile => self.bot_tile,
            Surface::AutomationCount => self.automation_count,
            Surface::Missions => self.missions,
            Surface::PhoneMissions => self.phone_missions,
            Surface::Phone => self.phone,
            Surface::PhoneTab => self.phone_tab,
            Surface::Push => self.push,
            Surface::AppBadge => self.app_badge,
            Surface::DeviceTile => self.device_tile,
        }
    }
}

const NEEDS_YOU: Option<Place> = Some(Place::NEEDS_YOU);
const DONE: Option<Place> = Some(Place::DONE);
const WORKING: Option<Place> = Some(Place::WORKING);
const SEEN: Option<Place> = Some(Place::SEEN);
const COUNTED: Option<Place> = Some(Place::Counted);

/// Where `kind` shows, written once: the core's lists and the screens still
/// decide it, and the tests hold each of them to this row.
pub fn row(kind: NoticeKind) -> Row {
    use NoticeKind::*;
    match kind {
        AgentTurn => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: NEEDS_YOU,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: NEEDS_YOU,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        // A pane of a connected device is the same as one of this machine.
        DeviceAgentTurn => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: NEEDS_YOU,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: NEEDS_YOU,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        AgentDone => Row {
            sidebar: DONE,
            tasks: DONE,
            row_mark: DONE,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: DONE,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: DONE,
        },
        AgentWorking => Row {
            sidebar: None,
            tasks: WORKING,
            row_mark: WORKING,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: WORKING,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        AgentResting => Row {
            sidebar: None,
            tasks: SEEN,
            row_mark: SEEN,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: SEEN,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        MissionAsk => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: NEEDS_YOU,
            bot_tile: None,
            automation_count: None,
            missions: NEEDS_YOU,
            phone_missions: NEEDS_YOU,
            phone: NEEDS_YOU,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        // A finished mission that still asks shows where an open one does
        // (operator decision 2026-12-05).
        FinishedMissionAsk => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: NEEDS_YOU,
            bot_tile: None,
            automation_count: None,
            missions: NEEDS_YOU,
            phone_missions: NEEDS_YOU,
            phone: NEEDS_YOU,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        // Put away, it leaves 내 차례 everywhere until a newer ask
        // (`docs/status-model/questions.md`).
        PutAwayMissionAsk => Row {
            sidebar: None,
            tasks: None,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        AutomationPaused => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: NEEDS_YOU,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        AutomationPausedByOperator => Row {
            sidebar: None,
            tasks: None,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        AutomationLook => Row {
            sidebar: DONE,
            tasks: DONE,
            row_mark: None,
            bot_tile: None,
            automation_count: COUNTED,
            missions: None,
            phone_missions: None,
            phone: DONE,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: DONE,
        },
        // Rests are the desktop's alone (`docs/ui-behavior/automations.md`).
        AutomationRest => Row {
            sidebar: None,
            tasks: SEEN,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        AutomationUnseenRun => Row {
            sidebar: None,
            tasks: None,
            row_mark: None,
            bot_tile: None,
            automation_count: COUNTED,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        // Past the frame's cap the phone lists it as a number of more lines,
        // and every count still counts it.
        AutomationPastPhoneFrame => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        // A bot automation's results are the bot's: its post is a thread
        // (PRD bot-automation D-18, B14), whose reply is that thread's line
        // (`BotThreadUnreadReply`), never an automation's.
        BotAutomationPosted => Row {
            sidebar: None,
            tasks: None,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        // With no post it is read as an agent's run is
        // (`docs/ui-behavior/automations.md`).
        BotAutomationNoPost => Row {
            sidebar: DONE,
            tasks: DONE,
            row_mark: None,
            bot_tile: None,
            automation_count: COUNTED,
            missions: None,
            phone_missions: None,
            phone: DONE,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: DONE,
        },
        BotAutomationPaused => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: NEEDS_YOU,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        BotThreadAsks => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: NEEDS_YOU,
            bot_tile: NEEDS_YOU,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: NEEDS_YOU,
            phone_tab: COUNTED,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        // A thread is a session whose parent is its bot: its finished reply
        // not read stands where a session's finished turn does (mission-132
        // bot-reads, operator decision 2026-12-05), a bot automation's
        // posted run among them.
        BotThreadUnreadReply => Row {
            sidebar: DONE,
            tasks: DONE,
            row_mark: DONE,
            bot_tile: DONE,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: DONE,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: DONE,
        },
        // It rests on the phone as on the desktop (operator decision
        // 2026-12-05).
        BotThreadReadQuestion => Row {
            sidebar: None,
            tasks: SEEN,
            row_mark: SEEN,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: SEEN,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        BotThreadWorking => Row {
            sidebar: None,
            tasks: None,
            row_mark: WORKING,
            bot_tile: WORKING,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        // Off, Hide Bot calls no one (PRD bot-automation D-17): its ask is
        // drawn as a read one.
        BotThreadAsksWhileOff => Row {
            sidebar: None,
            tasks: None,
            row_mark: SEEN,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        BotThreadReadWhileOff => Row {
            sidebar: None,
            tasks: None,
            row_mark: SEEN,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            device_tile: None,
        },
        // The desktop's alone: only this machine's windows list, count and
        // are told of it, and approve it in Settings (PRD
        // external-connections B21, B22).
        ConnectionRequest => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: COUNTED,
            app_badge: COUNTED,
            device_tile: NEEDS_YOU,
        },
        // Beside this machine's own work, never in its numbers or its phone
        // (PRD device-connect-iroh D-50); its own machine rings this one.
        PeerAgentTurn => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: NEEDS_YOU,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: COUNTED,
            app_badge: None,
            device_tile: NEEDS_YOU,
        },
        PeerOwnLine => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: COUNTED,
            app_badge: None,
            device_tile: NEEDS_YOU,
        },
    }
}

/// Where a gap is decided: in a list of the core's, which every screen then
/// draws, or in a screen's own derivation from the raw sections while the
/// core's list says what the row says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decider {
    Core,
    Screen,
}

impl Decider {
    pub fn wire(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Screen => "screen",
        }
    }
}

/// A cell where a surface does not show an item as its row says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Gap {
    /// Its number on the notice map (`agents/runs/notice-map`, 2026-12-05).
    pub number: u8,
    pub kind: NoticeKind,
    pub surface: Surface,
    /// What the surface shows today.
    pub today: Option<Place>,
    pub decider: Decider,
    /// Why, in one line.
    pub reason: &'static str,
}

const fn gap(
    number: u8,
    kind: NoticeKind,
    surface: Surface,
    today: Option<Place>,
    decider: Decider,
    reason: &'static str,
) -> Gap {
    Gap {
        number,
        kind,
        surface,
        today,
        decider,
        reason,
    }
}

const FINISHED_MISSION: &str = "The phone's Missions list keeps open missions only (web/src/missionList.ts missionEntry without the notice list).";
const PUT_AWAY: &str = "The phone's Missions list regroups by a mission's asks, not the notice list, which skips a put-away mission (web/src/missionList.ts missionEntry without the notice list).";
const PEER_LINES: &str = "A machine tells the machines that open it of its agent rows only (hide-core/src/peer_work.rs told).";
const PHONE_PAUSE: &str = "The pause rule is restated on each screen: given a frame that names an automation the operator paused, the phone lists and counts it (web/src/mobile/gather.ts asksOf, store.ts useOwnLines) where the desktop drops it (web/src/ownAsks.ts automationAsks).";

/// The cells no surface keeps yet. Strike one when its surface is moved
/// onto the core's list; never add one, but where the operator moves a row
/// ahead of a surface that does not read its list yet (gap 9, mission-132
/// bot-reads, whose phone mission-135 carries), or where a surface splits
/// and the part that does not read the list yet keeps the gap (gaps 2 and
/// 3, mission-135: seven cells struck, two moved to `PhoneMissions`).
pub const KNOWN_GAPS: &[Gap] = {
    use Decider::{Core, Screen};
    use NoticeKind::*;
    use Surface::*;
    &[
        // Gaps 2 and 3 once stood on `Missions` and `RowMark` together;
        // the desktop's screen and chip read the notice list now, and the
        // phone's list, which does not yet, keeps them on its own surface.
        gap(
            2,
            FinishedMissionAsk,
            PhoneMissions,
            None,
            Screen,
            FINISHED_MISSION,
        ),
        gap(
            3,
            PutAwayMissionAsk,
            PhoneMissions,
            NEEDS_YOU,
            Screen,
            PUT_AWAY,
        ),
        gap(4, PeerOwnLine, Sidebar, None, Core, PEER_LINES),
        gap(4, PeerOwnLine, Tasks, None, Core, PEER_LINES),
        gap(4, PeerOwnLine, DeviceTile, None, Core, PEER_LINES),
        gap(
            6,
            BotThreadReadQuestion,
            Phone,
            None,
            Core,
            "The phone's bots frame carries the asks and no resting list (hide-core/src/agent_state/tally/phone/bots.rs).",
        ),
        gap(
            9,
            BotThreadUnreadReply,
            Phone,
            None,
            Core,
            "The phone's bots frame carries the asks and no list to read; mission-135 brings the phone onto the desktop's list (hide-core/src/agent_state/tally/phone/bots.rs).",
        ),
        gap(
            7,
            AutomationPausedByOperator,
            Phone,
            NEEDS_YOU,
            Screen,
            PHONE_PAUSE,
        ),
        gap(
            7,
            AutomationPausedByOperator,
            PhoneTab,
            COUNTED,
            Screen,
            PHONE_PAUSE,
        ),
        gap(
            7,
            AutomationPausedByOperator,
            AppBadge,
            COUNTED,
            Screen,
            PHONE_PAUSE,
        ),
        gap(
            8,
            AutomationPastPhoneFrame,
            PhoneTab,
            None,
            Screen,
            "The phone's tab counts the lines its frame sent and not the ones it left out (web/src/mobile/store.ts useOwnLines).",
        ),
    ]
};

/// The gap on `kind` and `surface`, if one is known.
pub fn known_gap(kind: NoticeKind, surface: Surface) -> Option<&'static Gap> {
    KNOWN_GAPS
        .iter()
        .find(|gap| gap.kind == kind && gap.surface == surface)
}

/// What `contracts/notice-surfaces.json` must say.
pub fn contract() -> Value {
    let cell = |place: Option<Place>| place.map_or(Value::Null, |place| json!(place));
    json!({
        "surfaces": Surface::ALL
            .iter()
            .map(|surface| json!({ "surface": surface, "says": surface.says() }))
            .collect::<Vec<_>>(),
        "kinds": NoticeKind::ALL
            .iter()
            .map(|kind| {
                let row = row(*kind);
                let mut cells = serde_json::Map::new();
                for surface in Surface::ALL {
                    cells.insert(surface.wire().to_owned(), cell(row.on(*surface)));
                }
                json!({ "kind": kind, "says": kind.says(), "shows": cells })
            })
            .collect::<Vec<_>>(),
        "known_gaps": KNOWN_GAPS
            .iter()
            .map(|gap| json!({
                "number": gap.number,
                "kind": gap.kind,
                "surface": gap.surface,
                "today": cell(gap.today),
                "decider": gap.decider.wire(),
                "reason": gap.reason,
            }))
            .collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = include_str!("../../../contracts/notice-surfaces.json");

    #[test]
    fn the_committed_contract_is_what_the_table_says() {
        let committed: Value =
            serde_json::from_str(FILE).expect("contracts/notice-surfaces.json is JSON");
        assert_eq!(
            committed,
            contract(),
            "contracts/notice-surfaces.json differs from the table; write it again as contracts/README.md, Notice surfaces, says"
        );
    }

    /// The gaps of the notice map of 2026-12-05, each with what it shows
    /// today. A gap that closes is struck from `KNOWN_GAPS` and from here in
    /// the same change; a gap here and not there, one there and not here, or
    /// one whose value moved fails.
    const PINNED: &[(u8, NoticeKind, Surface, Option<Place>)] = {
        use NoticeKind::*;
        use Surface::*;
        &[
            (2, FinishedMissionAsk, PhoneMissions, None),
            (3, PutAwayMissionAsk, PhoneMissions, NEEDS_YOU),
            (4, PeerOwnLine, Sidebar, None),
            (4, PeerOwnLine, Tasks, None),
            (4, PeerOwnLine, DeviceTile, None),
            (6, BotThreadReadQuestion, Phone, None),
            (9, BotThreadUnreadReply, Phone, None),
            (7, AutomationPausedByOperator, Phone, NEEDS_YOU),
            (7, AutomationPausedByOperator, PhoneTab, COUNTED),
            (7, AutomationPausedByOperator, AppBadge, COUNTED),
            (8, AutomationPastPhoneFrame, PhoneTab, None),
        ]
    };

    #[test]
    fn the_known_gaps_only_shrink() {
        let known: Vec<_> = KNOWN_GAPS
            .iter()
            .map(|gap| (gap.number, gap.kind, gap.surface, gap.today))
            .collect();
        for gap in &known {
            assert!(
                PINNED.contains(gap),
                "{gap:?} is a new gap: give {} its row on {} instead",
                gap.1.wire(),
                gap.2.wire()
            );
        }
        for gap in PINNED {
            assert!(
                known.contains(gap),
                "{gap:?} was struck from KNOWN_GAPS: strike it here too"
            );
        }
    }

    #[test]
    fn a_gap_differs_from_its_row_and_stands_once() {
        for (at, gap) in KNOWN_GAPS.iter().enumerate() {
            assert_ne!(
                row(gap.kind).on(gap.surface),
                gap.today,
                "{gap:?} shows what its row says: strike it"
            );
            assert_eq!(
                known_gap(gap.kind, gap.surface),
                Some(&KNOWN_GAPS[at]),
                "{gap:?} is listed twice"
            );
        }
    }
}
