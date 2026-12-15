//! A bot's last seven days (mission-134): what the sessions its threads
//! started on this machine cost, by day, model, project and thread, with
//! its threads, sessions, working time and missions, for its 개요's `최근
//! 7일` line and detail. A thread's own agent's session and the sessions its
//! line keeps (D-28) are the bot's roots; every session whose recorded
//! parents lead to a root is that root's, so a mission's Conductor a thread
//! started brings its workers and checkers. Each session counts once, in the
//! bot and thread of the first root above it. Built from the ledger
//! worker's session weeks, which are this machine's calls, as a project's
//! cost is; built on the runtime when the worker reports, the record's
//! parents or the missions move, or Desk's threads section does, reading no
//! file and running nothing. A thread keeps one session of its own agent: a
//! session that could not be loaded and was replaced leaves the week with
//! the calls it made, and nothing marks that.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;

use super::Runtime;
use crate::usage_ledger::project_cost::{DayCost, ModelCost, SessionWeeks, largest, left_short};
use crate::usage_ledger::tasks::lineage;
/// The costliest threads a bot's week names.
pub const THREAD_LIMIT: usize = 3;
/// The projects and models a bot's week names, costliest first.
pub const ROW_LIMIT: usize = 16;
/// The window a thread counts in: it moved in the last seven days.
const WEEK_MS: u64 = crate::usage_ledger::project_cost::DAYS as u64 * crate::usage_ledger::DAY_MS;

/// One kept thread of a bot, as the runtime reads it from Desk's lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BotThread {
    pub bot: String,
    pub number: u64,
    pub title: String,
    pub last_at_ms: u64,
    pub replies: u32,
    /// The sessions it started on this machine: its own agent's and the
    /// ones its line keeps.
    pub sessions: Vec<String>,
}

/// One mission as a bot's week reads it: its Conductor's session and
/// whether it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionFact {
    pub conductor: String,
    pub ended: bool,
}

