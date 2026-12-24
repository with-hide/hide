//! The one notice list (mission-135, operator decision 2026-12-05: "every
//! surface the same as the desktop", one list the core builds and every
//! surface only draws): each item the operator is shown, what it is
//! ([`NoticeKind`]), the place it belongs to ([`NoticePlace`]), the group it
//! stands in and how it alerts ([`Alerts`], read off its row of the notice
//! table), with what each device's tile on the rail counts ([`Tile`]).
//!
//! It is built from the lists the core already keeps, never from the raw
//! stores again: each device scope's rows by group and its own lines
//! (`mission_asks`, `automation_asks`, ...), the Hide Bot threads section's
//! resting lines and row states, the automations section's newest run, the
//! paired machines' told lists (`navigator.peer_work`). A screen reads where
//! an item stands from here and its words from the section that holds them,
//! a paired machine's line its words from that machine's told list.

#[cfg(test)]
use schemars::JsonSchema;
use std::sync::Arc;

use serde::Serialize;

use super::notice_table::{self, NoticeKind};
use super::{AgentGroup, RowMark};
use crate::automations::{AutomationSnapshot, AutomationsSnapshot, RecordSnapshot, Schedule};
use crate::model::{DeskThreadRow, DeskThreadState, DeskThreadsSection, Snapshot};

/// The list and each device's tile, published as `navigator.notices`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct Notices {
    /// Device by device in the navigator's order; inside a device its agent
    /// rows by group, then its own lines in the scope's order, then what
    /// rests and what works.
    pub items: Vec<Notice>,
    /// What each device's tile counts, one per device in the navigator's
    /// order.
    pub tiles: Vec<Tile>,
}

/// One item the operator is shown.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "ListNotice"))]
pub struct Notice {
    pub kind: NoticeKind,
    pub place: NoticePlace,
    pub group: AgentGroup,
    pub alerts: Alerts,
}

/// The pane, mission, automation or thread on its device, or a
/// line a paired machine told of its own, on that machine.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "NoticePlace"))]
pub enum NoticePlace {
    Pane {
        device: String,
        pane_id: String,
    },
    Mission {
        device: String,
        id: String,
    },
    /// `run` is the run a resting line names.
    Automation {
        device: String,
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        run: Option<u64>,
    },
    /// `bot` is the bot whose room the thread is in, absent for a thread
    /// the section names by number alone (a read thread past its rows).
    Bot {
        device: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
        thread: u64,
    },
    /// A paired machine's own mission, automation or Hide Bot line, by its
    /// kind (`line`) and id there, as it told them (`peer_work::WorkLine`):
    /// none of this core's, so no mission, automation or thread here is it.
    PeerLine {
        device: String,
        line: String,
        id: String,
    },
    /// An update this computer asked of the paired machine `peer` that did
    /// not happen, on the core's machine, whose Help asks again.
    PeerUpdate {
        device: String,
        peer: String,
    },
}

impl NoticePlace {
    pub fn device(&self) -> &str {
        match self {
            Self::Pane { device, .. }
            | Self::Mission { device, .. }
            | Self::Automation { device, .. }
            | Self::Bot { device, .. }
            | Self::PeerLine { device, .. }
            | Self::PeerUpdate { device, .. } => device,
        }
    }

    /// Whose the item's work is, seen from the core on `here`: a paired
    /// machine's line is that machine's own, and everything else this core
    /// lists is its own, on the device it stands on.
    pub fn whose(&self, here: &str) -> crate::whose_work::Whose {
        let owner = match self {
            Self::PeerLine { device, .. } => device.as_str(),
            _ => here,
        };
        crate::whose_work::judge(here, owner, self.device())
    }
}

/// How an item alerts, as its kind's row of the notice table says: a dot or
/// mark on its own place (its row, a mission's chip, a bot's tile or group
/// head), a count on its device's tile, and a notice that rings.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "NoticeAlerts"))]
pub struct Alerts {
    pub dot: bool,
    pub count: bool,
    pub push: bool,
}

