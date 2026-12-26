// The automation form's values (PRD automations B4-B8, B26): what it opens
// on, the call a press sends, and which refusal a field shows. The core reads
// and refuses every value (`hide_core::automations::checked_*`); the form only
// holds what the operator typed and words the core's answer, with the two
// empty fields it can see for itself, so [만들기] waits for nothing to say so.

import type { AutomationCall } from "./automationCall";
import { BUILT_IN_PROFILE } from "./agentProfiles";
import { PROVIDER_KINDS, startKinds, type ProviderKind } from "./agentPicker";
import type { Automation, AutomationAgent, AutomationBot, AutomationDraftCard, AutomationMethod, AutomationNotify, AutomationOrigin, AutomationSchedule, AutomationUntil, AutomationWeekday, DeskAgentId } from "./snapshot";

/** The kinds the form edits; a bot automation's wait is made in its conversation, not in the form. */
export type ScheduleKind = Exclude<AutomationSchedule["kind"], "wait">;

/** Every schedule field the form keeps, so switching the kind back finds what was typed (B6); `date` is a once schedule's (`YYYY-MM-DD`), empty until one is picked. */
export type ScheduleDraft = { kind: ScheduleKind; time: string; days: AutomationWeekday[]; minutes: number; hours: number; expr: string; date: string };

/** What an automation runs (PRD bot-automation D-02): an agent in a folder, or a post in a bot's room. */
export type Runner = "agent" | "bot";

/**
 * A bot automation's fields (PRD bot-automation B1, B2, D-04, D-15): the bot, the agent, model and effort its posts take
 * (`pick`, null to follow the bot's settings: `봇 설정대로`), and a project's id (null to follow the bot's default project).
 */
export type BotFields = { id: string | null; pick: { agent: DeskAgentId; model: string | null; effort: string | null; /** The agent's profile by id, null for its built-in one (mission-132). */ profile: string | null } | null; project: string | null };

export type FormDraft = {
  name: string;
  task: string;
  runner: Runner;
  bot: BotFields;
  agent: { kind: ProviderKind; profile: string; model: string | null; effort: string | null };
  /** A project's folder; null works in the automation's own folder (B5). */
  folder: string | null;
  worktree: boolean;
  schedule: ScheduleDraft;
  /** A bot automation's check method (round-3 decision 26), which 고치기 opens beside 할 일: its line, its steps one per line, and its 못 봄 rule. */
  method: MethodDraft;
};

/** The check method's fields as typed: its steps one to a line. */
export type MethodDraft = { line: string; steps: string; miss: string };

const NO_METHOD: MethodDraft = { line: "", steps: "", miss: "" };

function methodDraft(method: AutomationMethod | undefined): MethodDraft {
  return method ? { line: method.line, steps: (method.steps ?? []).join("\n"), miss: method.miss ?? "" } : NO_METHOD;
}

/**
 * The check method the fields say, none while all three are empty; steps or a 못 봄 rule with no line are sent as they are,
 * which the core refuses under the field (`automation_method_invalid`) rather than the form dropping them.
 */
export function draftMethod(method: MethodDraft): AutomationMethod | null {
  const line = method.line.trim();
  const steps = method.steps.split("\n").map((step) => step.trim()).filter(Boolean);
  const miss = method.miss.trim();
  if (!line && steps.length === 0 && !miss) return null;
  return { line, ...(steps.length > 0 ? { steps } : {}), ...(miss ? { miss } : {}) };
}

const NEW_SCHEDULE: ScheduleDraft = { kind: "daily", time: "09:00", days: ["mon"], minutes: 30, hours: 1, expr: "0 9 * * 1-5", date: "" };

