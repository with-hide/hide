//! Scope totals, marks and representative ordering.
mod cleanup;
pub(crate) use cleanup::cleanup_facts;
pub(crate) mod close;
pub(crate) mod lineage;
pub mod project_status;
pub(crate) mod relations;
pub mod scope;
pub mod tasks;
use super::axes::*;
use super::turn::*;
use crate::model::SidebarAgentSnapshot;
use crate::sidebar::sync_checkout_purposes;
#[cfg(test)]
use schemars::JsonSchema;
use serde::Serialize;

/// The mark a row draws: whose move is next (docs/status-model.md, One
/// meaning across surfaces). It is one decision for the row's own mark and
/// for every count of marks, so a badge that stands for folded rows says what
/// opening them would show. The shell draws the shape and its colour; no
/// surface draws a mark of its own.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RowMark {
    /// The operator's move: a question, an approval or a block, drawn as a
    /// `!` in a warning badge. Read and still unresolved, it stays dimmed.
    Turn,
    /// In progress: the agent itself works. A static three-quarter ring.
    Going,
    /// In progress while the agent waits on what is proven to wake it: a
    /// background task, a working child, an answer being made or a pull
    /// request's checks. The same ring dashed, so a surface with no second
    /// line still tells it from work (status-marks D-25); every count and
    /// precedence takes it as in progress, like `Going`.
    Waiting,
    /// To read, and the label read the turn as finished: a green dot.
    Done,
    /// To read, with no finished verdict: work left, a wait nothing proves,
    /// or a stop nobody judged. A plain dot.
    Unread,
    /// Nothing to do: the agent rests, ready for new work. A faint grey
    /// hollow ring, smaller and thinner than the in-progress one.
    #[default]
    Quiet,
    /// Hide cannot say where the agent stands: no demand and no activity it
    /// can read. No mark, its slot kept, and the row drawn dimmed whole, so
    /// it never reads as an agent at rest.
    Unknown,
    /// Hide put the agent to sleep; opening it wakes it. A grey moon, the
    /// one shape outside the four, counted on no badge (status-marks D-21).
    Asleep,
    /// To read: a stopped agent opened a View the operator has not seen and
    /// nothing else is asked of them (PRD unseen-agent-views D-05, D-15). A
    /// dot to read, never the turn's colour, and counted with the rows to
    /// read, since looking is reading, not the operator's turn (operator
    /// decision 2026-12-03, replacing B12's count as the turn).
    Look,
}

impl RowMark {
    /// The row's mark: an agent asleep draws the moon unless the operator's
    /// turn is on it, which outranks everything (D-10, D-21).
    pub(crate) fn of(agent: &SidebarAgentSnapshot) -> Self {
        match Self::awake(agent) {
            Self::Turn => Self::Turn,
            Self::Look => Self::Look,
            _ if agent.sleep.is_some() => Self::Asleep,
            mark => mark,
        }
    }

    /// The mark the row would draw awake, which a sleeping row keeps for its
    /// place in a tree and its class in a close list.
    pub(crate) fn awake(agent: &SidebarAgentSnapshot) -> Self {
        let ownership = ownership_of(agent);
        let (demand, activity, _) = axes_of(agent);
        // A Hide Bot thread's session calls no one from its row, whatever
        // it asks: its thread answers it first (PRD Hide Bot 2 D-22).
        let kept = ownership == Ownership::Bot;
        // A View to look at is the mark only when nothing else is asked:
        // a block, a question, an approval, a raise or a to-do handed back
        // outranks it and takes the mark (D-18). Once the operator read the row it waits on no
        // one: the row draws its own mark and keeps the View's chip, as a
        // running row does, whose work in progress is its mark (operator
        // decision 2026-12-03).
        let running = activity == AgentActivity::Working || agent.wait.is_some();
        if agent.look.is_some()
            && !running
            && super::axes::look_unread(agent)
            && demand == AgentDemand::None
            && !agent.blocked
            && agent.raised.is_empty()
            && agent.escalation.is_none()
            && agent.declared_human_turn.is_none()
            && !super::handed_back(agent)
        {
            return Self::Look;
        }
        // The group already holds every call on the operator: an own unread
        // demand, a blocked prompt, a raise from below, an escalated child
        // and a home's turn.
        if !kept && (agent.group == "needs_you" || agent.escalation.is_some()) {
            return Self::Turn;
        }
        // A demand the operator has read stays theirs until it is answered;
        // a delegated child's is its parent's (B8, B24), and a thread's
        // session's is its thread's, so it waits on that answer, in progress
        // rather than at rest.
        if demand != AgentDemand::None {
            return if matches!(ownership, Ownership::Delegated | Ownership::Bot) {
                Self::Waiting
            } else {
                Self::Turn
            };
        }
        if activity == AgentActivity::Working {
            return Self::Going;
        }
        if agent.wait.is_some() {
            return Self::Waiting;
        }
        if agent.group == "done" {
            return Self::to_read(stop_verdict(agent));
        }
        if demand == AgentDemand::None && activity == AgentActivity::Unknown {
            return Self::Unknown;
        }
        Self::Quiet
    }

    /// Counts `agent`'s mark on a badge that stands for its row, a
    /// checkout's: a resolved row rests in every list, so no badge counts it.
    pub(crate) fn count_row(
        agent: &SidebarAgentSnapshot,
        counts: &mut crate::model::MarkCountsSnapshot,
    ) {
        if agent.resolved.is_none() {
            Self::of(agent).count_into(counts);
        }
    }

    pub(crate) fn count_into(self, counts: &mut crate::model::MarkCountsSnapshot) {
        match self {
            Self::Turn => counts.turn += 1,
            Self::Going | Self::Waiting => counts.going += 1,
            Self::Done => counts.done += 1,
            Self::Unread | Self::Look => counts.unread += 1,
            Self::Quiet | Self::Unknown | Self::Asleep => {}
        }
    }
}

/// Where a row stands when one row has to speak for several.
///
/// Group order first, then the worst demand inside it, with an unknown
/// activity ahead of an ordinary idle so missing information is not hidden by
/// a quiet sibling. The Workspace summary chip and the pane header's parent
/// badge both read it, so the two cannot disagree about which child a badge
/// is describing (docs/status-model.md, Workspace aggregation).
pub fn representative_rank(agent: &SidebarAgentSnapshot) -> (u8, u8) {
    rank_within(agent, ownership_of(agent))
}

/// Where a child stands among its siblings, as the pane that spawned them
/// sees it.
///
/// Delegation moves a child's demand off the *operator's* attention groups,
/// not out of existence. Its parent is exactly who is supposed to answer it,
/// so the parent's badge ranks its children as if it owned them; ranking them
/// the way the sidebar does would flatten every child to Working or Seen and
/// leave the badge naming a quiet sibling over the one that failed (PRD B15,
/// B16, D-35, D-38).
pub(crate) fn child_representative_rank(agent: &SidebarAgentSnapshot) -> (u8, u8) {
    rank_within(agent, Ownership::Operator)
}

fn rank_within(agent: &SidebarAgentSnapshot, ownership: Ownership) -> (u8, u8) {
    let (demand, activity, unread) = axes_of(agent);
    let demand_rank = match demand {
        AgentDemand::Error => 0,
        AgentDemand::Approval => 1,
        AgentDemand::Question => 2,
        AgentDemand::None if agent.activity == "unknown" => 3,
        AgentDemand::None => 4,
    };
    let group = agent_group_for(
        demand,
        activity,
        agent.completed,
        unread,
        agent.blocked,
        ownership,
        agent.wait.is_some(),
        // Only an operator row's View is the operator's to read, while it
        // waits unread; a delegated child's ranks among its siblings by its
        // own axes (D-10).
        agent.look.is_some() && look_unread(agent),
    );
    (group.rank(), demand_rank)
}