/// A bot's seven days on the usage frame. Amounts are millionths of a
/// dollar; `partial`, `waiting`, `stale` and `limited` say what a project's
/// cost says, so the screen draws `≥` by the same rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BotWeek {
    pub bot: String,
    pub micro_usd: u64,
    pub tokens: u64,
    /// Oldest first, one per day of the seven, today last.
    pub days: Vec<DayCost>,
    /// Each model's priced amount, largest first, at most `ROW_LIMIT`.
    pub models: Vec<ModelCost>,
    /// The priced models past `ROW_LIMIT`, which `models` leaves out.
    pub models_more: u32,
    /// Each project's priced amount, largest first, at most `ROW_LIMIT`;
    /// `workspace_id` none is the calls outside every project.
    pub projects: Vec<BotProjectCost>,
    /// The priced projects past `ROW_LIMIT`, which `projects` leaves out.
    pub projects_more: u32,
    /// The costliest threads, at most `THREAD_LIMIT`.
    pub costly: Vec<BotThreadCost>,
    /// The bot's threads that moved in the seven days, and their replies.
    pub threads: u32,
    pub replies: u32,
    /// The bot's sessions that made a call in the seven days.
    pub sessions: u32,
    /// Their working time added up (`project_cost::WORK_GAP_MS`).
    pub worked_ms: u64,
    /// The missions whose Conductor is among those sessions, and how many of
    /// them ended.
    pub missions: u32,
    pub missions_ended: u32,
    pub unpriced_agents: Vec<String>,
    pub partial: bool,
    pub waiting: bool,
    pub stale: bool,
    pub limited: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BotProjectCost {
    pub workspace_id: Option<String>,
    pub micro_usd: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BotThreadCost {
    pub number: u64,
    pub title: String,
    pub micro_usd: u64,
    /// Some of its calls had no price: the amount is a lower bound.
    pub unpriced: bool,
}

/// Every bot's week from the session weeks, the bots' threads, the
/// recorded parents (session → parent session) and the missions. A bot
/// with no thread is not listed; one whose threads spent nothing is, with
/// its counts, so the screen tells a quiet week from one not read.
pub fn build(
    weeks: &SessionWeeks,
    threads: &[BotThread],
    parents: &HashMap<String, String>,
    missions: &[MissionFact],
    now: u64,
) -> Vec<BotWeek> {
    // Each root session's bot and thread: the first thread naming it.
    let mut roots: HashMap<&str, (&str, u64)> = HashMap::new();
    for thread in threads {
        for session in &thread.sessions {
            roots
                .entry(session.as_str())
                .or_insert((thread.bot.as_str(), thread.number));
        }
    }
    let mut bots: BTreeMap<&str, Gathered> = BTreeMap::new();
    for thread in threads {
        let bot = bots.entry(thread.bot.as_str()).or_default();
        if thread.last_at_ms.saturating_add(WEEK_MS) >= now {
            bot.week.threads += u32::from(thread.number < hide_kit::layout::DESK_CONVERSATION_BASE);
            bot.week.replies = bot.week.replies.saturating_add(thread.replies);
        }
    }
    let mut counted: HashSet<&str> = HashSet::new();
    for week in &weeks.weeks {
        if !counted.insert(week.session_id.as_str()) {
            continue;
        }
        let Some((bot, thread)) = root_of(&week.session_id, &roots, parents) else {
            continue;
        };
        let gathered = bots.entry(bot).or_default();
        gathered.sessions.insert(week.session_id.as_str());
        let into = &mut gathered.week;
        into.micro_usd = into.micro_usd.saturating_add(week.micro_usd);
        into.tokens = into.tokens.saturating_add(week.tokens);
        into.worked_ms = into.worked_ms.saturating_add(week.worked_ms);
        into.sessions += 1;
        into.partial |= week.partial;
        into.waiting |= week.waiting;
        into.stale |= week.stale;
        if week.unpriced {
            gathered.unpriced.insert(week.agent.as_str());
        }
        if week.micro_usd > 0 {
            gathered.priced.insert(week.agent.as_str());
        }
        gathered.days.resize(weeks.days.len(), 0);
        for (day, amount) in gathered.days.iter_mut().zip(&week.days) {
            *day = day.saturating_add(*amount);
        }
        for (model, amount) in &week.models {
            let sum = gathered
                .models
                .entry((week.agent.clone(), model.clone()))
                .or_default();
            *sum = sum.saturating_add(*amount);
        }
        for (project, amount) in &week.projects {
            let sum = gathered.projects.entry(project.clone()).or_default();
            *sum = sum.saturating_add(*amount);
        }
        let spent = gathered.threads.entry(thread).or_default();
        spent.0 = spent.0.saturating_add(week.micro_usd);
        spent.1 |= week.unpriced;
    }
    let titles: HashMap<u64, &str> = threads
        .iter()
        .map(|thread| (thread.number, thread.title.as_str()))
        .collect();
    bots.into_iter()
        .map(|(bot, gathered)| {
            let mut week = gathered.week;
            week.bot = bot.to_owned();
            week.limited = weeks.limited;
            week.days = weeks
                .days
                .iter()
                .enumerate()
                .map(|(index, date)| DayCost {
                    date: date.clone(),
                    micro_usd: gathered.days.get(index).copied().unwrap_or(0),
                })
                .collect();
            week.models_more = more(&gathered.models);
            week.models = largest(gathered.models, ROW_LIMIT, |(agent, model), micro_usd| {
                ModelCost {
                    agent,
                    model: (model != hide_session::usage::UNNAMED_MODEL).then_some(model),
                    micro_usd,
                }
            });
            week.projects_more = more(&gathered.projects);
            week.projects = largest(gathered.projects, ROW_LIMIT, |workspace_id, micro_usd| {
                BotProjectCost {
                    workspace_id,
                    micro_usd,
                }
            });
            let mut costly: Vec<BotThreadCost> = gathered
                .threads
                .into_iter()
                .filter(|(_, (micro_usd, _))| *micro_usd > 0)
                .map(|(number, (micro_usd, unpriced))| BotThreadCost {
                    number,
                    title: titles
                        .get(&number)
                        .map(|t| (*t).to_owned())
                        .unwrap_or_default(),
                    micro_usd,
                    unpriced,
                })
                .collect();
            costly.sort_by(|a, b| b.micro_usd.cmp(&a.micro_usd).then(a.number.cmp(&b.number)));
            costly.truncate(THREAD_LIMIT);
            week.costly = costly;
            for mission in missions {
                if gathered.sessions.contains(mission.conductor.as_str()) {
                    week.missions += 1;
                    week.missions_ended += u32::from(mission.ended);
                }
            }
            week.partial |= left_short(gathered.unpriced.iter().copied(), |agent| {
                gathered.priced.contains(agent)
            });
            week.unpriced_agents = gathered.unpriced.into_iter().map(str::to_owned).collect();
            week
        })
        .collect()
}

#[derive(Default)]
struct Gathered<'a> {
    week: BotWeek,
    sessions: HashSet<&'a str>,
    days: Vec<u64>,
    models: BTreeMap<(String, String), u64>,
    projects: BTreeMap<Option<String>, u64>,
    threads: BTreeMap<u64, (u64, bool)>,
    unpriced: BTreeSet<&'a str>,
    priced: BTreeSet<&'a str>,
}

