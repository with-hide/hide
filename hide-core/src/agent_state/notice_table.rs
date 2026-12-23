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
        ThreadMissionAsk = "thread_mission_ask", "A Hide Bot thread conducts a mission that asks the operator";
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
        BotThreadScreenAsks = "bot_thread_screen_asks", "Hide asks, in a Hide Bot thread, to use the screen for a step of its agent";
        BotThreadUnreadReply = "bot_thread_unread_reply", "A Hide Bot thread's finished reply not read yet";
        BotThreadReadQuestion = "bot_thread_read_question", "A Hide Bot thread's question the operator read, not answered";
        BotThreadWorking = "bot_thread_working", "A Hide Bot thread at work";
        BotThreadAsksWhileOff = "bot_thread_asks_while_off", "A Hide Bot thread that asks, with Hide Bot turned off";
        BotThreadReadWhileOff = "bot_thread_read_while_off", "A Hide Bot thread's read question, with Hide Bot turned off";
        PeerAgentTurn = "peer_agent_turn", "A paired machine's agent session waits on the operator";
        PeerOwnLine = "peer_own_line", "A paired machine's mission, automation or Hide Bot line in its 내 차례";
        PeerDoneLine = "peer_done_line", "A paired machine's Hide Bot reply or ended automation run in its 읽을 것";
        PeerUpdateFailed = "peer_update_failed", "An update this computer asked of a paired machine that did not happen";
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
        PhoneTab = "phone_tab", "The number on the phone's 알림 tab and its app icon";
        Push = "push", "A notice: the desktop's, another computer's or the phone's";
        AppBadge = "app_badge", "The number on the desktop app's icon";
        DeviceTile = "device_tile", "The machine's tile on the device rail: its number or done dot";
        OtherMachine = "other_machine", "The 내 차례 and 읽을 것, and this machine's tile, of a computer that may open this one: what this machine tells it of its own work";
        ScreenMini = "screen_mini", "The desktop's screen mini over other apps: only Hide's own question for using the screen, stepping aside while Hide & Peek's small window shows that question's conversation";
        DeskHide = "desk_hide", "Hide & Peek's desk Hide, its pose and the bubble over it: Hide's question for using the screen, and the Hide & Peek conversations' own question, work and answer not read";
        PeekTray = "peek_tray", "Hide & Peek's face in the menu bar or tray: its dot and status line, which follow the desk Hide's pose";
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
    pub other_machine: Option<Place>,
    pub screen_mini: Option<Place>,
    pub desk_hide: Option<Place>,
    pub peek_tray: Option<Place>,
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
            Surface::OtherMachine => self.other_machine,
            Surface::ScreenMini => self.screen_mini,
            Surface::DeskHide => self.desk_hide,
            Surface::PeekTray => self.peek_tray,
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
            other_machine: NEEDS_YOU,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: DONE,
            device_tile: DONE,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: NEEDS_YOU,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: NEEDS_YOU,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
        },
        // Its question calls once, as its thread's line (BotThreadAsks),
        // never as the mission's own line as well (with-hide/hide#3802,
        // operator decision 2026-12-09); the Missions list, the mission's
        // mark and the phone's 미션 tab still stand it in 내 차례, where it
        // is answered.
        ThreadMissionAsk => Row {
            sidebar: None,
            tasks: None,
            row_mark: NEEDS_YOU,
            bot_tile: None,
            automation_count: None,
            missions: NEEDS_YOU,
            phone_missions: NEEDS_YOU,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: None,
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: NEEDS_YOU,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: DONE,
            device_tile: DONE,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: NEEDS_YOU,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
        },
        // A bot automation's results are the bot's: each run wakes its one
        // thread (ADR 0070), whose reply is no line to read; what a run
        // found reaches the operator as the main bot's reply (round-3
        // decision 21), never as an automation's.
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: DONE,
            device_tile: DONE,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: NEEDS_YOU,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
        },
        // Hide's own question for using the screen stands where the
        // thread's question does, and in the desktop's screen mini too
        // (mission-156 takeover); read, it never rests as a read question
        // does, but stays a turn until answered: its agent waits on it,
        // stopped, and it is a permission no screen may miss (verify O-V5).
        // The desk Hide and the tray take it from the thread's question
        // (any thread's, the screen being one), and the small window too
        // while it shows that thread, the mini then stepping aside.
        BotThreadScreenAsks => Row {
            screen_mini: NEEDS_YOU,
            ..row(BotThreadAsks)
        },
        // The desk Hide and the tray show a thread's own question, work and
        // unread reply only for Hide & Peek's conversations (`hotkeyActivity`),
        // every one of the default bot's, the one shown or not, and Hide's
        // `보기` opens the one that asks or answered (`AskActivity.about`).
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
            other_machine: NEEDS_YOU,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: NEEDS_YOU,
            peek_tray: NEEDS_YOU,
        },
        // A thread is a session whose parent is its bot: its finished reply
        // not read stands where a session's finished turn does (mission-132
        // bot-reads, operator decision 2026-12-05), a bot automation's
        // posted run among them. A successful mission wake while the mission
        // runs stays read unless the operator explicitly marks it unread.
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
            other_machine: DONE,
            device_tile: DONE,
            screen_mini: None,
            desk_hide: DONE,
            peek_tray: DONE,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
        },
        // A thread at work stands in the 태스크 list's 작업 중 and the
        // phone's as its own row, for itself and every session it started,
        // which have no row of their own (operator decision 2026-12-11);
        // the 프로젝트 list has no 작업 중 and draws it as its thread tab.
        BotThreadWorking => Row {
            sidebar: None,
            tasks: WORKING,
            row_mark: WORKING,
            bot_tile: WORKING,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: WORKING,
            phone_tab: None,
            push: None,
            app_badge: None,
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: WORKING,
            peek_tray: WORKING,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: None,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
        },
        // Only this computer's Help on that machine's screen asks again,
        // so it rings nothing and no phone shows it (with-hide/hide#3786).
        PeerUpdateFailed => Row {
            sidebar: NEEDS_YOU,
            tasks: NEEDS_YOU,
            row_mark: None,
            bot_tile: None,
            automation_count: None,
            missions: None,
            phone_missions: None,
            phone: None,
            phone_tab: None,
            push: None,
            app_badge: COUNTED,
            other_machine: None,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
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
            other_machine: None,
            device_tile: NEEDS_YOU,
            screen_mini: None,
            desk_hide: None,
            peek_tray: None,
        },
        // A result to read rings nowhere, on its own machine or here.
        PeerDoneLine => Row {
            sidebar: DONE,
            tasks: DONE,
            push: None,
            device_tile: DONE,
            ..row(PeerOwnLine)
        },
    }
}