impl Alerts {
    pub fn of(kind: NoticeKind) -> Self {
        let row = notice_table::row(kind);
        Self {
            dot: row.row_mark.is_some() || row.bot_tile.is_some(),
            count: row.device_tile.is_some(),
            push: row.push.is_some(),
        }
    }
}

/// What a device's tile on the rail counts: its Needs You number and the
/// unseen Done its dot says.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "NoticeTile"))]
pub struct Tile {
    pub device: String,
    pub needs_you: usize,
    pub done: usize,
}

/// The missions Hide Bot's threads call the operator for, each with its
/// device: every mission a calling thread's line says asks
/// (`DeskThreadAsk::missions`, which no row cap drops and which the
/// missions' own lines read too), in the section's order.
fn called_missions(snapshot: &Snapshot) -> impl Iterator<Item = (&str, &str)> {
    snapshot
        .desk_threads
        .as_deref()
        .into_iter()
        .flat_map(|section| &section.asks)
        .flat_map(|ask| &ask.missions)
        .filter_map(|id| {
            let mission = snapshot.missions.items.iter().find(|one| one.id == *id)?;
            Some((mission.device_id.as_str(), id.as_str()))
        })
}

fn item(kind: NoticeKind, place: NoticePlace, group: AgentGroup) -> Notice {
    Notice {
        kind,
        place,
        group,
        alerts: Alerts::of(kind),
    }
}

/// The items read off a section, kept while the section is the same `Arc`,
/// so a publish whose section did not move reads it no more.
#[derive(Debug, Default)]
struct Read<S> {
    from: Option<Arc<S>>,
    items: Vec<Notice>,
}

impl<S> Read<S> {
    fn of(&mut self, section: Option<&Arc<S>>, read: impl FnOnce(&S) -> Vec<Notice>) -> &[Notice] {
        let same = match (&self.from, section) {
            (Some(before), Some(now)) => Arc::ptr_eq(before, now),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.items = section.map_or_else(Vec::new, |s| read(s));
            self.from = section.cloned();
        }
        &self.items
    }
}

/// What the list read off the automations and Hide Bot threads sections
/// last time, by their identity.
#[derive(Debug, Default)]
pub(crate) struct Memo {
    rests: Read<AutomationsSnapshot>,
    threads: Read<DeskThreadsSection>,
}

impl Memo {
    /// Lays the list on `snapshot.navigator.notices`; true when it moved.
    /// Run after every list it reads was laid: the scopes, the missions,
    /// the automations and Hide Bot's sections.
    pub(crate) fn publish(&mut self, snapshot: &mut Snapshot) -> bool {
        let next = self.compose(snapshot);
        if snapshot.navigator.notices == next {
            return false;
        }
        snapshot.navigator.notices = next;
        true
    }