function scheduleDraft(schedule: AutomationSchedule): ScheduleDraft {
  switch (schedule.kind) {
    case "daily":
    case "weekdays":
      return { ...NEW_SCHEDULE, kind: schedule.kind, time: schedule.time };
    case "weekly":
      return { ...NEW_SCHEDULE, kind: "weekly", time: schedule.time, days: schedule.days };
    case "every_minutes":
      return { ...NEW_SCHEDULE, kind: "every_minutes", minutes: schedule.minutes };
    case "every_hours":
      return { ...NEW_SCHEDULE, kind: "every_hours", time: schedule.time, hours: schedule.hours };
    case "cron":
      return { ...NEW_SCHEDULE, kind: "cron", expr: schedule.expr };
    case "once":
      return { ...NEW_SCHEDULE, kind: "once", date: schedule.date, time: schedule.time };
    case "wait":
      return NEW_SCHEDULE;
  }
}

/**
 * The starting points the empty screen offers (PRD automations B2, B4): a
 * schedule the form opens on, with the name and task the screen words; the
 * operator reads, changes and makes it like any new automation.
 */
export type AutomationExample = "report" | "briefing" | "ci";
export const AUTOMATION_EXAMPLES: Record<AutomationExample, AutomationSchedule> = {
  report: { kind: "weekly", days: ["mon"], time: "09:00" },
  briefing: { kind: "weekdays", time: "09:00" },
  ci: { kind: "every_hours", hours: 6, time: "00:00" },
};
export const AUTOMATION_EXAMPLE_KEYS = Object.keys(AUTOMATION_EXAMPLES) as AutomationExample[];

/** A new automation's form opened on an example: the agent last chosen, the example's words and schedule. */
export function exampleDraft(example: AutomationExample, lastChoice: AutomationAgent | undefined, words: { name: string; task: string }): FormDraft {
  return { ...draftOf(null, lastChoice), name: words.name, task: words.task, schedule: scheduleDraft(AUTOMATION_EXAMPLES[example]) };
}

function agentDraft(agent: AutomationAgent | undefined): FormDraft["agent"] {
  const kind = startKinds().find((one) => one === agent?.kind) ?? PROVIDER_KINDS[0];
  if (!kind) throw new Error("No start adapter declared");
  // The last choice of another agent is not this one's (D-07).
  const same = kind === agent?.kind;
  return { kind, profile: (same && agent?.profile) || BUILT_IN_PROFILE, model: (same && agent?.model) || null, effort: (same && agent?.effort) || null };
}

const NO_BOT: BotFields = { id: null, pick: null, project: null };

function botFields(bot: AutomationBot): BotFields {
  const pick = bot.agent?.agent ? { agent: bot.agent.agent, model: bot.agent.model, effort: bot.agent.effort, profile: bot.agent.profile ?? null } : null;
  return { id: bot.id, pick, project: bot.project ?? null };
}

/**
 * A new automation's form opens on the agent last chosen (B4); an edit opens on the automation's own values (B26). A bot
 * automation's agent fields keep the agent last chosen, which a switch back to 에이전트 starts from.
 */
export function draftOf(automation: Automation | null, lastChoice: AutomationAgent | undefined): FormDraft {
  if (!automation) return { name: "", task: "", runner: "agent", bot: NO_BOT, agent: agentDraft(lastChoice), folder: null, worktree: false, schedule: NEW_SCHEDULE, method: NO_METHOD };
  const folder = automation.folder;
  return {
    name: automation.name,
    task: automation.task,
    runner: automation.bot ? "bot" : "agent",
    bot: automation.bot ? botFields(automation.bot) : NO_BOT,
    agent: agentDraft(automation.bot ? lastChoice : automation.agent),
    folder: folder && !folder.default ? folder.path : null,
    worktree: folder?.worktree ?? false,
    schedule: scheduleDraft(automation.schedule),
    method: methodDraft(automation.method),
  };
}

/** What registering a reply's draft card sends (round-3 카드): its lines as they stand now, and whether its first run goes at once. */
export type DraftRegistration = { card: AutomationDraftCard; schedule: AutomationSchedule; notify: AutomationNotify; until: AutomationUntil | null; runNow: boolean };

/** A draft's lines as they stand now, which its `고치기` fills the new automation's window with (decision 26); its 언제 null while still the blank. */
export type DraftValues = { card: AutomationDraftCard; schedule: AutomationSchedule | null; notify: AutomationNotify; until: AutomationUntil | null };