/// Aggregate physical pane ownership, never the visual lineage tree or raised rows.
/// Canonical order breaks ties after group and demand priority.
pub fn sync_checkout_agent_summaries(
    workspaces: &mut [crate::model::WorkspaceSnapshot],
    agents: &[SidebarAgentSnapshot],
) -> bool {
    let owners = workspaces
        .iter()
        .flat_map(|workspace| &workspace.checkouts)
        .enumerate()
        .flat_map(|(index, checkout)| {
            checkout
                .tabs
                .iter()
                .flat_map(|tab| &tab.panes)
                .map(move |pane| (pane.id.as_str(), index))
        })
        .collect::<std::collections::HashMap<_, _>>();
    let count = workspaces
        .iter()
        .map(|workspace| workspace.checkouts.len())
        .sum();
    let mut summaries = vec![crate::model::CheckoutAgentSummary::default(); count];
    let mut ranks = vec![None; count];
    let mut counted = std::collections::HashSet::new();
    for agent in agents {
        let Some(&index) = owners.get(agent.pane_id.as_str()) else {
            continue;
        };
        // A row its home owns is no part of the checkout's count unless it
        // calls the operator out (PRD hide-ai-work-home B2).
        if !listed_for_operator(agent) || !counted.insert(agent.pane_id.as_str()) {
            continue;
        }
        let summary = &mut summaries[index];
        RowMark::count_row(agent, &mut summary.marks);
        let group = group_of(agent);
        match group {
            AgentGroup::NeedsYou => summary.needs_you += 1,
            AgentGroup::Done => summary.done += 1,
            AgentGroup::Working => summary.working += 1,
            AgentGroup::Seen => {
                summary.seen += 1;
                if agent.activity == "unknown" && agent.demand == "none" {
                    summary.unknown += 1;
                }
            }
        }
        let rank = representative_rank(agent);
        if ranks[index].is_none_or(|best| rank < best) {
            ranks[index] = Some(rank);
            summary.representative_pane_id = Some(agent.pane_id.clone());
        }
    }
    let mut changed = false;
    for (checkout, summary) in workspaces
        .iter_mut()
        .flat_map(|workspace| &mut workspace.checkouts)
        .zip(summaries)
    {
        if checkout.agent_summary != summary {
            checkout.agent_summary = summary;
            changed = true;
        }
    }
    // The removal confirmation's counts ride the same pass, so the dialog
    // names the panes the close will send and the agents still working in
    // them as of the same projection (D-10). "Running" is the deletion
    // gate's definition: the agent's activity axis says working. Every local
    // row offers `Remove project…`, a row the engine shows without a registration
    // too (PRD sidebar-context-menus D-14), so every local row carries the
    // gate; a device's rows get theirs where its session is derived
    // (`device_catalog::apply_registrations`), because a remote tree arrives
    // freshly projected on every sync and a count written into it here
    // would read as a change on every tick.
    changed |= sync_workspace_removals(workspaces, agents, true);
    changed |= sync_checkout_purposes(workspaces, agents);
    changed
}

/// Whether any agent the operator is shown is working or waiting on them,
/// read through the projection's own groups. A server that stopped answering
/// says nothing true about its agents, so it reports none.
pub fn any_agent_active(agents: &[SidebarAgentSnapshot], connected: bool) -> bool {
    connected
        && agents.iter().any(|agent| {
            listed_for_operator(agent)
                && matches!(
                    crate::agent_state::group_of(agent),
                    AgentGroup::NeedsYou | AgentGroup::Working
                )
        })
}

/// The phone-safe projection, built only from accepted core snapshot values.
pub mod phone {
    mod automations;
    mod bot_thread;
    mod bot_threads;
    mod bot_turns;
    mod bots;
    mod missions;
    mod notices;
    mod prs;
    mod tree;
    mod usage;

    pub(crate) use automations::phone_run;
    pub use automations::{
        MAX_AUTOMATIONS, MAX_RECORDS, PhoneAutomation, PhoneAutomations, PhoneRecord, PhoneRun,
    };
    pub(crate) use bot_thread::pathless;
    pub use bot_thread::{
        PhoneItem, PhoneMention, PhoneQueued, PhoneSession, PhoneThreadHead, PhoneThreadList,
        PhoneThreadPage, PhoneThreadQuestion, PhoneThreadStopped, rows_of_wire,
    };
    pub use bot_threads::PhoneThreadsPage;
    pub use bot_turns::{PhoneBotTurn, PhoneBotTurns};
    pub use bots::{
        PhoneBot, PhoneBotAsk, PhoneBotAskKind, PhoneBots, PhoneThreadLine, PhoneThreadRow,
    };
    pub use missions::{
        MAX_CLOSED, MAX_OPEN, PhoneAnswer, PhoneAsk, PhoneAttention, PhoneConductor,
        PhoneEscalation, PhoneMission, PhoneMissions, PhoneNode,
    };
    pub use notices::PhoneNotices;
    pub use prs::{
        MAX_FILES, MAX_PRS, MAX_SETTLED, PhoneCard, PhoneChangeRequest, PhoneFeedback, PhoneFile,
        PhoneMerge, PhonePr, PhoneProject, PhonePrs, PhoneReason, PhoneWrite,
    };
    #[cfg(test)]
    pub(crate) use tree::fixture::with_tasks;
    pub use usage::{PhoneAgentUsage, PhoneProfileUsage, PhoneUsage};

    use std::borrow::Cow;
    use std::collections::HashMap;

    use serde::{Deserialize, Serialize};
    use serde_json::Value;

    pub use crate::agent_sleep::{DormantPhase, SleepId};
    use crate::agent_state::notice_table::{self, NoticeKind};
    use crate::model::AskSubject;