    pub(crate) fn compose(&mut self, snapshot: &Snapshot) -> Notices {
        let devices = &snapshot.navigator.devices;
        // The core's own machine, which runs its automations and Hide Bot.
        let here = devices
            .iter()
            .find(|device| device.kind != "remote")
            .map(|device| device.id.clone());
        let automations = snapshot.automations.as_deref();
        let bot_of = |id: &str| {
            automations
                .and_then(|section| section.items.iter().find(|one| one.id == id))
                .is_some_and(|one| one.bot.is_some())
        };
        let finished = |id: &str| {
            snapshot
                .missions
                .items
                .iter()
                .find(|mission| mission.id == id)
                .is_some_and(|mission| !mission.status.open())
        };
        let mut items = Vec::new();
        for device in devices {
            let id = &device.id;
            let scope = &device.agent_scope;
            let pane = |pane_id: &str| NoticePlace::Pane {
                device: id.clone(),
                pane_id: pane_id.to_owned(),
            };
            // Every row in 내 차례 and 읽을 것 as the sidebar lists it and the
            // app's number counts it (`raised`): a task the operator put away
            // (해결) asks nothing whatever its row still says, so it is not
            // there, as it is not in the 태스크 list's 내 차례.
            for raised in &scope.raised {
                let (kind, group) = match raised.group {
                    AgentGroup::NeedsYou if Some(id) == here.as_ref() => {
                        (NoticeKind::AgentTurn, AgentGroup::NeedsYou)
                    }
                    AgentGroup::NeedsYou => (NoticeKind::DeviceAgentTurn, AgentGroup::NeedsYou),
                    AgentGroup::Done => (NoticeKind::AgentDone, AgentGroup::Done),
                    AgentGroup::Working | AgentGroup::Seen => continue,
                };
                items.extend(
                    raised
                        .shown
                        .iter()
                        .chain(&raised.more)
                        .map(|row| item(kind, pane(&row.pane_id), group)),
                );
            }
            let groups = scope.own_groups;
            items.extend(scope.mission_asks.iter().map(|mission| {
                let kind = if finished(mission) {
                    NoticeKind::FinishedMissionAsk
                } else {
                    NoticeKind::MissionAsk
                };
                let place = NoticePlace::Mission {
                    device: id.clone(),
                    id: mission.clone(),
                };
                item(kind, place, groups.mission_asks)
            }));
            // A mission a Hide Bot thread calls for (with-hide/hide#3802):
            // its thread's line calls; this item keeps it in the Missions
            // list's and the phone's 미션 tab's 내 차례, counted nowhere.
            if Some(id) == here.as_ref() {
                items.extend(called_missions(snapshot).map(|(device, mission)| {
                    let place = NoticePlace::Mission {
                        device: device.to_owned(),
                        id: mission.to_owned(),
                    };
                    item(NoticeKind::ThreadMissionAsk, place, AgentGroup::NeedsYou)
                }));
            }
            let automation = |automation: &String| NoticePlace::Automation {
                device: id.clone(),
                id: automation.clone(),
                run: None,
            };
            items.extend(scope.automation_asks.iter().map(|one| {
                let kind = if bot_of(one) {
                    NoticeKind::BotAutomationPaused
                } else {
                    NoticeKind::AutomationPaused
                };
                item(kind, automation(one), groups.automation_asks)
            }));
            items.extend(scope.automation_looks.iter().map(|one| {
                let kind = if bot_of(one) {
                    NoticeKind::BotAutomationNoPost
                } else {
                    NoticeKind::AutomationLook
                };
                item(kind, automation(one), groups.automation_looks)
            }));
            let threads = snapshot.desk_threads.as_deref();
            let thread = |number: u64| NoticePlace::Bot {
                device: id.clone(),
                bot: threads.and_then(|section| thread_bot(section, number)),
                thread: number,
            };
            // Hide's own question for using the screen is a kind of its own,
            // which the desktop's screen mini shows too (mission-156 takeover).
            let screen_ask = |number: u64| {
                threads.is_some_and(|section| {
                    section
                        .asks
                        .iter()
                        .any(|ask| ask.thread == number && ask.screen.is_some())
                })
            };
            items.extend(scope.desk_asks.iter().map(|&number| {
                let kind = if screen_ask(number) {
                    NoticeKind::BotThreadScreenAsks
                } else {
                    NoticeKind::BotThreadAsks
                };
                item(kind, thread(number), groups.desk_asks)
            }));
            items.extend(scope.desk_reads.iter().map(|&number| {
                item(
                    NoticeKind::BotThreadUnreadReply,
                    thread(number),
                    groups.desk_reads,
                )
            }));
            items.extend(scope.peer_updates.iter().map(|line| {
                let place = NoticePlace::PeerUpdate {
                    device: id.clone(),
                    peer: line.device_id.clone(),
                };
                item(NoticeKind::PeerUpdateFailed, place, groups.peer_updates)
            }));
            // A paired machine's own lines, as it told them (mission-135
            // peer), each in the group it told it in: its agent rows stand in
            // its told rows, which the sidebar draws beside these.
            if let Some(told) = told_of(snapshot, device) {
                for (kind, group, lines) in [
                    (NoticeKind::PeerOwnLine, AgentGroup::NeedsYou, &told.lines),
                    (NoticeKind::PeerDoneLine, AgentGroup::Done, &told.done_lines),
                ] {
                    items.extend(lines.iter().map(|line| {
                        let place = NoticePlace::PeerLine {
                            device: id.clone(),
                            line: line.kind.clone(),
                            id: line.id.clone(),
                        };
                        item(kind, place, group)
                    }));
                }
            }
            if Some(id) == here.as_ref() {
                items.extend_from_slice(self.rests.of(snapshot.automations.as_ref(), |section| {
                    automation_rests(section, id)
                }));
                // While Hide Bot is off the section rests no ask
                // (`desk_threads_call`), and no thread works for the
                // operator: the sessions it started are theirs again, on
                // their own rows (`Runtime::bot_work_kept`), so the thread's
                // row would stand for them twice.
                let on = snapshot
                    .desk
                    .as_deref()
                    .is_some_and(|desk| desk.settings.enabled);
                items.extend(
                    self.threads
                        .of(snapshot.desk_threads.as_ref(), |section| {
                            thread_items(section, id)
                        })
                        .iter()
                        .filter(|item| on || item.kind != NoticeKind::BotThreadWorking)
                        .cloned(),
                );
            }
        }
        let tiles = devices
            .iter()
            .map(|device| tile(snapshot, &items, &device.id, here.as_deref()))
            .collect();
        Notices { items, tiles }
    }
}