/// The kinds a machine's own tile counts that it does not tell the machines
/// that may open it, each with why. Every other counted kind is told
/// (`Row::other_machine`), and a test holds the two together, so a kind added
/// later is told or says here why not.
pub const KEPT_HERE: &[(NoticeKind, &str)] = &[
    (
        NoticeKind::DeviceAgentTurn,
        "this core's work on another machine, which whose_work keeps here",
    ),
    (
        NoticeKind::PeerAgentTurn,
        "another machine's own work: nothing told is told on",
    ),
    (
        NoticeKind::PeerOwnLine,
        "another machine's own work: nothing told is told on",
    ),
    (
        NoticeKind::PeerDoneLine,
        "another machine's own work: nothing told is told on",
    ),
    (
        NoticeKind::PeerUpdateFailed,
        "only the computer that asked for the update asks again, from its own Help",
    ),
];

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

/// The cells no surface keeps yet: none since mission-135 (the desktop
/// struck seven, the phone the rest but the paired machines' gap 4, and the
/// peer node gap 4). Never add one, but where the operator moves a row ahead
/// of a surface that does not read its list yet, or where a surface splits
/// and the part that does not read the list yet keeps the gap.
pub const KNOWN_GAPS: &[Gap] = &[];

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
                let mut entry = json!({ "kind": kind, "says": kind.says(), "shows": cells });
                if let Some((_, reason)) = KEPT_HERE.iter().find(|(kept, _)| kept == kind) {
                    entry["kept_here"] = json!(reason);
                }
                entry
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

    /// mission-181: what a machine counts on its own tile stands in the same
    /// group on a machine that opens it, or says why it stays; and nothing
    /// its tile does not count is told.
    #[test]
    fn a_kind_its_own_tile_counts_is_told_or_says_why_it_stays() {
        for &kind in NoticeKind::ALL {
            let row = row(kind);
            let kept: Vec<_> = KEPT_HERE.iter().filter(|(one, _)| *one == kind).collect();
            assert!(kept.len() <= 1, "{} is kept here twice", kind.wire());
            assert!(kept.is_empty() || row.device_tile.is_some());
            assert_eq!(
                row.other_machine,
                if kept.is_empty() {
                    row.device_tile
                } else {
                    None
                },
                "{}: its own tile counts it, so tell it in that group, or say in KEPT_HERE why it stays",
                kind.wire()
            );
        }
    }

    /// The gaps of the notice map of 2026-12-05, each with what it shows
    /// today. A gap that closes is struck from `KNOWN_GAPS` and from here in
    /// the same change; a gap here and not there, one there and not here, or
    /// one whose value moved fails.
    const PINNED: &[(u8, NoticeKind, Surface, Option<Place>)] = &[];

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