    /// The 내 차례 items of the core's notice list as the phone's inputs carry
    /// it (`navigator.notices`), each by its device and kind.
    fn phone_turns(rest: &Value) -> Vec<(&str, NoticeKind)> {
        rest.pointer("/navigator/notices/items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|item| item.get("group").and_then(Value::as_str) == Some("needs_you"))
            .filter_map(|item| {
                let wire = item.get("kind").and_then(Value::as_str)?;
                let kind = NoticeKind::ALL.iter().find(|kind| kind.wire() == wire)?;
                let device = item.pointer("/place/device").and_then(Value::as_str)?;
                Some((device, *kind))
            })
            .collect()
    }

    /// How a phone is told which conversation a pane runs, by the session
    /// value the engine reports: the first 16 characters of its digest, enough
    /// to tell two apart and neither the session's id nor its file's path. A
    /// row says it (`PhoneAgent::session`) and so does the conversation read
    /// from that session; `None` for a value that names no session.
    pub fn conversation_name(session: &str) -> Option<String> {
        crate::engine::tokens::session_digest(session).map(short)
    }

    /// Where an agent's conversation stands, as a phone compares it
    /// (mission-186): the same digest over what its agent last said, so it
    /// holds no word of it.
    pub fn conversation_stand(said: &str) -> Option<String> {
        conversation_name(said)
    }

    /// The agent rows as `project` reads them: what a window is sent of each,
    /// and which conversation its pane runs (`conversation`), which a window
    /// is not sent.
    pub fn agent_rows(
        agents: &[crate::model::SidebarAgentSnapshot],
    ) -> Result<Value, serde_json::Error> {
        agents
            .iter()
            .map(|agent| {
                let mut row = serde_json::to_value(agent)?;
                if let Some(digest) = agent.session_digest() {
                    row["conversation"] = Value::String(short(digest.to_owned()));
                }
                Ok(row)
            })
            .collect()
    }

    fn short(mut digest: String) -> String {
        digest.truncate(16);
        digest
    }

    /// Whether a project of a snapshot's `workspaces` is one the phone lists:
    /// the core keeps an automation's own folder off every list (PRD
    /// automations D-08, B30), the phone's start sheet and PR tab included.
    pub fn listed_project(workspace: &Value) -> bool {
        workspace.get("unlisted").and_then(Value::as_bool) != Some(true)
    }

    /// The most bytes one application message to a phone may hold: the
    /// relay's `noise::MAX_MESSAGE`, which refuses a longer one and closes the
    /// session. hided asserts the two equal at compile time, since this crate
    /// does not link the relay's.
    pub const FRAME_LIMIT: usize = 256 * 1024;
    /// The bytes a list (the `agents` groups, the `missions` items) may take
    /// in its frame: the limit less room for the frame's own fields, so a long
    /// list leaves rows out, counted in `omitted`, instead of the relay
    /// refusing the frame and the phone reconnecting into it again
    /// (engineering #15).
    pub const LIST_BUDGET: usize = FRAME_LIMIT - 4 * 1024;

    /// The bytes `value` takes as the JSON a frame carries.
    pub fn wire_len<T: Serialize + ?Sized>(value: &T) -> usize {
        struct Count(usize);
        impl std::io::Write for Count {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0 += bytes.len();
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut count = Count(0);
        serde_json::to_writer(&mut count, value).expect("a phone value has only string keys");
        count.0
    }

    /// A phone row's second line.
    /// It also crosses the peer link inside `hide_peer_protocol::told`, as `WorkRow.line`, so a change to its
    /// shape is a peer wire change: an older build on the other machine reads it, and draws the row as from a
    /// build that told none when it cannot (`withoutToldShapes`, `web/src/guestWork.ts`).
    #[derive(Clone, Debug, Eq, PartialEq, Serialize)]
    pub struct Line {
        pub text: String,
        /// The desktop row's line mode (`RowLine::mode`), which the phone
        /// words the same way.
        pub mode: String,
        /// `warning` (a request or failed checks), `news` or `subtle`.
        pub tone: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub pull_request: Option<u64>,
        /// That pull request as its host's unit named it, from the row's own
        /// list (`AgentPullRequestSnapshot::reference`), so the phone names it
        /// `MR !12` on gitlab.com; absent when the row does not list it.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub pull_reference: Option<crate::code_host::ChangeRequestRef>,
        /// A request the core asks for the agent, which the phone words in
        /// place of `text` (`RowLine::subject`).
        #[serde(skip_serializing_if = "Option::is_none")]
        pub subject: Option<AskSubject>,
    }

    /// What a sleeping agent's pane says about it (`AgentSleepSnapshot`): the
    /// phone words it as the desktop does and refuses input while it is set.
    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    pub struct PhoneSleep {
        /// `sleeping`, `waking` or `failed`.
        pub state: String,
        pub reason: Option<String>,
        pub since_unix_ms: u64,
        pub progress: Option<String>,
    }

    #[derive(Clone, Debug, Eq, PartialEq, Serialize)]
    pub struct PhoneAgent {
        pub device_id: String,
        /// The core's pane id: an engine pane id on this Mac, `remote:<device>:pane:<id>` on a device.
        pub pane_id: String,
        /// The pane id of this agent's lineage root on the same device; itself for a root.
        pub root_pane_id: String,
        /// The group the row stands in: a top row's is its task's, the group
        /// the list draws it under and the 태스크 list's (`tree::groups`), so
        /// a task with a View to look at stands in 읽을 것 or 내 차례 as it does
        /// there (PRD unseen-agent-views D-05; mobile-companion-ui B24) and a
        /// starred one waiting in 다시 볼 것 wears its ★ in the mark's place; a
        /// child's is its own row's.
        pub group: String,
        /// Where the row would stand with nothing to look at, which says
        /// whether it asks something of its own: the row's own group, or for
        /// a task the operator put away (해결) `seen`, since it asks nothing.
        #[serde(skip)]
        pub notice_group: String,
        /// The newest View the operator has not looked at, for a row that has
        /// one: its notice says `볼 것 · <View>` (status-model.md, A View to look at).
        /// Used only by notice transport.
        #[serde(skip)]
        pub look: Option<String>,
        /// An ask the operator read and has not answered: its task rests in
        /// 쉬는 중, the row is drawn read and never announced (needs-you-cleanup
        /// D-10; operator decision 2026-11-23).
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        pub read: bool,
        /// The operator's ★ to revisit the task (PRD revisit-group D-03),
        /// which the phone draws where the desktop row does; absent when the
        /// row carries none, so a phone that predates it reads nothing new.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        pub starred: bool,
        /// The outside connection that started the row's work, by its name,
        /// which the phone leads the row's second line with as the desktop's
        /// sidebar row does (PRD hide-external-control B46). Absent on the operator's own rows, so a phone that predates
        /// it reads nothing new.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub tool: Option<String>,
        /// The row's mark (`RowMark`): `turn`, `going`, `waiting`, `done`, `unread`, `quiet` or `asleep`.
        pub mark: String,
        /// What an in-progress row waits on (`AgentWait`), which its line
        /// words when it has no sentence.
        pub wait: Option<String>,
        /// How many of its descendants work, for a row waiting on them.
        pub descendants_working: u64,
        /// The background tasks a finished turn left running, which its line
        /// ends with (status-marks D-19); 0 otherwise.
        #[serde(skip_serializing_if = "is_zero")]
        pub background_left: u64,
        /// The descendants still working under a finished turn the operator
        /// has not read, which its line ends with; 0 otherwise.
        #[serde(skip_serializing_if = "is_zero")]
        pub children_left: u64,
        /// The subagents still running under a finished turn the operator
        /// has not read, which its line ends with; 0 otherwise.
        #[serde(skip_serializing_if = "is_zero")]
        pub subagents_left: u64,
        /// The open questions the operator read that wait behind the row's
        /// own news or ask, which its line ends with as `외 N건`
        /// (`SidebarAgentSnapshot::asks_behind`); 0 otherwise, so a phone
        /// that predates it reads nothing new.
        #[serde(skip_serializing_if = "is_zero")]
        pub asks_behind: u64,
        /// The questions its session put to the operator that still wait
        /// (`SidebarAgentSnapshot::open_asks`), oldest first: the 확인할 것 of
        /// the tray over its conversation's box, the desktop's own list
        /// (docs/ui-behavior/session-thread/thread.md). Empty while none
        /// waits, so a phone that predates it reads nothing new.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub open_asks: Vec<PhoneOpenAsk>,
        /// The session those questions are put away and brought back in: the
        /// one the row lists them for, else the row's own, so one put away
        /// is undone also once none waits. This machine's alone, never sent.
        #[serde(skip)]
        pub asking_session: Option<Value>,
        /// Which conversation the agent runs, as `conversation_name` names
        /// it: a phone draws the copy it kept of a pane's conversation only
        /// while the pane still runs that one. Absent until the engine
        /// reports a session, so a phone that predates it reads nothing new.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub session: Option<String>,
        /// How many of its direct children have a turn that has not
        /// finished (`direct_child_counts.working`), which the tray's 도는 중
        /// counts as sessions and names from `children`; 0 otherwise, so a
        /// phone that predates it reads nothing new.
        #[serde(skip_serializing_if = "is_zero")]
        pub children_working: u64,
        /// How many subagents its agent runs inside its own session
        /// (`SidebarAgentSnapshot::subagents`), which its children toggle
        /// counts beside its children; 0 for none and for a count Hide cannot
        /// read, so a phone that predates it reads nothing new.
        #[serde(skip_serializing_if = "is_zero")]
        pub subagents: u64,
        /// The first `SIBLINGS_SHOWN` of them, oldest first, with what its
        /// agent named of each (`SidebarAgentSnapshot::subagent_rows`): the
        /// phone lists them after its children and counts the rest in one
        /// line, as the desktop's opened row does (docs/UI_BEHAVIOR.md,
        /// Subagents).
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub subagent_rows: Vec<crate::model::SubagentRowSnapshot>,
        /// How many things its `wait` waits on, which its line counts; 0 for
        /// running checks and on a row that waits for nothing.
        #[serde(skip_serializing_if = "is_zero")]
        pub wait_count: u64,
        /// How many of its own subagents a children wait waits on too, which
        /// its line adds; 0 otherwise.
        #[serde(skip_serializing_if = "is_zero")]
        pub wait_subagents: u64,
        /// Whether the operator has not read the row since it last changed,
        /// which tells the notices a read from a verdict judged again.
        #[serde(skip)]
        pub unread: bool,
        pub agent_kind: String,
        pub title: String,
        /// `project · branch`, or the project alone for a plain folder.
        pub place: Option<String>,
        /// The project alone, which the phone list's row names on its
        /// second line while the detail names `place`; absent where `place`
        /// is, and from a core before it, where the row names `place`.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub project: Option<String>,
        /// The SSH device's name; `None` on this Mac.
        pub device_label: Option<String>,
        /// When the core last saw the agent change state; the phone counts the
        /// elapsed time from it, so time passing sends nothing.
        pub changed_at_unix_ms: Option<u64>,
        /// When the row's ask began (`RowState::request_since`), which a 내
        /// 차례 row's time counts from on the phone as on the desktop's 태스크
        /// row (`taskRowSince`, mission-131); absent when it asks nothing.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub request_since_unix_ms: Option<u64>,
        /// Since when the row waits in 다시 볼 것 or its read ask rests
        /// (`Revisit::since_unix_ms`), which a read ask's time counts from on
        /// both screens; absent when it has none.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub revisit_since_unix_ms: Option<u64>,
        /// Where a top row's task stands in its group, as one key that sorts
        /// the way the 태스크 list's order does (`tasks::Standing::key`), so a
        /// phone mixing two computers' rows stands them by it alone; absent on
        /// a child's row.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub standing: Option<String>,
        /// The agent's turn, the desktop row's own (`AgentTurnSnapshot`): the
        /// phone's working line and its time read it as the desktop's do. A
        /// phone reading a Mac that predates it finds none and reads
        /// `working`.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub turn: Option<crate::model::AgentTurnSnapshot>,
        pub line: Option<Line>,
        /// The row's ask as the desktop's raised rows draw it on their second
        /// line (`state.ask`, `AskLine`), which a machine tells the machines
        /// that may open it (`peer_work::told`). Not sent to the phone.
        #[serde(skip)]
        pub ask: Option<Value>,
        /// The core's chosen sentence, including a raised root's detail that
        /// the compact phone row may not draw. Used only by notice transport.
        #[serde(skip)]
        pub detail: Option<String>,
        /// What the core asks on the row for the agent, which a notice
        /// carries for the receiver to word. Used only by notice transport.
        #[serde(skip)]
        pub subject: Option<AskSubject>,
        /// The person's turn the row leads with (`SidebarAgentSnapshot::
        /// human_turn`, PRD ask-human), which the phone draws with Done.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub human_turn: Option<Value>,
        /// The agent's own question or plan with its choices, as its session
        /// records it (`SidebarAgentSnapshot::user_turn`). Never in the list
        /// frame: the phone's detail is told it alone (`hided/src/mobile/ask.rs`).
        #[serde(skip)]
        pub user_turn: Option<hide_session::turns::UserTurnFact>,
        /// What the permission the agent waits on asks to run, as its hook
        /// named it (`SidebarAgentSnapshot::asked`). Never in the list frame,
        /// like `user_turn`.
        #[serde(skip)]
        pub asked: Option<hide_node_link::panes::HookAsked>,
        /// Every declaration on the row and the ones raised to it, so a new
        /// one is announced once even while the row already stands in Needs
        /// You (B5, B17), by declaration id with what each says. Used only by
        /// notice transport.
        #[serde(skip)]
        pub human_turns: std::collections::BTreeMap<String, AskSubject>,
        /// The asks the row stands for while it is in Needs You
        /// (`RowState::ask_keys`), so a notice is said once per ask however
        /// often the row leaves Needs You and comes back to it. Used only by
        /// notice transport.
        #[serde(skip)]
        pub ask_keys: Vec<String>,
        /// The names of the one ask its rest is (`RowState::rest_keys`), and
        /// whether it is no news (`RowState::quiet`).
        #[serde(skip)]
        pub rest_keys: Vec<String>,
        #[serde(skip)]
        pub quiet: bool,
        pub status_code: String,
        pub demand: String,
        /// The agent's turn works (`turn.phase`, the one answer the desktop's
        /// conversation reads too), so the phone's working line, running
        /// command and ■ follow the same decision. A turn that asks, or rests
        /// and waits on a background task, its children or a reply, is not
        /// at work.
        pub working: bool,
        /// Present while the agent's process is ended and its pane holds a
        /// bare shell; nothing may be typed into the pane then.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub sleep: Option<PhoneSleep>,
        /// Whether the compact title is emphasized, independent of the detail
        /// view: a top row's while its task is the operator's turn or to read,
        /// a child's while its own row is.
        pub emphasized: bool,
        /// Whether opening the phone keeps this root notification. A read root
        /// question deliberately holds it even when the server clears its push.
        pub holds_notification: bool,
        /// Its live descendants by state, for the pills a parent's row wears
        /// (PRD mobile-companion-ui B2); absent for a row with none.
        #[serde(skip_serializing_if = "Descendants::is_none")]
        pub descendants: Descendants,
        /// The children listed under this row, the sidebar's two levels in
        /// the sidebar's order, at most `SIBLINGS_SHOWN` of them; the rest
        /// wait in `more_children` behind the row's "더 보기 N" (B4).
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub children: Vec<PhoneAgent>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub more_children: Vec<PhoneAgent>,
        /// Whether the row opens its children until the phone's operator
        /// chooses otherwise: a descendant waits for them (B3).
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        pub children_open: bool,
        /// Whether Hide's own delegation made the row, and the panes that
        /// hang under it in the sidebar's child order
        /// (`lineage_child_pane_ids`), so the tree hangs them the same way.
        #[serde(skip)]
        delegated: bool,
        #[serde(skip)]
        child_pane_ids: Vec<String>,
        /// Where the row stands among its siblings (`RowState::tree_rank`).
        #[serde(skip)]
        tree_rank: u8,
    }

    /// One question a session put to the operator that still waits, as the
    /// row carries it (`OpenAskSnapshot`): the record's id, Hide AI's one
    /// sentence for it, when it was asked and the agent's own sentence that
    /// asks it, which the conversation lights when the tray's row is pressed,
    /// with when a later answer asked it again in that sentence.
    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    pub struct PhoneOpenAsk {
        pub id: String,
        pub text: String,
        pub at_unix_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub quote: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub quoted_at_unix_ms: Option<u64>,
    }

    /// What a parent's descendants are doing, counted as its pills draw them.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
    pub struct Descendants {
        /// A question, an approval or a failure waits on the operator.
        pub asking: u64,
        pub working: u64,
        pub done: u64,
    }

    impl Descendants {
        fn is_none(&self) -> bool {
            *self == Self::default()
        }
    }

    impl PhoneAgent {
        fn visit<'a>(&'a self, out: &mut Vec<&'a PhoneAgent>) {
            out.push(self);
            for child in self.children.iter().chain(&self.more_children) {
                child.visit(out);
            }
        }

        pub fn key(&self) -> AgentKey {
            AgentKey {
                device_id: self.device_id.clone(),
                pane_id: self.pane_id.clone(),
            }
        }

        /// This agent and every descendant hung under it.
        fn agents(&self) -> usize {
            1 + self
                .children
                .iter()
                .chain(&self.more_children)
                .map(Self::agents)
                .sum::<usize>()
        }

        pub fn root_key(&self) -> AgentKey {
            AgentKey {
                device_id: self.device_id.clone(),
                pane_id: self.root_pane_id.clone(),
            }
        }
    }

    #[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
    pub struct AgentKey {
        pub device_id: String,
        pub pane_id: String,
    }

    impl AgentKey {
        /// The address the phone projection uses for a core pane: a connected
        /// device's id, or this node's, with the core's pane id kept whole.
        pub(crate) fn for_pane(node: &str, pane: &str) -> Self {
            Self {
                device_id: crate::address::split_pane(node, pane).0.to_owned(),
                pane_id: pane.to_owned(),
            }
        }

        /// The notification tag: one notification per root agent, replaced in place.
        pub fn tag(&self) -> String {
            format!("{}|{}", self.device_id, self.pane_id)
        }

        /// The pane id the engine knows on the device that owns it.
        pub fn engine_pane_id(&self) -> &str {
            crate::address::pane_of(&self.pane_id, &self.device_id).unwrap_or(&self.pane_id)
        }
    }

    /// An archived conversation has an intent identity, never a pane address.
    /// Deserialize only the public subset of the core-owned row; serialization
    /// cannot disclose the saved cwd, native reference, lineage or close key.
    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    pub struct PhoneSleepingSession {
        pub sleep_id: SleepId,
        #[serde(rename(deserialize = "node_id"))]
        pub device_id: String,
        #[serde(rename(deserialize = "kind"))]
        pub agent_kind: String,
        #[serde(rename(deserialize = "identity_label"))]
        pub title: String,
        pub group: String,
        pub phase: DormantPhase,
        pub since_unix_ms: u64,
        pub wake_available: bool,
        pub checking: bool,
        #[serde(rename(deserialize = "reason"), deserialize_with = "has_sleep_reason")]
        pub attention: bool,
        /// Where it stands in 쉬는 중, as an agent row's `standing` says it.
        #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
        pub standing: Option<String>,
    }

    fn has_sleep_reason<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<bool, D::Error> {
        Option::<String>::deserialize(deserializer).map(|reason| reason.is_some())
    }

    /// One top row of a group: an agent with its tree, or a sleeping
    /// conversation. Both stand in one order and fold together.
    #[derive(Clone, Debug, Eq, PartialEq, Serialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum GroupRow {
        Agent(Box<PhoneAgent>),
        Sleeping(PhoneSleepingSession),
    }