/// Every row of the section a notice can stand for: the threads, and each
/// bot's lasting conversation, the bot's own work (operator 2026-12-18).
pub(crate) fn thread_rows(section: &DeskThreadsSection) -> impl Iterator<Item = &DeskThreadRow> {
    section
        .rows
        .iter()
        .chain(&section.live_rows)
        .chain(&section.sources)
        .chain(
            section
                .bots
                .iter()
                .filter_map(|bot| bot.conversation.as_ref()),
        )
}

/// The bot whose room thread `number` is in, as its row or its line names it.
fn thread_bot(section: &DeskThreadsSection, number: u64) -> Option<String> {
    thread_rows(section)
        .find(|row| row.number == number)
        .map(|row| row.bot.clone())
        .or_else(|| {
            section
                .asks
                .iter()
                .chain(&section.resting)
                .find(|ask| ask.thread == number)
                .map(|ask| ask.bot.clone())
        })
}

/// Each automation's last run the operator looked at after it came to
/// Needs You or 읽을 것, resting in the 태스크 list's 쉬는 중: its newest
/// finished run that is seen and that came there, a once automation's by
/// its end and another's by what its agent opened (`has_results`, B15). A
/// newer one looked at takes its place. A run told in a bot (its post is a
/// thread, PRD bot-automation D-18) takes the older runs' place too and
/// rests nothing.
fn automation_rests(section: &AutomationsSnapshot, device: &str) -> Vec<Notice> {
    section
        .items
        .iter()
        .filter_map(|automation| {
            let run = rested_run(automation)?;
            let place = NoticePlace::Automation {
                device: device.to_owned(),
                id: automation.id.clone(),
                run: Some(run),
            };
            Some(item(NoticeKind::AutomationRest, place, AgentGroup::Seen))
        })
        .collect()
}

fn rested_run(automation: &AutomationSnapshot) -> Option<u64> {
    let once = matches!(automation.schedule, Schedule::Once { .. });
    let run = automation.records.iter().find_map(|record| match record {
        RecordSnapshot::Run(run)
            if run.thread.is_some()
                || (run.seen && run.ended_at_unix_ms.is_some() && (once || run.has_results)) =>
        {
            Some(run)
        }
        _ => None,
    })?;
    run.thread.is_none().then_some(run.number)
}

