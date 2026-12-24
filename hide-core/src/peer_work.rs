//! What a machine tells the machines that may open it about its own work,
//! and what this machine holds of what it was told (PRD device-connect-iroh
//! D-50, B49).
//!
//! A machine that may open another sees that machine's Needs You and Done
//! beside its own. The machine that answers for the work is the only source:
//! [`told`] reads this core's one notice list (`agent_state::notices`) and
//! decides nothing of its own. Which kinds go, and in which group, is the
//! notice table's (`notice_table::told`), and whose work may go
//! is `whose_work::crosses`; this file adds each item's words. hided sends it
//! on the connection, and the receiving hided hands it to its core as one
//! `peer_work` event per machine, replaced whole. What was received is never
//! sent on, rings nothing here (`whose_work::Whose::TheirsAway`) and goes
//! when the machine is no longer connected.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use hide_peer_protocol::told::{
    GROUPS, LINE_MISSIONS_BUDGET, MAX_DETAIL_CHARS, MAX_LINE_MISSION_BYTES, MAX_LINE_REPLY_BYTES,
    MAX_NAME_CHARS, MAX_ROW_LINE_BYTES, MAX_ROWS, Told, WorkLine, WorkRow, valid,
};

use crate::agent_state::notices::{Notice, NoticePlace, Notices, thread_rows};
use crate::agent_state::phone::{
    PhoneAgent, PhoneBotAskKind, PhoneBots, PhoneMissions, Projection, pathless, phone_run,
};
use crate::agent_state::push::{LineKind, OwnAsks, TurnRow, bot_row};
use crate::agent_state::{AgentGroup, notice_table};
use crate::automations::{AutomationsSnapshot, RecordSnapshot};
use crate::model::{
    DeskDeviceBot, DeskJobsSnapshot, DeskLostWork, DeskThreadPreview, DeskThreadRow,
    DeskThreadSource, DeskThreadsSection,
};
use crate::whose_work::crosses;

const MAX_ID_BYTES: usize = 256;

/// What this machine holds of one machine it opens.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct PeerWork {
    /// The machine's product device id, the id `peers` names it by.
    pub device_id: String,
    /// Its connection id.
    pub key: String,
    #[serde(flatten)]
    pub told: Told,
}

fn clipped(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// `value` written as a JSON object while it fits a row's line bytes.
fn small(value: Option<impl Serialize>) -> Option<serde_json::Value> {
    within(value, MAX_ROW_LINE_BYTES)
}

/// `value` written as a JSON object while it fits `most` bytes.
fn within(value: Option<impl Serialize>, most: usize) -> Option<serde_json::Value> {
    let value = serde_json::to_value(value?).ok()?;
    let fits = serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() <= most);
    (fits && value.is_object()).then_some(value)
}

/// The newest [`MAX_ROWS`] of `lines`, the newest on top as this machine's own
/// lists stand them; the counts say how many more there are.
fn newest(mut lines: Vec<WorkLine>) -> Vec<WorkLine> {
    lines.sort_by_key(|line| Reverse(line.changed_at_unix_ms));
    lines.truncate(MAX_ROWS);
    lines
}