    impl GroupRow {
        /// The agents the row stands for: an agent and its tree, or one
        /// sleeping conversation.
        fn agents(&self) -> usize {
            match self {
                Self::Agent(agent) => agent.agents(),
                Self::Sleeping(_) => 1,
            }
        }

        /// Whether the row is asleep, for the fold's "잠든 것 N 포함".
        fn asleep(&self) -> bool {
            match self {
                Self::Agent(agent) => agent.mark == "asleep",
                Self::Sleeping(_) => true,
            }
        }
    }

    /// One group of top rows. `count` is every top row of the group, the
    /// folded ones too (PRD mobile-companion-ui B5); `rows` are the first few
    /// in recency order and `more` the rest, behind the group's "더 보기 N".
    #[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
    pub struct Group {
        pub group: String,
        pub count: usize,
        pub rows: Vec<GroupRow>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub more: Vec<GroupRow>,
        /// How many of `more` are asleep.
        #[serde(skip_serializing_if = "is_zero_usize")]
        pub more_asleep: usize,
    }

    /// A machine the phone's list draws: the Mac it is paired with and every
    /// device that Mac reaches (PRD mobile-companion-ui B8, B9).
    #[derive(Clone, Debug, Eq, PartialEq, Serialize)]
    pub struct PhoneDevice {
        pub device_id: String,
        /// The device's name; `None` for the paired Mac, which the phone names.
        pub label: Option<String>,
        /// The paired Mac itself.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        pub local: bool,
        pub connected: bool,
        /// Its top rows in 내 차례 and in 작업 중, which add up across
        /// devices to the groups' counts.
        pub needs_you: usize,
        pub working: usize,
        /// How the core reaches the device, which the phone's device row
        /// marks as the desktop's does; absent on the paired Mac, and from a
        /// Mac before it, which the phone reads as no mark.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub link: Option<DeviceLink>,
    }

    /// How the core reaches a device it lists: the device's registration
    /// (`LinkOrigin`) as its navigator row tells it.
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum DeviceLink {
        /// The core dials it over SSH (`ssh_alias`).
        Ssh,
        /// A WSL distribution of the PC the core runs on (`wsl_distro`).
        Wsl,
        /// Another machine that runs Hide and paired with this one
        /// (`peer_key`).
        Peer,
        /// Its own node dials this core over the operator's SSH login
        /// (`dials_in`).
        Inbound,
    }

    impl DeviceLink {
        /// The way a navigator device row says it is reached, or `None` for a
        /// row that names none (the core's own).
        fn of(device: &Value) -> Option<Self> {
            let named = |field: &str| device.get(field).and_then(Value::as_str).is_some();
            if named("wsl_distro") {
                Some(Self::Wsl)
            } else if named("peer_key") {
                Some(Self::Peer)
            } else if named("ssh_alias") {
                Some(Self::Ssh)
            } else if device.get("dials_in").and_then(Value::as_bool) == Some(true) {
                Some(Self::Inbound)
            } else {
                None
            }
        }
    }

