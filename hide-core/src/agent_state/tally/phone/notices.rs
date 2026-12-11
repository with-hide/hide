//! What a phone reads of the one notice list (`agent_state::notices`,
//! mission-135 phone): the core's items on the machines the phone lists,
//! each kind only where the notice table says the phone shows it, and the
//! number its 알림 tab and its icon show, counted here from the whole list so
//! no phone counts again. A pane's item is its row in the `agents` frame, so
//! only the items with no row of their own travel: a mission, an automation
//! or a Hide Bot thread, the words each draws coming from its own frame.

use serde::Serialize;

use super::{LIST_BUDGET, Projection, wire_len};
use crate::agent_state::AgentGroup;
use crate::agent_state::notice_table::{self, Surface};
use crate::agent_state::notices::{Notice, NoticePlace, Notices};

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct PhoneNotices {
    /// The items in the core's order, past the frame's budget cut from the
    /// end and counted in `omitted`.
    pub items: Vec<Notice>,
    pub omitted: usize,
    /// 내 차례's whole count on the machines the phone lists: what the 알림
    /// tab and the icon show, those past the budget and the panes included.
    pub needs_you: usize,
}

impl PhoneNotices {
    pub fn project(notices: &Notices, agents: &Projection) -> Self {
        let listed = |notice: &Notice| {
            agents
                .devices
                .iter()
                .any(|device| device.connected && device.device_id == notice.place.device())
        };
        let shows = |notice: &Notice, surface| notice_table::row(notice.kind).on(surface).is_some();
        let mut needs_you = 0;
        let mut items = Vec::new();
        for notice in notices.items.iter().filter(|notice| listed(notice)) {
            if notice.group == AgentGroup::NeedsYou && shows(notice, Surface::PhoneTab) {
                needs_you += 1;
            }
            let own = !matches!(notice.place, NoticePlace::Pane { .. });
            if own && (shows(notice, Surface::Phone) || shows(notice, Surface::PhoneMissions)) {
                items.push(notice.clone());
            }
        }
        let omitted = fit(&mut items, LIST_BUDGET);
        Self {
            items,
            omitted,
            needs_you,
        }
    }
}

/// Keeps the first items within `budget` bytes of JSON and answers how many
/// it dropped from the end.
fn fit(items: &mut Vec<Notice>, budget: usize) -> usize {
    let mut total = 0;
    let kept = items
        .iter()
        .take_while(|item| {
            total += wire_len(item) + 1;
            total <= budget
        })
        .count();
    let dropped = items.len() - kept;
    items.truncate(kept);
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_state::notice_table::NoticeKind;
    use crate::agent_state::notices::Alerts;

    fn notice(kind: NoticeKind, place: NoticePlace, group: AgentGroup) -> Notice {
        Notice {
            kind,
            place,
            group,
            alerts: Alerts::of(kind),
        }
    }

    fn mission(device: &str, id: &str) -> Notice {
        let place = NoticePlace::Mission {
            device: device.into(),
            id: id.into(),
        };
        notice(NoticeKind::MissionAsk, place, AgentGroup::NeedsYou)
    }

    fn agents(devices: &[(&str, bool)]) -> Projection {
        Projection {
            devices: devices
                .iter()
                .map(|(id, connected)| super::super::PhoneDevice {
                    device_id: (*id).into(),
                    label: None,
                    local: false,
                    connected: *connected,
                    needs_you: 0,
                    working: 0,
                    link: None,
                })
                .collect(),
            ..Projection::default()
        }
    }

    /// The phone's list holds what the table shows a phone, on the machines
    /// it lists, and counts 내 차례 as its tab does: a pane's turn counted
    /// but carried by its row, a connection request neither.
    #[test]
    fn the_phone_reads_the_items_the_table_shows_it_and_counts_its_tab_from_the_whole_list() {
        let pane = NoticePlace::Pane {
            device: "mac".into(),
            pane_id: "w1:p1".into(),
        };
        let request = NoticePlace::Request {
            device: "mac".into(),
            id: "r1".into(),
        };
        let resting = NoticePlace::Bot {
            device: "mac".into(),
            bot: Some("hide".into()),
            thread: 4,
        };
        let list = Notices {
            items: vec![
                notice(NoticeKind::AgentTurn, pane, AgentGroup::NeedsYou),
                mission("mac", "m1"),
                notice(NoticeKind::ConnectionRequest, request, AgentGroup::NeedsYou),
                notice(
                    NoticeKind::BotThreadReadQuestion,
                    resting.clone(),
                    AgentGroup::Seen,
                ),
                notice(NoticeKind::BotThreadWorking, resting, AgentGroup::Working),
                mission("ssh", "m2"),
                mission("gone", "m3"),
            ],
            tiles: Vec::new(),
        };
        let phone = PhoneNotices::project(
            &list,
            &agents(&[("mac", true), ("ssh", true), ("gone", false)]),
        );
        let kinds: Vec<_> = phone.items.iter().map(|item| item.kind).collect();
        assert_eq!(
            kinds,
            [
                NoticeKind::MissionAsk,
                NoticeKind::BotThreadReadQuestion,
                NoticeKind::BotThreadWorking,
                NoticeKind::MissionAsk
            ]
        );
        assert_eq!(phone.needs_you, 3, "the pane's turn and two missions");
        assert_eq!(phone.omitted, 0);
    }

    /// Past the frame's budget the list keeps its first items and says how
    /// many it left out, while the tab still counts every one.
    #[test]
    fn a_list_past_the_budget_keeps_its_first_items_and_the_whole_count() {
        let long = "가".repeat(LIST_BUDGET / 600);
        let items: Vec<Notice> = (0..400)
            .map(|at| mission("mac", &format!("{long}{at}")))
            .collect();
        let phone = PhoneNotices::project(
            &Notices {
                items: items.clone(),
                tiles: Vec::new(),
            },
            &agents(&[("mac", true)]),
        );
        assert!(phone.omitted > 0);
        assert_eq!(phone.items.len() + phone.omitted, 400);
        assert_eq!(phone.items[..], items[..phone.items.len()]);
        assert_eq!(phone.needs_you, 400);
        assert!(wire_len(&phone) <= LIST_BUDGET + 64);
    }
}