fn row(agent: &PhoneAgent, group: &str) -> WorkRow {
    // The row's line and the facts the shared row rules word it with, as
    // this machine's phones receive them; a line past its bytes goes with
    // its turn, so the reader words the row as a build before them.
    let (line, turn) = match (small(agent.line.as_ref()), agent.turn.as_ref()) {
        (Some(line), None) => (Some(line), None),
        (Some(line), Some(turn)) => match small(Some(turn)) {
            Some(turn) => (Some(line), Some(turn)),
            None => (None, None),
        },
        (None, _) => (None, None),
    };
    WorkRow {
        id: agent.pane_id.clone(),
        group: group.to_owned(),
        title: clipped(&agent.title, MAX_NAME_CHARS),
        agent_kind: clipped(&agent.agent_kind, MAX_NAME_CHARS),
        place: agent
            .place
            .as_deref()
            .map(|place| clipped(place, MAX_NAME_CHARS)),
        mark: clipped(&agent.mark, MAX_NAME_CHARS),
        status_code: clipped(&agent.status_code, MAX_NAME_CHARS),
        detail: agent
            .detail
            .as_deref()
            .map(|detail| clipped(detail, MAX_DETAIL_CHARS)),
        read: agent.read,
        changed_at_unix_ms: agent.changed_at_unix_ms,
        request_since_unix_ms: agent.request_since_unix_ms,
        standing: agent.standing.clone(),
        line,
        turn,
        ask: small(agent.ask.as_ref()),
        wait: agent
            .wait
            .as_deref()
            .map(|wait| clipped(wait, MAX_NAME_CHARS)),
        wait_count: agent.wait_count,
        wait_subagents: agent.wait_subagents,
        background_left: agent.background_left,
        children_left: agent.children_left,
        subagents_left: agent.subagents_left,
        asks_behind: agent.asks_behind,
    }
}

/// This core's one notice list, and what holds the words of its items, as
/// one pass of the follower that reads the core laid them (hided's
/// `mobile::Mobile`): one value, so a list never goes with another moment's
/// words.
#[derive(Clone, Default)]
pub struct OwnWork {
    /// The device id of the machine this core runs on.
    pub here: String,
    pub notices: Arc<Notices>,
    pub agents: Arc<Projection>,
    /// Hide Bot's questions, and its bots by name.
    pub bots: Arc<PhoneBots>,
    /// Hide Bot's threads, whole: the phone's rows stop at its frame.
    pub threads: Option<Arc<DeskThreadsSection>>,
    /// The sessions Hide Bot started, by whose title a reply that only
    /// started one reads.
    pub jobs: Option<Arc<DeskJobsSnapshot>>,
    pub automations: Option<Arc<AutomationsSnapshot>>,
    pub asks: Arc<OwnAsks>,
    /// The missions as this machine's phones receive them, which a mission
    /// line carries for the reader to word what it asks.
    pub missions: Arc<PhoneMissions>,
}

impl OwnWork {
    /// Whether every part is the very one `other` holds: a pass that laid
    /// none of them again has nothing new to tell.
    pub fn same(&self, other: &Self) -> bool {
        fn held<T>(one: &Option<Arc<T>>, other: &Option<Arc<T>>) -> bool {
            match (one, other) {
                (Some(one), Some(other)) => Arc::ptr_eq(one, other),
                (one, other) => one.is_none() && other.is_none(),
            }
        }
        self.here == other.here
            && Arc::ptr_eq(&self.notices, &other.notices)
            && Arc::ptr_eq(&self.agents, &other.agents)
            && Arc::ptr_eq(&self.bots, &other.bots)
            && Arc::ptr_eq(&self.asks, &other.asks)
            && Arc::ptr_eq(&self.missions, &other.missions)
            && held(&self.threads, &other.threads)
            && held(&self.jobs, &other.jobs)
            && held(&self.automations, &other.automations)
    }
}