/** The one `add` that registers draft `origin`, from its card's `[등록]` and from the window its `고치기` opens alike; the same press again answers the same automation. */
export function draftAddCall({ card, schedule, notify, until, runNow }: DraftRegistration, origin: AutomationOrigin): Extract<AutomationCall, { call: "add" }> {
  return { call: "add", name: card.name, task: card.task, schedule, bot: card.bot, notify, until, method: card.method ?? null, run_now: runNow, card: origin };
}

/** The new automation's form a draft's `고치기` opens: the draft's name, task, bot and its 언제 (the form's own start while it is the blank). */
export function draftFormOf(values: DraftValues, lastChoice: AutomationAgent | undefined): FormDraft {
  return { ...draftOf(null, lastChoice), name: values.card.name, task: values.card.task, runner: "bot", bot: botFields(values.card.bot), schedule: values.schedule ? scheduleDraft(values.schedule) : NEW_SCHEDULE, method: methodDraft(values.card.method) };
}

/**
 * The draft registered from its window: the card with the window's name, task, bot and check method, the schedule as the window says,
 * or the card's own wait while the window's schedule is the one it opened on (the form makes no wait), its notify and end.
 */
export function draftRegistration(values: DraftValues, draft: FormDraft, runNow: boolean): DraftRegistration {
  const kept = values.schedule?.kind === "wait" && JSON.stringify(draftSchedule(draft.schedule)) === JSON.stringify(draftSchedule(NEW_SCHEDULE));
  const bot = draftBot(draft.bot) ?? values.card.bot;
  return { card: { ...values.card, name: draft.name.trim(), task: draft.task.trim(), bot, method: draftMethod(draft.method) ?? undefined }, schedule: kept ? values.schedule! : draftSchedule(draft.schedule), notify: values.notify, until: values.until, runNow };
}

/** A new automation's form opened from a bot's 개요 (PRD bot-automation B6): 실행할 것 = 봇, that bot. */
export function botDraftFor(bot: string, lastChoice: AutomationAgent | undefined): FormDraft {
  return { ...draftOf(null, lastChoice), runner: "bot", bot: { ...NO_BOT, id: bot } };
}

/** The bot fields as the core reads them (`hide_core::automations::BotRun`); none while no bot is chosen. */
export function draftBot(bot: BotFields): AutomationBot | null {
  if (bot.id === null) return null;
  return {
    id: bot.id,
    ...(bot.pick ? { agent: { agent: bot.pick.agent, model: bot.pick.model, effort: bot.pick.effort, ...(bot.pick.profile !== null ? { profile: bot.pick.profile } : {}) } } : {}),
    ...(bot.project !== null ? { project: bot.project } : {}),
  };
}

/** The schedule the fields say, in the shape the core reads (B6). */
export function draftSchedule(schedule: ScheduleDraft): AutomationSchedule {
  switch (schedule.kind) {
    case "daily":
    case "weekdays":
      return { kind: schedule.kind, time: schedule.time };
    case "weekly":
      return { kind: "weekly", days: schedule.days, time: schedule.time };
    case "every_minutes":
      return { kind: "every_minutes", minutes: schedule.minutes };
    case "every_hours":
      return { kind: "every_hours", hours: schedule.hours, time: schedule.time };
    case "cron":
      return { kind: "cron", expr: schedule.expr.trim() };
    case "once":
      return { kind: "once", date: schedule.date, time: schedule.time };
  }
}

/** The quick picks of a once schedule (mission-104 S-2): each fills the date this many days after today. */
export const ONCE_QUICK_DAYS = [1, 3, 7] as const;

/**
 * `2026-12-02`: the date `days` after `today` (`YYYY-MM-DD`, the machine's
 * own today), counted on the calendar so a day the clocks change on is one
 * day like any other. The form sends the absolute date; the core reads it.
 */