/// The bot and thread of the first root at or above `session`, following
/// its recorded parents as a task's are.
fn root_of<'a>(
    session: &'a str,
    roots: &HashMap<&str, (&'a str, u64)>,
    parents: &'a HashMap<String, String>,
) -> Option<(&'a str, u64)> {
    lineage(session, |current| parents.get(current).map(String::as_str))
        .find_map(|current| roots.get(current).copied())
}

/// The nonzero amounts past the `ROW_LIMIT` a week names.
fn more<K>(amounts: &BTreeMap<K, u64>) -> u32 {
    let named = amounts.values().filter(|amount| **amount > 0).count();
    u32::try_from(named.saturating_sub(ROW_LIMIT)).unwrap_or(u32::MAX)
}

impl Runtime {
    /// Builds the bots' weeks again when Desk's threads section moved since
    /// the last build, so a new thread or reply is counted before the
    /// ledger's next report. One pointer compare when nothing moved.
    pub(super) fn refresh_bot_weeks(&mut self) {
        let threads = self.snapshot.desk_threads.as_ref();
        let same = match (threads, self.bot_weeks_threads.as_ref()) {
            (Some(now), Some(then)) => Arc::ptr_eq(now, then),
            (now, then) => now.is_none() && then.is_none(),
        };
        if same {
            return;
        }
        self.bot_weeks_threads = threads.cloned();
        self.publish_bot_weeks();
    }

    /// Builds every bot's week from the ledger's last session weeks and
    /// puts it on the usage frame; true when the frame changed. Nothing is
    /// published until the worker built the weeks once, so a week not read
    /// yet is not drawn as zero.
    pub(super) fn publish_bot_weeks(&mut self) -> bool {
        let Some(weeks) = self.ledger_sessions.clone() else {
            return false;
        };
        let threads = self.desk_bot_week_threads();
        let mut parents: HashMap<String, String> = HashMap::new();
        if let Some(summaries) = self.snapshot.link_summaries.as_ref() {
            for summary in summaries.projects.values() {
                for work in &summary.work {
                    if let Some(parent) = &work.parent {
                        parents
                            .entry(work.session.session_id.clone())
                            .or_insert_with(|| parent.session_id.clone());
                    }
                }
            }
        }
        let missions: Vec<MissionFact> = self
            .snapshot
            .missions
            .items
            .iter()
            .filter_map(|mission| {
                Some(MissionFact {
                    conductor: mission.conductor.session.as_ref()?.session_id.clone(),
                    ended: matches!(
                        mission.status,
                        crate::missions::MissionStatus::Done
                            | crate::missions::MissionStatus::Cancelled
                    ),
                })
            })
            .collect();
        let built = Some(Arc::new(build(
            &weeks,
            &threads,
            &parents,
            &missions,
            crate::links::now_ms(),
        )));
        let own = &mut self.snapshot.usage.nodes[0];
        if own.bots == built {
            return false;
        }
        own.bots = built;
        self.usage_edit += 1;
        true
    }
}

#[cfg(test)]
mod tests;