/// What this core tells the machines that may open it: every item of its
/// notice list the notice table tells them of, when its work may go there
/// (`whose_work::crosses`), counted in the group it stands in, and the top
/// [`MAX_ROWS`] of its rows and of each group's lines with their words, in the
/// order this machine's own lists stand them. An item whose words its section no
/// longer holds is counted alone, as its own machine's list draws none for it.
///
/// A mission line carries the project it works in and the mission as this
/// machine's phones receive it (`missions`), which the reader's screen words
/// with the rules its own mission rows use; a mission past
/// [`MAX_LINE_MISSION_BYTES`], or past [`LINE_MISSIONS_BUDGET`] with the ones
/// before it, or one the phones' frame left out, goes without.
pub fn told(work: &OwnWork) -> Told {
    let agents: HashMap<&str, &PhoneAgent> = work
        .agents
        .agents()
        .filter(|agent| agent.device_id == work.here)
        .map(|agent| (agent.pane_id.as_str(), agent))
        .collect();
    let mut told = Told::default();
    let (mut rows, mut seen) = (Vec::new(), HashSet::new());
    let (mut asking, mut read) = (Vec::new(), Vec::new());
    for item in &work.notices.items {
        let agent = match &item.place {
            NoticePlace::Pane { pane_id, .. } => agents.get(pane_id.as_str()).copied(),
            _ => None,
        };
        let tool = agent.is_some_and(|agent| agent.tool.is_some());
        if notice_table::told(item.kind).is_none() || !crosses(item.place.whose(&work.here), tool) {
            continue;
        }
        let done = item.group == AgentGroup::Done;
        let pane = matches!(item.place, NoticePlace::Pane { .. });
        *match (pane, done) {
            (true, false) => &mut told.needs_you,
            (true, true) => &mut told.done,
            (false, false) => &mut told.lines_needs_you,
            (false, true) => &mut told.lines_done,
        } += 1;
        if pane {
            rows.extend(
                agent
                    .filter(|agent| {
                        agent.pane_id.len() <= MAX_ID_BYTES && seen.insert(agent.pane_id.as_str())
                    })
                    .map(|agent| row(agent, item.group.name())),
            );
            continue;
        }
        let lines: &mut Vec<WorkLine> = if done { &mut read } else { &mut asking };
        if let Some(line) = line(item, work)
            && !line.id.is_empty()
            && line.id.len() <= MAX_ID_BYTES
            && !lines
                .iter()
                .any(|one| one.kind == line.kind && one.id == line.id)
        {
            lines.push(line);
        }
    }
    // The notice list holds the rows as the lists stand them, 내 차례's first
    // and each group's newest on top (`turn::sort_agents`).
    rows.truncate(MAX_ROWS);
    told.rows = rows;
    told.lines = newest(asking);
    told.done_lines = newest(read);
    let mut budget = LINE_MISSIONS_BUDGET;
    for line in &mut told.lines {
        if line.kind == LineKind::Mission.as_str() {
            line.mission = carried(&work.missions, &line.id, &mut budget);
        }
    }
    told
}

/// The words of one of this core's own lines, each from the section its own
/// row here draws them from.
fn line(item: &Notice, work: &OwnWork) -> Option<WorkLine> {
    let done = item.group == AgentGroup::Done;
    match &item.place {
        NoticePlace::Mission { id, .. } => Some(WorkLine {
            place: work
                .asks
                .mission_place(id)
                .map(|place| clipped(place, MAX_NAME_CHARS)),
            ..asking(work.asks.mission(id)?)
        }),
        NoticePlace::Bot { thread, .. } if done => {
            let row = thread_rows(work.threads.as_deref()?).find(|row| row.number == *thread)?;
            Some(reply(row, work))
        }
        NoticePlace::Bot { thread, .. } => {
            let ask = work.bots.asks.iter().find(|ask| ask.thread == *thread)?;
            Some(WorkLine {
                ask: small(Some(Asked {
                    bot: work
                        .bots
                        .bot(&ask.bot)
                        .map(|bot| clipped(&bot.name, MAX_NAME_CHARS))
                        .filter(|name| *name != ask.title),
                    ask: &ask.ask,
                    device_bot: ask.device_bot.as_ref(),
                    lost: ask.lost.as_ref(),
                })),
                ..asking(&bot_row(&work.bots, ask))
            })
        }
        NoticePlace::Automation { id, .. } => {
            let section = work.automations.as_deref()?;
            let automation = section.items.iter().find(|one| one.id == *id)?;
            let run = automation.records.iter().find_map(|record| match record {
                RecordSnapshot::Run(run) if done && Some(run.number) == automation.look_run => {
                    Some(run)
                }
                _ => None,
            });
            Some(WorkLine {
                kind: LineKind::Automation.as_str().to_owned(),
                id: run.map_or_else(|| id.clone(), |run| format!("{id}:{}", run.number)),
                title: clipped(&automation.name, MAX_NAME_CHARS),
                detail: run
                    .and_then(|run| run.answer.as_deref())
                    .map(str::trim)
                    .filter(|answer| !answer.is_empty())
                    .map(|answer| clipped(answer, MAX_DETAIL_CHARS)),
                changed_at_unix_ms: match run {
                    Some(run) => Some(run.ended_at_unix_ms.unwrap_or(run.started_at_unix_ms)),
                    None => automation.paused.map(|pause| pause.at_unix_ms),
                },
                run: small(run.map(|run| phone_run(run))),
                ..Default::default()
            })
        }
        NoticePlace::Pane { .. }
        | NoticePlace::PeerLine { .. }
        | NoticePlace::PeerUpdate { .. } => None,
    }
}