export function datePlus(today: string, days: number): string {
  const [year, month, day] = today.split("-").map(Number);
  return new Date(Date.UTC(year ?? 0, (month ?? 1) - 1, (day ?? 1) + days)).toISOString().slice(0, 10);
}

/** The agent as a run starts it: the built-in profile, the agent's own model and effort are sent as none. */
export function draftAgent(agent: FormDraft["agent"]): AutomationAgent {
  return {
    kind: agent.kind,
    ...(agent.profile !== BUILT_IN_PROFILE ? { profile: agent.profile } : {}),
    ...(agent.model ? { model: agent.model } : {}),
    ...(agent.effort ? { effort: agent.effort } : {}),
  };
}

/** The worktree box shows only for a Git project (B5), so a folder that is not one sends none. */
function worktreeOf(draft: FormDraft, git: boolean): boolean {
  return draft.folder !== null && git && draft.worktree;
}

/** `example`: the example the form started from, which only the usage statistics count. */
export function addCall(draft: FormDraft, git: boolean, runNow: boolean, example: AutomationExample | null = null): Extract<AutomationCall, { call: "add" }> {
  const runs = draft.runner === "bot" ? draftBot(draft.bot) : null;
  return {
    call: "add",
    name: draft.name.trim(),
    task: draft.task.trim(),
    schedule: draftSchedule(draft.schedule),
    ...(runs
      ? { bot: runs, ...(draftMethod(draft.method) ? { method: draftMethod(draft.method)! } : {}) }
      : { agent: draftAgent(draft.agent), ...(draft.folder !== null ? { folder: draft.folder } : {}), worktree: worktreeOf(draft, git) }),
    run_now: runNow,
    ...(example ? { example } : {}),
  };
}

/** An edit sends what changed and leaves the rest as it is (B26); none changed sends nothing. */
export function editCall(automation: Automation, draft: FormDraft, git: boolean): Extract<AutomationCall, { call: "edit" }> | null {
  const before = draftOf(automation, undefined);
  const changes: Extract<AutomationCall, { call: "edit" }> = { call: "edit", id: automation.id };
  if (draft.name.trim() !== automation.name) changes.name = draft.name.trim();
  if (draft.task.trim() !== automation.task) changes.task = draft.task.trim();
  const schedule = draftSchedule(draft.schedule);
  if (JSON.stringify(schedule) !== JSON.stringify(draftSchedule(before.schedule))) changes.schedule = schedule;
  // A bot automation sends its bot fields whole when they moved; one that becomes an agent automation again sends `bot: null`
  // with its agent and folder, which the core then reads as new (PRD bot-automation B4, B17).
  if (draft.runner === "bot") {
    const bot = draftBot(draft.bot);
    if (bot && (before.runner !== "bot" || JSON.stringify(bot) !== JSON.stringify(draftBot(before.bot)))) changes.bot = bot;
    const method = draftMethod(draft.method);
    if (JSON.stringify(method) !== JSON.stringify(draftMethod(before.method))) changes.method = method;
    return Object.keys(changes).length > 2 ? changes : null;
  }
  const back = before.runner === "bot";
  if (back) changes.bot = null;
  const agent = draftAgent(draft.agent);
  if (back || JSON.stringify(agent) !== JSON.stringify(draftAgent(before.agent))) changes.agent = agent;
  if (back ? draft.folder !== null : draft.folder !== before.folder) changes.folder = draft.folder;
  // The worktree is read again only when its fields moved: a folder the form no longer lists reads as no Git project, which no edit of the name may turn into a change.
  if (back || draft.folder !== before.folder || draft.worktree !== before.worktree) {
    const worktree = worktreeOf(draft, git);
    if (back ? worktree : worktree !== (automation.folder?.worktree ?? false)) changes.worktree = worktree;
  }
  return Object.keys(changes).length > 2 ? changes : null;
}