    #[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
    pub struct Projection {
        pub groups: Vec<Group>,
        /// The rows no task of the core holds, so neither the desktop's
        /// 태스크 list nor the phone's lists them; kept, with their children,
        /// so a notice or a detail still finds them.
        #[serde(skip)]
        pub off_list: Vec<PhoneAgent>,
        pub devices: Vec<PhoneDevice>,
        /// The core's explicit interface language (`ui_state.interface_language`)
        /// as stored, or `None` when the operator follows the system. The phone
        /// resolves the value; it is part of the projection so a change republishes
        /// the frame like any other change.
        pub interface_language: Option<String>,
        /// The core's color theme (`ui_state.color_theme`) as published, so
        /// the phone draws the operator's palette (hide-color-theme D-12);
        /// the phone reads anything but `neutral` as Hide.
        pub color_theme: Option<String>,
        /// The operator's copies of built-in agents
        /// (`status.agent_definitions.copies`), so the phone draws a copy's
        /// row with its base's mark under its own name (ADR 0018).
        pub agent_copies: Vec<crate::CopiedDefinitionSnapshot>,
    }

    impl Projection {
        /// Every agent of the list, a parent before its children, shown or
        /// folded.
        pub fn agents(&self) -> impl Iterator<Item = &PhoneAgent> {
            let mut all = Vec::new();
            for row in self
                .groups
                .iter()
                .flat_map(|group| group.rows.iter().chain(&group.more))
            {
                if let GroupRow::Agent(agent) = row {
                    agent.visit(&mut all);
                }
            }
            for agent in &self.off_list {
                agent.visit(&mut all);
            }
            all.into_iter()
        }

        pub fn find(&self, key: &AgentKey) -> Option<&PhoneAgent> {
            self.agents()
                .find(|agent| agent.device_id == key.device_id && agent.pane_id == key.pane_id)
        }

        pub fn sleeping(&self, id: &SleepId) -> Option<&PhoneSleepingSession> {
            self.groups
                .iter()
                .flat_map(|group| group.rows.iter().chain(&group.more))
                .find_map(|row| match row {
                    GroupRow::Sleeping(session) if &session.sleep_id == id => Some(session),
                    _ => None,
                })
        }
    }

    fn is_zero(value: &u64) -> bool {
        *value == 0
    }

    fn is_zero_usize(value: &usize) -> bool {
        *value == 0
    }