/// What a Hide Bot line in 내 차례 asks, as its own row here reads it
/// (`deskAskLine`), its notice's words apart ([`WorkLine::ask`]).
#[derive(Serialize)]
struct Asked<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    bot: Option<String>,
    ask: &'a PhoneBotAskKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    device_bot: Option<&'a DeskDeviceBot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lost: Option<&'a DeskLostWork>,
}

/// A line in 내 차례 in the words its notice says.
fn asking(row: &TurnRow) -> WorkLine {
    let notice = &row.notice;
    WorkLine {
        kind: notice.kind.as_str().to_owned(),
        id: notice.key.pane_id.clone(),
        title: clipped(&notice.title, MAX_NAME_CHARS),
        detail: notice
            .detail
            .as_deref()
            .map(|detail| clipped(detail, MAX_DETAIL_CHARS)),
        changed_at_unix_ms: row.since_unix_ms,
        ..Default::default()
    }
}

/// A Hide Bot thread's reply to read, as its row here draws it: `#n` and its
/// title with the bot that says it, or a lasting conversation's title alone,
/// which is its bot's name (`threadRowName`), and its last reply, whole for
/// the reader to word (`previewText`).
fn reply(row: &DeskThreadRow, work: &OwnWork) -> WorkLine {
    let title = pathless(&row.title);
    let talk = row.source == Some(DeskThreadSource::Conversation);
    let text = |text: &str| clipped(&pathless(text), MAX_DETAIL_CHARS);
    let preview = match &row.preview {
        Some(DeskThreadPreview::Text { .. }) if row.summary.is_some() => {
            Some(DeskThreadPreview::Text {
                text: String::new(),
            })
        }
        Some(DeskThreadPreview::Text { text: words }) => {
            Some(DeskThreadPreview::Text { text: text(words) })
        }
        Some(DeskThreadPreview::Handed { name, line }) => Some(DeskThreadPreview::Handed {
            name: clipped(name, MAX_NAME_CHARS),
            line: text(line),
        }),
        // The session is named here: the reader holds none of this core's.
        Some(DeskThreadPreview::Job { job_id }) => work
            .jobs
            .as_deref()
            .and_then(|section| section.jobs.iter().find(|job| job.id == *job_id))
            .map(|job| DeskThreadPreview::Text {
                text: text(&job.title),
            }),
        None => None,
    };
    WorkLine {
        kind: LineKind::Bot.as_str().to_owned(),
        id: format!("desk:{}", row.number),
        title: clipped(
            &if talk {
                title
            } else {
                format!("#{} {title}", row.number)
            },
            MAX_NAME_CHARS,
        ),
        changed_at_unix_ms: Some(row.read_since_unix_ms()),
        place: work
            .bots
            .bot(&row.bot)
            .filter(|_| !talk)
            .map(|bot| clipped(&bot.name, MAX_NAME_CHARS)),
        mark: serde_json::to_value(row.mark)
            .ok()
            .and_then(|mark| mark.as_str().map(str::to_owned)),
        reply: within(
            preview.map(|preview| {
                serde_json::json!({
                    "summary": row.summary.as_deref().map(text),
                    "preview": preview,
                })
            }),
            MAX_LINE_REPLY_BYTES,
        ),
        ..Default::default()
    }
}