/** What the form refuses before asking the core: an empty name or task, or a bot automation with no bot (B7; PRD bot-automation B3). */
export function emptyField(draft: FormDraft): "automation_name_missing" | "automation_task_missing" | "automation_bot_unknown" | null {
  if (!draft.name.trim()) return "automation_name_missing";
  if (!draft.task.trim()) return "automation_task_missing";
  if (draft.runner === "bot" && draft.bot.id === null) return "automation_bot_unknown";
  return null;
}

/** Which field a refusal stands under: the schedule's codes under the schedule, the rest under the field they name, else above the buttons. */
export function refusalField(code: string): "name" | "task" | "agent" | "bot" | "project" | "folder" | "schedule" | "method" | "form" {
  if (code === "automation_method_invalid") return "method";
  if (code.startsWith("schedule_")) return "schedule";
  if (code.startsWith("automation_name_")) return "name";
  if (code.startsWith("automation_task_")) return "task";
  if (code === "automation_bot_unknown" || code === "automation_bot_off") return "bot";
  if (code === "automation_project_unknown") return "project";
  if (code === "automation_agent_unknown") return "agent";
  if (code === "automation_folder_unknown" || code === "automation_worktree_needs_git" || code === "automation_home_unknown") return "folder";
  return "form";
}

const REFUSAL_KEYS = {
  schedule_time_invalid: "automationScreen.refusal.schedule_time_invalid",
  schedule_days_missing: "automationScreen.refusal.schedule_days_missing",
  schedule_minutes_out_of_range: "automationScreen.refusal.schedule_minutes_out_of_range",
  schedule_hours_out_of_range: "automationScreen.refusal.schedule_hours_out_of_range",
  schedule_cron_invalid: "automationScreen.refusal.schedule_cron_invalid",
  schedule_too_often: "automationScreen.refusal.schedule_too_often",
  schedule_never: "automationScreen.refusal.schedule_never",
  schedule_once_past: "automationScreen.refusal.schedule_once_past",
  schedule_once_too_far: "automationScreen.refusal.schedule_once_too_far",
  schedule_date_invalid: "automationScreen.refusal.schedule_date_invalid",
  automation_name_missing: "automationScreen.refusal.automation_name_missing",
  automation_name_invalid: "automationScreen.refusal.automation_name_invalid",
  automation_name_taken: "automationScreen.refusal.automation_name_taken",
  automation_task_missing: "automationScreen.refusal.automation_task_missing",
  automation_task_too_long: "automationScreen.refusal.automation_task_too_long",
  automation_agent_unknown: "automationScreen.refusal.automation_agent_unknown",
  automation_folder_unknown: "automationScreen.refusal.automation_folder_unknown",
  automation_worktree_needs_git: "automationScreen.refusal.automation_worktree_needs_git",
  automation_home_unknown: "automationScreen.refusal.automation_home_unknown",
  automation_cap: "automationScreen.refusal.automation_cap",
  automation_bot_unknown: "automationScreen.refusal.automation_bot_unknown",
  automation_bot_off: "automationScreen.refusal.automation_bot_off",
  automation_project_unknown: "automationScreen.refusal.automation_project_unknown",
  automation_running: "automationScreen.refusal.automation_running",
  automation_method_invalid: "automationScreen.refusal.automation_method_invalid",
} as const;

/** The words of a refusal; a code the operator can do nothing about here reads as "not now". */
export function refusalKey(code: string): (typeof REFUSAL_KEYS)[keyof typeof REFUSAL_KEYS] | "automationScreen.refusal.other" {
  return Object.hasOwn(REFUSAL_KEYS, code) ? REFUSAL_KEYS[code as keyof typeof REFUSAL_KEYS] : "automationScreen.refusal.other";
}

/**
 * `~/hide/automations/<이름>-…`: the folder the core's preview names for an
 * automation with no folder (B5), under the root the section names, with the
 * home shortened to `~` on every system; any other path is shown whole.
 */
export function shownOwnFolder(root: string | undefined, path: string): string {
  if (!root || !path.startsWith(`${root}/`) || !/[\\/]hide[\\/]automations$/.test(root)) return path;
  return `~/hide/automations${path.slice(root.length)}`;
}