    /// The groups one `agents` frame carries and how many agents it left out.
    #[derive(Debug)]
    pub struct WireGroups<'a> {
        pub groups: Cow<'a, [Group]>,
        pub omitted: usize,
    }

    impl Projection {
        /// The groups as one `agents` frame carries them, within the frame's
        /// list budget beside its devices. The projection itself stays whole,
        /// for the notices and the lookups; only the frame's copy leaves rows
        /// out. A group's `count` stays the true total.
        pub fn wire(&self) -> WireGroups<'_> {
            let beside = wire_len(&self.devices)
                + wire_len(&self.interface_language)
                + wire_len(&self.color_theme)
                + wire_len(&self.agent_copies);
            let room = LIST_BUDGET.saturating_sub(beside);
            fit_groups(&self.groups, room)
        }
    }

    /// Keeps `groups` within `room` bytes of JSON. Every other group loses
    /// its rows before 내 차례 loses one, since a row there waits on the
    /// operator; inside each part, what the phone shows last goes first:
    /// folded top rows, then the children of the rows left, then shown top
    /// rows, each the oldest first and group by group from the end of the
    /// drawing order.
    fn fit_groups(groups: &[Group], room: usize) -> WireGroups<'_> {
        let total = wire_len(groups);
        if total <= room {
            return WireGroups {
                groups: Cow::Borrowed(groups),
                omitted: 0,
            };
        }
        let mut groups = groups.to_vec();
        let mut over = total - room;
        let mut omitted = 0;
        for asking in [false, true] {
            let part = groups
                .iter_mut()
                .rev()
                .filter(|group| (group.group == "needs_you") == asking);
            shed_groups(part, &mut over, &mut omitted);
        }
        for group in &mut groups {
            group.more_asleep = group.more.iter().filter(|row| row.asleep()).count();
        }
        WireGroups {
            groups: Cow::Owned(groups),
            omitted,
        }
    }

    /// The three passes of `fit_groups` over one part of the groups, given
    /// from the end of the drawing order.
    fn shed_groups<'a>(
        groups: impl Iterator<Item = &'a mut Group>,
        over: &mut usize,
        omitted: &mut usize,
    ) {
        let mut groups: Vec<&mut Group> = groups.collect();
        for group in &mut groups {
            shed(&mut group.more, over, omitted, GroupRow::agents);
        }
        for group in &mut groups {
            for row in group.rows.iter_mut().chain(&mut group.more).rev() {
                if let GroupRow::Agent(agent) = row {
                    shed(&mut agent.more_children, over, omitted, PhoneAgent::agents);
                    shed(&mut agent.children, over, omitted, PhoneAgent::agents);
                }
            }
        }
        for group in &mut groups {
            shed(&mut group.rows, over, omitted, GroupRow::agents);
        }
    }

    /// Drops the last items of `list` until `over` bytes are paid, counting
    /// each one's agents in `omitted`. An item takes its comma with it while
    /// others stay; the last one leaves an empty list, or none at all for a
    /// list that is not sent empty, so the count never falls short.
    fn shed<T: Serialize>(
        list: &mut Vec<T>,
        over: &mut usize,
        omitted: &mut usize,
        agents: fn(&T) -> usize,
    ) {
        while *over > 0 {
            let Some(item) = list.pop() else {
                return;
            };
            let comma = usize::from(!list.is_empty());
            *over = over.saturating_sub(wire_len(&item) + comma);
            *omitted += agents(&item);
        }
    }

    /// A line's `subject` or a row's `ask_subject`, as the core wrote it.
    fn subject_of(subject: Option<&Value>) -> Option<AskSubject> {
        AskSubject::deserialize(subject?).ok()
    }

    /// The person's turn the row's own agent declared, as the question it
    /// asks (`SidebarAgentSnapshot::declared_human_turn`).
    fn declared_subject(agent: &Value) -> Option<AskSubject> {
        let declared = agent.get("declared_human_turn")?;
        Some(AskSubject::HumanTurn {
            id: declared.get("id")?.as_str()?.to_owned(),
            kind: serde_json::from_value(declared.get("kind")?.clone()).ok()?,
            place: declared.get("place")?.as_str()?.to_owned(),
            device: declared
                .get("device")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }

    fn str_of<'a>(value: &'a Value, field: &str) -> &'a str {
        value.get(field).and_then(Value::as_str).unwrap_or("")
    }

    /// The desktop sidebar's second-line rule (`sidebarLine`): a sleeping
    /// row has none unless the operator's turn outranks its moon (D-10), a
    /// waking, failed or unknown one says its state (status-marks B16, B31),
    /// else the core's line, except a quiet sentence, which no row draws at
    /// rest.
    fn line(agent: &Value) -> Option<Line> {
        match str_of(agent, "status_code") {
            "sleeping" if !matches!(str_of(agent, "mark"), "turn" | "look") => return None,
            "waking" | "sleep_failed" | "unknown" => {
                return Some(Line {
                    text: String::new(),
                    mode: "kept".to_owned(),
                    tone: "subtle",
                    pull_request: None,
                    pull_reference: None,
                    subject: None,
                });
            }
            _ => {}
        }
        let line = agent.pointer("/state/line")?;
        let mode = str_of(line, "mode");
        if mode.is_empty() || mode == "quiet" {
            return None;
        }
        let tone = match (mode, str_of(line.get("tone")?, "kind")) {
            ("request" | "checks_failed", _) => "warning",
            (_, "news") => "news",
            _ => "subtle",
        };
        let pull_request = line.get("pull_request").and_then(Value::as_u64);
        Some(Line {
            text: str_of(line, "text").trim().to_owned(),
            mode: mode.to_owned(),
            tone,
            pull_request,
            pull_reference: pull_request.and_then(|number| pull_reference(agent, number)),
            subject: subject_of(line.get("subject")),
        })
    }

    /// The reference of the row's own pull request `number`, as its list
    /// carries it; none when the row does not list it or carries none.
    fn pull_reference(agent: &Value, number: u64) -> Option<crate::code_host::ChangeRequestRef> {
        let listed = agent
            .pointer("/request/pull_requests")?
            .as_array()?
            .iter()
            .find(|pull| pull.get("number").and_then(Value::as_u64) == Some(number))?;
        serde_json::from_value(listed.get("reference")?.clone()).ok()
    }

    /// Where a pane works: its `project · branch` and the project alone.
    #[derive(Clone)]
    struct Place {
        place: String,
        project: String,
    }

    /// Each pane's place, from one device's workspaces, the way the
    /// desktop's `agentPlaces` walks them.
    fn places(workspaces: Option<&Value>) -> HashMap<String, Place> {
        let mut places = HashMap::new();
        for workspace in workspaces.and_then(Value::as_array).into_iter().flatten() {
            let label = str_of(workspace, "label");
            let checkouts = workspace
                .get("checkouts")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let folder = workspace.get("is_git").and_then(Value::as_bool) != Some(true)
                && checkouts.len() == 1;
            for checkout in checkouts {
                let place = if folder {
                    label.to_owned()
                } else {
                    let branch = checkout
                        .get("branch")
                        .and_then(Value::as_str)
                        .filter(|branch| !branch.is_empty())
                        .unwrap_or_else(|| str_of(checkout, "label"));
                    format!("{label} · {branch}")
                };
                let place = Place {
                    place,
                    project: label.to_owned(),
                };
                for tab in checkout
                    .get("tabs")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    for pane in tab
                        .get("panes")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(id) = pane.get("id").and_then(Value::as_str) {
                            places.entry(id.to_owned()).or_insert_with(|| place.clone());
                        }
                    }
                }
            }
        }
        places
    }

    fn roots(agents: &[Value]) -> HashMap<String, String> {
        let parents: HashMap<&str, &str> = agents
            .iter()
            .filter_map(|agent| {
                let pane = agent.get("pane_id").and_then(Value::as_str)?;
                let parent = agent
                    .get("lineage_parent_pane_id")
                    .and_then(Value::as_str)
                    .filter(|parent| !parent.is_empty())?;
                Some((pane, parent))
            })
            .collect();
        agents
            .iter()
            .filter_map(|agent| agent.get("pane_id").and_then(Value::as_str))
            .map(|pane| {
                let mut root = pane;
                // A lineage longer than the rows is a cycle; stop where it began.
                for _ in 0..agents.len() {
                    match parents.get(root) {
                        Some(parent) if *parent != pane => root = parent,
                        _ => break,
                    }
                }
                (pane.to_owned(), root.to_owned())
            })
            .collect()
    }

    fn rows(
        agents: &[Value],
        whose: crate::whose_work::Whose,
        device_id: &str,
        device_label: Option<&str>,
        places: &HashMap<String, Place>,
        out: &mut Vec<PhoneAgent>,
    ) {
        // The list is this core's phone list and the rows it judges a
        // notification for: what is not this core's work is in neither.
        let reach = whose.reach();
        if !reach.phone && !reach.notifies {
            return;
        }
        let roots = roots(agents);
        for agent in agents {
            let pane_id = str_of(agent, "pane_id");
            if pane_id.is_empty() {
                continue;
            }
            // The core's `listed_for_operator`, as the row publishes it: a row
            // Hide AI's home keeps is on the phone only while it is in Needs
            // You (PRD hide-ai-work-home B4); its detail stays reachable from there.
            if agent.get("unlisted").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let title = agent
                .get("identity_label")
                .and_then(Value::as_str)
                .filter(|title| !title.trim().is_empty())
                .unwrap_or(str_of(agent, "agent_kind"));
            let starred = agent.pointer("/revisit/starred").and_then(Value::as_bool) == Some(true);
            let read_ask = !starred
                && agent.pointer("/revisit/read_ask").and_then(Value::as_bool) == Some(true);
            // A task the operator put away (해결) asks nothing, whatever its
            // row still says: no notice follows it and none is held for it.
            let put_away = agent.get("resolved").is_some_and(|value| !value.is_null());
            // A to-do handed back stays in Needs You until the operator
            // answers, and is news no more once read (`RowState::quiet`).
            let quiet = agent.pointer("/state/quiet").and_then(Value::as_bool) == Some(true);
            let key = AgentKey::for_pane(device_id, pane_id);
            let keys = |at: &str| {
                let listed = agent.pointer(at).and_then(Value::as_array);
                let words = listed.into_iter().flatten().filter_map(Value::as_str);
                words.map(str::to_owned).collect()
            };
            out.push(PhoneAgent {
                device_id: key.device_id,
                pane_id: key.pane_id,
                root_pane_id: roots
                    .get(pane_id)
                    .cloned()
                    .unwrap_or_else(|| pane_id.to_owned()),
                // The row's own group; a top row's is its task's, set where
                // the list places it (`tree::groups`). Notices tell a View to
                // look at from the row's own ask by the group the row would
                // have without it (status-model.md, A View to look at).
                group: str_of(agent, "group").to_owned(),
                notice_group: if put_away || quiet {
                    "seen".to_owned()
                } else {
                    agent
                        .pointer("/look/group")
                        .and_then(Value::as_str)
                        .unwrap_or_else(|| str_of(agent, "group"))
                        .to_owned()
                },
                look: agent
                    .pointer("/look/label")
                    .and_then(Value::as_str)
                    .and_then(crate::agent_state::first_line_cut),
                read: read_ask,
                starred,
                tool: agent
                    .pointer("/tool/name")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                mark: str_of(agent, "mark").to_owned(),
                wait: agent.get("wait").and_then(Value::as_str).map(str::to_owned),
                descendants_working: agent
                    .pointer("/descendant_counts/working")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                background_left: agent
                    .get("background_left")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                children_left: agent
                    .get("children_left")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                subagents_left: agent
                    .get("subagents_left")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                asks_behind: agent
                    .get("asks_behind")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                open_asks: agent
                    .pointer("/open_asks/items")
                    .and_then(|items| Vec::<PhoneOpenAsk>::deserialize(items).ok())
                    .unwrap_or_default(),
                asking_session: agent.pointer("/open_asks/session").cloned().or_else(|| {
                    let session = agent.get("session_id")?.as_str()?;
                    Some(serde_json::json!({
                        "device_id": device_id, "agent": str_of(agent, "agent_kind"),
                        "session_id": session,
                    }))
                }),
                session: agent
                    .get("conversation")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                children_working: agent
                    .pointer("/direct_child_counts/working")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                subagents: agent.get("subagents").and_then(Value::as_u64).unwrap_or(0),
                subagent_rows: agent
                    .get("subagent_rows")
                    .and_then(|rows| {
                        Vec::<crate::model::SubagentRowSnapshot>::deserialize(rows).ok()
                    })
                    .unwrap_or_default()
                    .into_iter()
                    .take(super::lineage::SIBLINGS_SHOWN)
                    .collect(),
                wait_count: agent.get("wait_count").and_then(Value::as_u64).unwrap_or(0),
                wait_subagents: agent
                    .get("wait_subagents")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                unread: agent
                    .get("unread")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                emphasized: matches!(str_of(agent, "group"), "needs_you" | "done"),
                holds_notification: !put_away
                    && (matches!(str_of(agent, "group"), "needs_you" | "done")
                        || matches!(str_of(agent, "demand"), "question" | "approval" | "error")),
                agent_kind: str_of(agent, "agent_kind").to_owned(),
                title: title.to_owned(),
                place: places.get(pane_id).map(|place| place.place.clone()),
                project: places.get(pane_id).map(|place| place.project.clone()),
                device_label: device_label.map(str::to_owned),
                changed_at_unix_ms: agent.get("changed_at_unix_ms").and_then(Value::as_u64),
                request_since_unix_ms: agent
                    .pointer("/state/request_since")
                    .and_then(Value::as_u64),
                revisit_since_unix_ms: agent
                    .pointer("/revisit/since_unix_ms")
                    .and_then(Value::as_u64),
                standing: None,
                turn: agent
                    .get("turn")
                    .and_then(|turn| serde_json::from_value(turn.clone()).ok()),
                line: line(agent),
                ask: agent
                    .pointer("/state/ask")
                    .filter(|ask| ask.is_object())
                    .cloned(),
                detail: agent
                    .get("detail")
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned),
                // The person's turn the row leads with, its own or one a
                // descendant raised, is what its notice says (B13, B17).
                subject: match agent.pointer("/human_turn/own").and_then(Value::as_bool) {
                    Some(true) => declared_subject(agent),
                    Some(false) => agent
                        .get("raised")
                        .and_then(Value::as_array)
                        .and_then(|raised| raised.first())
                        .and_then(|lead| subject_of(lead.get("subject"))),
                    None => None,
                }
                // The ask the row leads with, when its wording is the ask's own
                // (a parent that did not answer its child): it leads whatever
                // question of the core is laid on the row behind it.
                .or_else(|| {
                    subject_of(agent.pointer("/state/ask/subject"))
                        .filter(|subject| matches!(subject, AskSubject::ChildUnanswered { .. }))
                })
                .or_else(|| subject_of(agent.get("ask_subject"))),
                human_turn: agent
                    .get("human_turn")
                    .filter(|lead| !lead.is_null())
                    .cloned(),
                user_turn: agent
                    .get("user_turn")
                    .filter(|fact| !fact.is_null())
                    .and_then(|fact| serde_json::from_value(fact.clone()).ok()),
                asked: agent
                    .get("asked")
                    .filter(|asked| !asked.is_null())
                    .and_then(|asked| serde_json::from_value(asked.clone()).ok()),
                human_turns: declared_subject(agent)
                    .into_iter()
                    .chain(
                        agent
                            .get("raised")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|ask| subject_of(ask.get("subject"))),
                    )
                    .filter_map(|subject| match &subject {
                        AskSubject::HumanTurn { id, .. } => Some((id.clone(), subject.clone())),
                        _ => None,
                    })
                    .collect(),
                ask_keys: keys("/state/ask_keys"),
                rest_keys: keys("/state/rest_keys"),
                quiet,
                working: agent.pointer("/turn/phase").and_then(Value::as_str) == Some("working"),
                status_code: str_of(agent, "status_code").to_owned(),
                demand: agent
                    .get("demand")
                    .and_then(Value::as_str)
                    .unwrap_or("none")
                    .to_owned(),
                sleep: agent
                    .get("sleep")
                    .and_then(|sleep| serde_json::from_value(sleep.clone()).ok()),
                descendants: Descendants::of(agent.get("descendant_counts")),
                children: Vec::new(),
                more_children: Vec::new(),
                children_open: false,
                delegated: agent
                    .get("delegated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                child_pane_ids: agent
                    .get("lineage_child_pane_ids")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                tree_rank: agent
                    .pointer("/state/tree_rank")
                    .and_then(Value::as_u64)
                    .and_then(|rank| u8::try_from(rank).ok())
                    .unwrap_or(u8::MAX),
            });
        }
    }

    /// The phone projection of a merged `rest` section; `node` is the core's own
    /// machine, whose agents the navigator lists.
    pub fn project(rest: &Value, node: &str) -> Projection {
        let mut agents = Vec::new();
        let local = rest
            .pointer("/navigator/agents")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let local_places = places(rest.pointer("/navigator/workspaces"));
        // Every row the navigator and a device's session list is work this
        // core answers for: the panes of another core's work on this machine
        // are in neither (`navigator.guest_panes`).
        rows(
            local,
            crate::whose_work::judge(node, node, node),
            node,
            None,
            &local_places,
            &mut agents,
        );
        let devices = rest
            .pointer("/navigator/devices")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut machines = vec![PhoneDevice {
            device_id: node.to_owned(),
            label: None,
            local: true,
            connected: true,
            needs_you: 0,
            working: 0,
            link: None,
        }];
        for status in rest
            .pointer("/status/remote")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let target = str_of(status, "target_id");
            let registered = devices.iter().find(|device| str_of(device, "id") == target);
            let label = registered
                .map(|device| str_of(device, "label"))
                .filter(|label| !label.is_empty())
                .unwrap_or(target);
            let connected = str_of(status, "state") == "connected";
            machines.push(PhoneDevice {
                device_id: target.to_owned(),
                label: Some(label.to_owned()),
                local: false,
                connected,
                needs_you: 0,
                working: 0,
                link: registered.and_then(DeviceLink::of),
            });
            if !connected {
                continue;
            }
            let session = status.get("session");
            let remote_agents = session
                .and_then(|session| session.get("agents"))
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let remote_places = places(session.and_then(|session| session.get("workspaces")));
            rows(
                remote_agents,
                crate::whose_work::judge(node, node, target),
                target,
                Some(label),
                &remote_places,
                &mut agents,
            );
        }
        let sleeping: Vec<PhoneSleepingSession> = rest
            .pointer("/navigator/sleeping_sessions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|value| {
                match serde_json::from_value::<PhoneSleepingSession>(value.clone()) {
                    Ok(row) if row.device_id == node => Some(row),
                    Ok(_) => None,
                    Err(_) => {
                        crate::diagnostic!(serde_json::json!({
                            "component": "mobile_phone", "kind": "sleep.projection_invalid",
                        }));
                        None
                    }
                }
            })
            .collect();
        let (groups, off_list) = tree::groups(agents, sleeping, &tree::Tasks::of(rest));
        for group in &groups {
            for row in group.rows.iter().chain(&group.more) {
                let GroupRow::Agent(agent) = row else {
                    continue;
                };
                let Some(machine) = machines
                    .iter_mut()
                    .find(|machine| machine.device_id == agent.device_id)
                else {
                    continue;
                };
                if group.group == "working" {
                    machine.working += 1;
                }
            }
        }
        // Each machine's 내 차례 is what the core's one notice list stands
        // there and the phone's 알림 tab counts, its missions', automations'
        // and Hide Bot's lines with its agents' (mission-135 peer), so the
        // machines' numbers add up to the tab's.
        for (device, kind) in phone_turns(rest) {
            if let Some(machine) = machines
                .iter_mut()
                .find(|machine| machine.device_id == device)
                && notice_table::row(kind).phone_tab.is_some()
            {
                machine.needs_you += 1;
            }
        }
        let interface_language = rest
            .pointer("/ui_state/interface_language")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let color_theme = rest
            .pointer("/ui_state/color_theme")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let agent_copies = match rest.pointer("/status/agent_definitions/copies") {
            None | Some(Value::Null) => Vec::new(),
            Some(copies) => serde_json::from_value(copies.clone()).unwrap_or_else(|_| {
                crate::diagnostic!(serde_json::json!({
                    "component": "mobile_phone", "kind": "agent_copies.projection_invalid",
                }));
                Vec::new()
            }),
        };
        Projection {
            groups,
            off_list,
            devices: machines,
            interface_language,
            color_theme,
            agent_copies,
        }
    }

    #[cfg(test)]
    mod wire_tests {
        use serde_json::{Value, json};

        use super::*;

        /// The most sleeping conversations the core keeps (`MAX_DORMANT_RECORDS`).
        const SLEEPING: usize = 256;

        fn agent(pane: &str, group: &str, activity: u64, extra: Value) -> Value {
            let long = "가".repeat(200);
            let mut value = json!({
                "pane_id": pane, "group": group, "mark": "going", "identity_label": format!("{pane} {long}"),
                "agent_kind": "claude", "status_code": "idle", "demand": "none",
                "last_activity": format!("{activity:013}"), "changed_at_unix_ms": activity,
                "state": {"tree_rank": 2, "line": {"text": long, "mode": "sentence", "tone": "subtle"}},
            });
            for (key, field) in extra.as_object().unwrap() {
                value[key] = field.clone();
            }
            value
        }

        /// A row's checks line reaches the phone with the reference its own
        /// list carries for that number, so the phone names a gitlab.com
        /// merge request `MR !12` (docs/ARCHITECTURE.md, Code hosts); a number
        /// the list does not carry sends no reference.
        #[test]
        fn a_checks_line_carries_the_rows_reference_for_its_number() {
            let reference = json!({
                "repository": {"host": "gitlab", "authority": "gitlab.com", "path": "acme/shop"},
                "number": 12, "key": "gitlab.com/acme/shop!12", "label": "!12",
                "url": "https://gitlab.com/acme/shop/-/merge_requests/12",
                "checks_url": "https://gitlab.com/acme/shop/-/merge_requests/12/pipelines",
                "files_url": "https://gitlab.com/acme/shop/-/merge_requests/12/diffs",
            });
            let row = |number: u64| {
                agent(
                    "w1:c",
                    "done",
                    1,
                    json!({
                        "state": {"tree_rank": 2, "line": {"text": "", "mode": "checks_passed", "tone": {"kind": "news"}, "pull_request": number}},
                        "request": {"pull_requests": [{"number": 12, "reference": reference}, {"number": 7}]},
                    }),
                )
            };
            let carried = line(&row(12)).unwrap();
            assert_eq!(
                (
                    carried.pull_request,
                    carried.pull_reference.map(|reference| reference.label)
                ),
                (Some(12), Some("!12".to_owned()))
            );
            assert_eq!(line(&row(7)).unwrap().pull_reference, None);
            assert_eq!(line(&row(40)).unwrap().pull_reference, None);
        }

        /// A phone keeps the copy of a conversation under the name it was sent
        /// with and draws it where a row says the same name, so the row's and
        /// the read session's are one function; neither says the session's id
        /// or its file's path, and a pane with no session yet says none.
        #[test]
        fn a_row_names_its_conversation_as_the_read_of_that_session_does() {
            let path = "/pi/sessions/2026-12-25.jsonl";
            let payload = serde_json::from_value(json!({"agents": [
                {"pane_id": "w1:p1", "agent": "pi", "agent_status": "idle", "state_change_seq": 1,
                 "lineage_session": crate::engine::tokens::session_digest(path)},
                {"pane_id": "w1:p2", "agent": "pi", "agent_status": "idle", "state_change_seq": 1},
            ]}))
            .unwrap();
            let agents = crate::sidebar::project_agents(payload).agents;
            let rows = agent_rows(&agents).unwrap();
            let projection = project(&json!({"navigator": {"agents": rows}}), "local");
            let named = |pane: &str| {
                let key = AgentKey::for_pane("local", pane);
                serde_json::to_value(projection.find(&key).unwrap()).unwrap()["session"].clone()
            };
            let name = conversation_name(path).unwrap();
            assert_eq!(named("w1:p1"), json!(name));
            assert_eq!(name.len(), 16);
            assert_ne!(
                conversation_name("/pi/sessions/2026-12-26.jsonl"),
                Some(name)
            );
            assert_eq!(named("w1:p2"), Value::Null);
        }

        /// 40 asking roots, a root with 60 delegated children, 140 more
        /// working, 160 seen, and the most sleeping conversations the core keeps.
        fn crowded() -> Value {
            let mut agents = Vec::new();
            for at in 0..40 {
                agents.push(agent(
                    &format!("w1:n{at}"),
                    "needs_you",
                    9_000 + at,
                    json!({}),
                ));
            }
            let kids: Vec<String> = (0..60).map(|at| format!("w1:k{at}")).collect();
            agents.push(agent(
                "w1:root",
                "working",
                8_999,
                json!({"lineage_child_pane_ids": kids}),
            ));
            for (at, kid) in kids.iter().enumerate() {
                agents.push(agent(kid, "working", 8_000 + at as u64, json!({"delegated": true, "lineage_parent_pane_id": "w1:root", "lineage_child_pane_ids": []})));
            }
            for at in 0..140 {
                agents.push(agent(
                    &format!("w1:w{at}"),
                    "working",
                    5_000 + at,
                    json!({}),
                ));
            }
            for at in 0..160 {
                agents.push(agent(&format!("w1:s{at}"), "seen", 1_000 + at, json!({})));
            }
            let sleeping: Vec<Value> = (0..SLEEPING as u64)
                .map(|at| json!({
                    "sleep_id": format!("sleep-{at:x}-1"), "node_id": "local", "kind": "pi",
                    "identity_label": "가".repeat(200), "group": "seen", "phase": "sleeping",
                    "since_unix_ms": at, "wake_available": true, "checking": false, "reason": null,
                }))
                .collect();
            json!({"navigator": {"agents": agents, "sleeping_sessions": sleeping}})
        }

        fn rows_of(groups: &[Group]) -> usize {
            groups
                .iter()
                .flat_map(|group| group.rows.iter().chain(&group.more))
                .map(GroupRow::agents)
                .sum()
        }

        #[test]
        fn a_crowded_list_fits_one_relay_message_and_counts_every_agent_it_leaves_out() {
            let projection = project(&tree::fixture::with_tasks(crowded()), "local");
            let total = rows_of(&projection.groups);
            assert_eq!(total, 40 + 61 + 140 + 160 + SLEEPING);
            assert!(
                wire_len(&projection.groups) > FRAME_LIMIT,
                "the fixture must overflow"
            );
            let wire = projection.wire();
            let frame = json!({
                "type": "agents", "groups": wire.groups, "omitted": wire.omitted,
                "devices": projection.devices, "interface_language": projection.interface_language,
                "color_theme": projection.color_theme,
            });
            let bytes = frame.to_string().len();
            assert!(bytes <= FRAME_LIMIT, "{bytes} bytes");
            assert!(wire.omitted > 0);
            assert_eq!(rows_of(&wire.groups) + wire.omitted, total);
            let asking = |groups: &[Group]| {
                groups
                    .iter()
                    .find(|group| group.group == "needs_you")
                    .map(|group| (group.count, group.rows.len() + group.more.len()))
            };
            assert_eq!(
                asking(&wire.groups),
                asking(&projection.groups),
                "내 차례 loses no row"
            );
            for (sent, whole) in wire.groups.iter().zip(&projection.groups) {
                assert_eq!(
                    sent.count, whole.count,
                    "a group's count stays the true total"
                );
                assert_eq!(
                    sent.more_asleep,
                    sent.more.iter().filter(|row| row.asleep()).count()
                );
            }
            assert_eq!(
                rows_of(&projection.groups),
                total,
                "the projection itself stays whole"
            );
        }

        #[test]
        fn every_other_row_goes_before_a_row_that_waits_on_the_operator() {
            // 300 asking roots, short enough to fit alone, and one working
            // root whose 200 resting children push the list over.
            let mut agents: Vec<Value> = (0..300)
                .map(|at| {
                    let mut row = agent(&format!("w1:n{at}"), "needs_you", 9_000 + at, json!({}));
                    row["identity_label"] = json!(format!("ask {at}"));
                    row["state"]["line"]["text"] = json!("?");
                    row
                })
                .collect();
            let kids: Vec<String> = (0..200).map(|at| format!("w1:k{at}")).collect();
            agents.push(agent(
                "w1:root",
                "working",
                8_999,
                json!({"lineage_child_pane_ids": kids}),
            ));
            for (at, kid) in kids.iter().enumerate() {
                agents.push(agent(kid, "seen", 1_000 + at as u64, json!({"delegated": true, "lineage_parent_pane_id": "w1:root", "lineage_child_pane_ids": []})));
            }
            let projection = project(
                &tree::fixture::with_tasks(json!({"navigator": {"agents": agents}})),
                "local",
            );
            assert!(
                wire_len(&projection.groups) > LIST_BUDGET,
                "the fixture must overflow"
            );
            let wire = projection.wire();
            let frame = json!({"type": "agents", "groups": wire.groups, "omitted": wire.omitted, "devices": projection.devices});
            assert!(frame.to_string().len() <= FRAME_LIMIT);
            assert!(wire.omitted > 0);
            let asking = wire
                .groups
                .iter()
                .find(|group| group.group == "needs_you")
                .unwrap();
            assert_eq!(
                asking.rows.len() + asking.more.len(),
                300,
                "no row waiting on the operator is left out"
            );
        }

        /// Mission-115 (stop-sync): a Claude turn that ended leaving a
        /// background shell rests the agent while its row waits on the shell
        /// (`state.working`), and the phone drew its working line and ■, which
        /// the core refused as nothing to stop. The phone's line is the
        /// turn's phase, whatever the row's other words say.
        #[test]
        fn a_resting_row_that_waits_on_a_background_task_is_not_at_work() {
            let phone_row = |phase: &str| {
                let row = agent(
                    "w1:p1",
                    "working",
                    1,
                    json!({
                        "activity": "working",
                        "state": {"working": true, "asking": false, "tree_rank": 2},
                        "turn": {"phase": phase, "left": {"background": 1, "children": 0, "subagents": 0}},
                    }),
                );
                project(&json!({"navigator": {"agents": [row]}}), "local")
                    .agents()
                    .next()
                    .unwrap()
                    .clone()
            };
            let working = |phase: &str| phone_row(phase).working;
            assert!(!working("waiting"));
            assert!(working("working"));
            assert!(!working("asking"));
            assert!(!working("resting"));
            // The row carries the turn itself, which a newer phone reads.
            let waiting = phone_row("waiting").turn.expect("the turn");
            assert_eq!(
                (waiting.phase, waiting.left.background),
                (crate::model::TurnPhase::Waiting, 1)
            );
        }

        #[test]
        fn a_list_within_the_budget_is_sent_as_it_is() {
            let projection = project(
                &tree::fixture::with_tasks(
                    json!({"navigator": {"agents": [agent("w1:p1", "working", 1, json!({}))]}}),
                ),
                "local",
            );
            assert_eq!(projection.groups.len(), 1);
            let wire = projection.wire();
            assert!(matches!(wire.groups, Cow::Borrowed(_)));
            assert_eq!(wire.omitted, 0);
        }
    }
}