/// The mission `id` as the phones' frame holds it, while it fits its line's
/// bytes and what is left of the list's.
fn carried(missions: &PhoneMissions, id: &str, budget: &mut usize) -> Option<serde_json::Value> {
    let mission = missions.items.iter().find(|mission| mission.id == id)?;
    let value = serde_json::to_value(mission).ok()?;
    let bytes = serde_json::to_vec(&value).ok()?.len();
    if bytes > MAX_LINE_MISSION_BYTES || bytes > *budget {
        crate::diagnostic!(serde_json::json!({
            "component": "peer_work", "kind": "peer_work.mission_left_out",
            "mission": id, "bytes": bytes, "left": *budget,
        }));
        return None;
    }
    *budget -= bytes;
    Some(value)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agent_state::notice_table::NoticeKind;
    use crate::agent_state::notices::Alerts;
    use crate::agent_state::phone::{project, with_tasks};

    fn agent(pane: &str, group: &str, extra: serde_json::Value) -> serde_json::Value {
        let mut agent = json!({
            "pane_id": pane, "group": group, "agent_kind": "claude",
            "identity_label": format!("task {pane}"), "status_code": "question",
            "detail": "Which branch?", "mark": "turn", "demand": "question",
            "changed_at_unix_ms": 7,
        });
        agent
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        agent
    }

    /// This core on `mac`, whose notice list holds the panes `items` and
    /// whose words are in `rest`.
    fn work(rest: serde_json::Value, items: &[(&str, &str, AgentGroup)]) -> OwnWork {
        let items = items
            .iter()
            .map(|(device, pane, group)| {
                let kind = match (*device, group) {
                    (_, AgentGroup::Done) => NoticeKind::AgentDone,
                    ("mac", _) => NoticeKind::AgentTurn,
                    _ => NoticeKind::DeviceAgentTurn,
                };
                Notice {
                    kind,
                    place: NoticePlace::Pane {
                        device: (*device).to_owned(),
                        pane_id: (*pane).to_owned(),
                    },
                    group: *group,
                    alerts: Alerts::of(kind),
                }
            })
            .collect();
        OwnWork {
            here: "mac".into(),
            notices: Arc::new(Notices {
                items,
                tiles: Vec::new(),
            }),
            agents: Arc::new(project(&with_tasks(rest), "mac")),
            ..Default::default()
        }
    }

    /// B49, D-50: a machine tells of its own work that runs on it and
    /// waits on a person or is done; work it placed on another machine and
    /// an outside tool's work stay with it.
    #[test]
    fn a_machine_tells_only_its_own_work_that_runs_on_it() {
        let away = "remote:windows:pane:w1:p9";
        let rest = json!({
            "navigator": { "agents": [
                agent("w1:p1", "needs_you", json!({
                    "state": {
                        "request_since": 5,
                        "line": {"text": "Which branch?", "mode": "request", "tone": {"kind": "warning"}},
                        "ask": {"verb": "question", "what": "Which branch?", "more": 0},
                    },
                })),
                agent("w1:p2", "done", json!({"status_code": "done"})),
                agent("w1:p3", "working", json!({})),
                agent("w1:p4", "needs_you", json!({"tool": {"name": "Conductor"}})),
            ]},
            "status": { "remote": [{
                "target_id": "windows", "state": "connected",
                "session": { "agents": [
                    agent(away, "needs_you", json!({})),
                    agent("remote:windows:pane:w1:p8", "done", json!({})),
                ]},
            }]},
        });
        let work = work(
            rest,
            &[
                ("mac", "w1:p1", AgentGroup::NeedsYou),
                ("mac", "w1:p4", AgentGroup::NeedsYou),
                ("mac", "w1:p2", AgentGroup::Done),
                ("windows", away, AgentGroup::NeedsYou),
                ("windows", "remote:windows:pane:w1:p8", AgentGroup::Done),
            ],
        );
        let told = told(&work);
        assert_eq!((told.needs_you, told.done), (1, 1));
        assert_eq!(
            told.rows
                .iter()
                .map(|row| (row.id.as_str(), row.group.as_str()))
                .collect::<Vec<_>>(),
            [("w1:p1", "needs_you"), ("w1:p2", "done")]
        );
        assert_eq!(told.rows[0].title, "task w1:p1");
        assert_eq!(told.rows[0].detail.as_deref(), Some("Which branch?"));
        // Its second line goes as this machine's phones receive it, for the
        // reader to word by its own rows' rule.
        let phone = work
            .agents
            .agents()
            .find(|agent| agent.pane_id == "w1:p1")
            .unwrap();
        assert!(phone.line.is_some());
        // Where it stands in this machine's own lists goes as its phones have it.
        assert!(phone.standing.is_some());
        assert_eq!(told.rows[0].standing, phone.standing);
        assert_eq!(told.rows[0].request_since_unix_ms, Some(5));
        assert_eq!(told.rows[0].line, serde_json::to_value(&phone.line).ok());
        assert_eq!(
            told.rows[0].ask,
            Some(json!({"verb": "question", "what": "Which branch?", "more": 0}))
        );
        assert!(valid(&told));
    }

    /// The counts are every row; the rows stop at the cap, those on top of
    /// this machine's own list kept.
    #[test]
    fn rows_stop_at_the_cap_and_the_counts_do_not() {
        let panes: Vec<String> = (0..MAX_ROWS + 5).map(|at| format!("w1:p{at}")).collect();
        let agents: Vec<_> = panes
            .iter()
            .map(|pane| agent(pane, "needs_you", json!({})))
            .collect();
        let items: Vec<_> = panes
            .iter()
            .map(|pane| ("mac", pane.as_str(), AgentGroup::NeedsYou))
            .collect();
        let told = told(&work(json!({"navigator": {"agents": agents}}), &items));
        assert_eq!(told.needs_you as usize, MAX_ROWS + 5);
        let ids: Vec<_> = told.rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, panes[..MAX_ROWS]);
        assert!(valid(&told));
    }

    /// mission-135 peer, D-78: a machine tells its own mission's line, words
    /// and all, beside its agent rows and counted apart from them; a mission
    /// of a project on another machine stays with it, as an agent there does.
    #[test]
    fn a_machine_tells_its_own_mission_line_with_the_project_it_works_in() {
        let rest = json!({
            "navigator": {
                "agents": [agent("w1:p1", "needs_you", json!({}))],
                "workspaces": [
                    {"id": "w1", "label": "elsewhere", "device_id": "mini"},
                    {"id": "w1", "label": "herdr-ide", "device_id": "mac"},
                ],
                "agent_scope": {"mission_asks": ["mission-1", "mission-2"]},
            },
            "missions": {"items": [{
                "id": "mission-1", "title": "Fix the bug", "workspace_id": "w1", "device_id": "mac",
            }, {
                "id": "mission-2", "title": "Move the disk", "workspace_id": "w1", "device_id": "mini",
            }]},
        });
        let asks = Arc::new(OwnAsks::read(&rest, None));
        let mut work = OwnWork {
            asks,
            ..work(rest, &[("mac", "w1:p1", AgentGroup::NeedsYou)])
        };
        for (device, id) in [("mac", "mission-1"), ("mini", "mission-2")] {
            Arc::make_mut(&mut work.notices).items.push(Notice {
                kind: NoticeKind::MissionAsk,
                place: NoticePlace::Mission {
                    device: device.into(),
                    id: id.into(),
                },
                group: AgentGroup::NeedsYou,
                alerts: Alerts::of(NoticeKind::MissionAsk),
            });
        }
        let told = told(&work);
        assert_eq!((told.needs_you, told.done), (1, 0));
        assert_eq!(told.lines_needs_you, 1);
        assert_eq!(
            told.lines,
            [WorkLine {
                kind: "mission".into(),
                id: "mission-1".into(),
                title: "Fix the bug".into(),
                // Its project, as its row names it; its mission goes with it
                // only while the phones' frame holds it.
                place: Some("herdr-ide".into()),
                ..Default::default()
            }]
        );
        assert!(valid(&told));
    }
}