/// A Hide Bot thread's lines that are not its scope's: the read question it
/// rests on in the 태스크 list's 쉬는 중, and its work in progress, which its
/// bot's tile and its row mark draw.
fn thread_items(section: &DeskThreadsSection, device: &str) -> Vec<Notice> {
    let place = |bot: &str, thread: u64| NoticePlace::Bot {
        device: device.to_owned(),
        bot: Some(bot.to_owned()),
        thread,
    };
    let resting = section.resting.iter().map(|ask| {
        item(
            NoticeKind::BotThreadReadQuestion,
            place(&ask.bot, ask.thread),
            AgentGroup::Seen,
        )
    });
    // A thread works while it thinks or a session it started works (the
    // second its reply bar draws as the still dot of a parent waiting on its
    // child); a wait for a seat is not work, and a finished reply not read
    // over a session's work stands to read instead, as a session's turn
    // over its children does (`thread_mark`, with-hide/hide#3821). One item
    // is the bot tile's working dot and the thread's one row in 작업 중, so
    // the two come and go together; the bot's lasting conversation is one
    // such row, the bot's own.
    let working = thread_rows(section)
        .filter(|row| {
            matches!(
                row.state,
                DeskThreadState::Thinking | DeskThreadState::Working
            ) && !matches!(row.mark, RowMark::Done | RowMark::Unread)
        })
        .map(|row| {
            item(
                NoticeKind::BotThreadWorking,
                place(&row.bot, row.number),
                AgentGroup::Working,
            )
        });
    resting.chain(working).collect()
}

/// What the paired machine `device` told of its own work, while it is
/// connected and tells.
fn told_of<'a>(
    snapshot: &'a Snapshot,
    device: &crate::model::DeviceSnapshot,
) -> Option<&'a crate::peer_work::Told> {
    let key = device.peer_key.as_deref()?;
    snapshot
        .navigator
        .peer_work
        .iter()
        .find(|work| work.key == key)
        .map(|work| &work.told)
}

/// What `device`'s tile counts (PRD device-connect-iroh D-50, D-55): a
/// paired machine's tile is that machine's own screen and counts what it
/// told of its own work, its agent rows and its own lines, by its counts,
/// which go past the rows it lists; this computer's tile counts its own
/// items and those of its work on each connected paired machine; any other
/// device's tile its own items.
fn tile(snapshot: &Snapshot, items: &[Notice], device: &str, here: Option<&str>) -> Tile {
    let navigator = &snapshot.navigator;
    let paired = navigator.devices.iter().find(|one| one.id == device);
    if let Some(paired) = paired.filter(|one| one.peer_key.is_some()) {
        let told = told_of(snapshot, paired);
        return Tile {
            device: device.to_owned(),
            needs_you: told.map_or(0, |told| {
                told.needs_you as usize + told.lines_needs_you as usize
            }),
            done: told.map_or(0, |told| told.done as usize + told.lines_done as usize),
        };
    }
    let connected = |id: &str| {
        snapshot
            .status
            .remote
            .iter()
            .any(|remote| remote.target_id == id && remote.state == "connected")
    };
    let counted = |id: &str| {
        id == device
            || (Some(device) == here
                && navigator
                    .devices
                    .iter()
                    .any(|one| one.id == id && one.peer_key.is_some())
                && connected(id))
    };
    let mut tile = Tile {
        device: device.to_owned(),
        ..Tile::default()
    };
    for notice in items {
        // A paired machine's own line is that machine's tile's, never this
        // computer's work there.
        if !notice.alerts.count
            || matches!(notice.place, NoticePlace::PeerLine { .. })
            || !counted(notice.place.device())
        {
            continue;
        }
        match notice.group {
            AgentGroup::NeedsYou => tile.needs_you += 1,
            AgentGroup::Done => tile.done += 1,
            AgentGroup::Working | AgentGroup::Seen => {}
        }
    }
    tile
}