#[cfg(test)]
mod scope_tests;

impl crate::model::DescendantCountsSnapshot {
    /// Whether any drawn count is above zero, so a row with descendants that
    /// are all merely ready wears no badge rather than an empty one.
    pub fn any_drawn(&self) -> bool {
        self.error + self.approval + self.question + self.working + self.done > 0
    }
}

/// Existing inactive-checkout exception, independent of Git and focus policy.
pub(crate) fn checkout_has_active_agents(summary: &crate::model::CheckoutAgentSummary) -> bool {
    summary.working > 0 || summary.needs_you > 0
}

/// Removal confirmation counts have the same activity rule on both devices.
pub(crate) fn sync_workspace_removals(
    workspaces: &mut [crate::model::WorkspaceSnapshot],
    agents: &[SidebarAgentSnapshot],
    local_only: bool,
) -> bool {
    let mut changed = false;
    let running = agents
        .iter()
        .filter(|agent| crate::agent_state::is_running(agent))
        .map(|agent| agent.pane_id.as_str())
        .collect::<std::collections::HashSet<_>>();
    for workspace in workspaces
        .iter_mut()
        .filter(|workspace| !local_only || workspace.remote_target_id.is_none())
    {
        let panes = workspace
            .checkouts
            .iter()
            .flat_map(|checkout| &checkout.tabs)
            .flat_map(|tab| &tab.panes);
        let mut removal = crate::model::WorkspaceRemovalGateSnapshot::default();
        for pane in panes {
            removal.pane_count += 1;
            if running.contains(pane.id.as_str()) {
                removal.running_agent_count += 1;
            }
        }
        if workspace.removal != removal {
            workspace.removal = removal;
            changed = true;
        }
    }
    changed
}

pub(crate) fn device_catalog_count(
    workspaces: &[crate::model::WorkspaceSnapshot],
    agents: &[SidebarAgentSnapshot],
    device: &str,
) -> u32 {
    agents
        .iter()
        .filter(|agent| {
            workspaces
                .iter()
                .filter(|w| w.device_id == device)
                .flat_map(|w| &w.checkouts)
                .flat_map(|c| &c.tabs)
                .flat_map(|t| &t.panes)
                .any(|p| p.id == agent.pane_id)
        })
        .count() as u32
}

/// The rail retains the remote session's last row count while disconnected.
pub(crate) fn remote_session_count(session: Option<&crate::model::RemoteSessionSnapshot>) -> u32 {
    session.map_or(0, |s| s.agents.len()).min(u32::MAX as usize) as u32
}
