// What an agent row shows, as pure rules over the core's row (PRD
// sidebar-agent-status D-05, B7-B9). The core decides the group, the mark, the
// read axis, the waiting state and the sentence; these rules decide only when
// a view draws the sentence and how the mark and badge are coloured, so the
// sidebar and any other list of agents (the Overview) cannot disagree.

import { accountName } from "./accountName";
import { agentProductName } from "./agentAdapters";
import { botStarter } from "./bots";
import { pullName } from "./codeHost";
import { hideAiWords } from "./hideAiOrigin";
import type { TFunction } from "i18next";
import { statusText } from "./agentStatus";
import { toneClass } from "./lineage";
import { askSubjectText } from "./askSubject";
import { humanTurnText } from "./humanTurn";
import type { AgentRow, AgentSleep, AgentStatusCode, AskSubject, AgentWait, ChangeRequestRef, HumanKind, LineMode, MarkCounts, RowMark, RowTurn, TabAgent } from "./snapshot";

/**
 * Why a row's second line is on screen at rest (the core's `RowLine::mode`).
 *
 * - `request`: the agent is asking the operator (question, approval) or is blocked;
 *   the line stays until the request is resolved, reading it does not end it.
 * - `news`: the row changed since the operator last looked; it goes once read.
 * - `waiting`: an in-progress row's sentence, or with no text its proven cause.
 * - `kept`: the work left or the unproven wait of a read stop, at rest and subdued.
 * - `quiet`: nothing to report; the line shows only on the selected or hovered
 *   row, where it is revealed in full.
 * - `vanished`: the work the agent was waiting for died with its process.
 * - `checks_passed`, `checks_failed`: the checks the row waited on ended.
 * The modes with no text are worded here, in the operator's language.
 */
export type { LineMode };

/** `look`: the line names the newest View to look at, and counts every one (PRD unseen-agent-views D-14). */
/** `pull_reference` is the line's pull request as its host named it, which the phone's line carries (`tally::Line`); the desktop finds it in the row's own list. */
export type RowLine = { text: string; mode: LineMode; pull_request?: number; pull_reference?: ChangeRequestRef | null; subject?: AskSubject; look?: number };

/** Whether the agent works: its turn's phase, the core's one answer; a Mac that predates the turn says it by the row's status. */
export function turnWorks(agent: { turn?: Pick<RowTurn, "phase"> | null; status_code: AgentStatusCode }): boolean {
  return agent.turn ? agent.turn.phase === "working" : agent.status_code === "working";
}

/** A row as a list draws its line when the View it opened rides a chip of its own, which names and counts it (operator decision 2026-11-23). */
export function withoutLook<T extends { look?: unknown }>(agent: T): Omit<T, "look"> {
  const rest: Partial<T> = { ...agent };
  delete rest.look;
  return rest as Omit<T, "look">;
}

/** The row's second line and why it shows, or null when the core gave it none. */
export function rowLine(agent: Pick<AgentRow, "state">): RowLine | null {
  const line = agent.state.line;
  return line ? { text: line.text, mode: line.mode, pull_request: line.pull_request, subject: line.subject } : null;
}

/**
 * The line a sidebar row draws (PRD sidebar-readability D-4, B4, B6): anything
 * but a quiet sentence, on one line from the moment it exists, so a pointer,
 * the keyboard or a selection never adds a line or grows the row. A quiet
 * sentence is read in the row's tooltip. A request with no sentence still
 * draws its word (B5). A sleeping row has no line, its moon and hover say it;
 * a waking or failed one says so on its line (status-marks B31).
 */
export function sidebarLine(agent: Pick<AgentRow, "state" | "status_code" | "mark" | "look">, { lookChip = false }: { lookChip?: boolean } = {}): RowLine | null {
  const own = stateLine(agent);
  if (own !== undefined) return own;
  if (agent.mark === "look" && agent.look) {
    if (!lookChip) return { text: agent.look.label, mode: "request", look: agent.look.count };
    // The View rides its own chip, so the line is the agent's own (operator decision 2026-11-23); the View's turn outranks
    // a request on it, an external tool's question, which is no line of the operator's (PRD hide-external-control B29).
    const line = rowLine(agent);
    return line && line.mode !== "quiet" && line.mode !== "request" ? line : null;
  }
  const line = rowLine(agent);
  if (line && line.mode !== "quiet") return line;
  return agent.state.asking ? { text: "", mode: "request" } : null;
}

/**
 * The line an agent's own state decides in every list, ahead of its
 * sentence: a sleeping row has none, its moon and hover say it, unless the
 * operator's turn outranks the moon (D-10) and its ask reads as any other; a
 * waking, a failed and an unknown row say their state (B16, B31). Undefined
 * when the state decides nothing.
 */
export function stateLine(agent: Pick<AgentRow, "status_code" | "mark">): RowLine | null | undefined {
  switch (agent.status_code) {
    case "sleeping":
      return agent.mark === "turn" || agent.mark === "look" ? undefined : null;
    case "waking":
    case "sleep_failed":
    case "unknown":
    case "starting":
      return { text: "", mode: "kept" };
    default:
      return undefined;
  }
}

/**
 * A tree row's line: a tree row is one line (B14), except a block's cause
 * (agent-blocked-state B2), a dimmed row's reason (B16), a waiting row's 대기
 * (status-marks B29) and a waking or failed sleep (B31).
 */
export function treeLine(agent: Pick<AgentRow, "state" | "status_code" | "mark">): RowLine | null {
  const line = sidebarLine(agent);
  if (!line) return null;
  return agent.status_code === "error" || stateLine(agent) || line.mode === "waiting" ? line : null;
}

/**
 * The line a session row draws as its second line, in every list of the sidebar (mission-132 ②): the
 * question while the row asks the operator (`request`, which stays until it is answered and dims once read),
 * the result while it waits to be read (`news`, the end of the checks it waited on, the work that vanished)
 * and is not at work again (a resumed session's unread result is its last turn's, not what it does now),
 * and nothing otherwise; what it works on, waits for or left is its hover's. A row whose own state decides its
 * line (`stateLine`: waking, a sleep that failed, starting, unknown) keeps it, since its mark alone cannot say
 * it, as a sleeping session's row says its wake (status-marks B16, B31).
 */
export function detailLine<L extends Pick<RowLine, "mode">>(agent: DetailAgent, line: L | null): L | null {
  if (!line) return null;
  if (line.mode === "request" || stateLine(agent)) return line;
  return RESULT_MODES.has(line.mode) && !agent.state.working ? line : null;
}

/** What `detailLine` reads of a row: its state's code and mark, and whether it works; the phone's row carries the same facts (`PhoneAgent`, `agentWorking`). */
export type DetailAgent = Pick<AgentRow, "status_code" | "mark"> & { state: Pick<AgentRow["state"], "working"> };

const RESULT_MODES: ReadonlySet<LineMode> = new Set<LineMode>(["news", "checks_passed", "checks_failed", "vanished"]);

/** What a finished turn left still running, as its line's tail: its background tasks (B27), the children still working under a root (`· 자식 N개 작업 중`) and the subagents its session still runs (`· 서브 N개 남음`), or null when none. */
export function leftTail(t: TFunction<"translation">, agent: LeftAgent): string | null {
  const background = agent.background_left ? t("agents.line.backgroundLeft", { count: agent.background_left }) : null;
  const children = agent.children_left ? t("agents.line.children", { count: agent.children_left }) : null;
  const subagents = agent.subagents_left ? t("agents.line.subagentsLeft", { count: agent.subagents_left }) : null;
  return [background, children, subagents].filter(Boolean).join(" · ") || null;
}

/** What a finished turn may have left running, which its line's tail counts. */
type LeftAgent = { background_left?: number | null; children_left?: number | null; subagents_left?: number | null };

/**
 * The questions the operator already read that still wait behind an unread
 * row's own news or block, `외 N건` at its line's end, as an ask counts the
 * others behind it (docs/status-model.md, A question still waiting); null
 * when none waits, which the core says for every read row.
 */
export function asksBehindTail(t: TFunction<"translation">, agent: { asks_behind?: number | null }): string | null {
  return agent.asks_behind ? t("agentSessions.moreAsks", { count: agent.asks_behind }) : null;
}

/** What a waiting row's word reads: what it waits on, how many, and how many of its own subagents it waits on beside its children, as the core counts them. */
export type WaitAgent = { wait?: AgentWait | null; wait_count?: number | null; wait_subagents?: number | null; turn?: Pick<RowTurn, "phase" | "left"> | null };

/** Status codes that lead a line as its word: what was asked, how a turn ended (D-04). */
const LEAD_WORDS = new Set<AgentStatusCode>(["error", "question", "approval", "done", "unfinished"]);

/** The status codes of an ask, whose request line names no verb. */
const ASK_CODES = new Set<AgentStatusCode>(["question", "approval"]);

/** The word that leads a row's line, or null when its status code is not one. */
export function leadWord(t: TFunction<"translation">, agent: Pick<AgentRow, "status_code">): string | null {
  return LEAD_WORDS.has(agent.status_code) ? statusText(t, agent.status_code) : null;
}

/** What `이어하기` calls where it goes: another agent by its name and its profile's, an account of the agent's own by the profile's alone. */
export function continueName(t: TFunction<"translation">, to: { agent?: string | null; to: string | null }): string {
  if (!to.agent) return to.to ?? t("agentProfiles.builtIn");
  return to.to ? `${agentProductName(to.agent)} ${to.to}` : agentProductName(to.agent);
}

/** Where an agent's conversation, or its work, moves to while it does, in place of anything else its row says; null while it stays. */
export function movingWords(t: TFunction<"translation">, stop: AgentRow["limit_stop"]): string | null {
  if (!stop?.moving) return null;
  return t(stop.moving.agent ? "agents.continue.movingAgent" : "agents.continue.moving", { name: continueName(t, stop.moving) });
}

/** What `lineText` reads off a row: a desktop row, or the phone's. */
export type LineAgent = WaitAgent & LeftAgent & { limit_stop?: AgentRow["limit_stop"]; asks_behind?: number | null; status_code: AgentStatusCode; look?: { count: number } | null; request?: { pull_requests: readonly { number: number; reference?: ChangeRequestRef | null }[] } | null };

/** The line's pull request as its host names it (`PR #12`, `MR !12`), by the reference the line or the row's own list carries. */
function linePull(agent: LineAgent, line: RowLine): string {
  const number = line.pull_request ?? 0;
  return pullName({ number, reference: line.pull_reference ?? agent.request?.pull_requests.find((pull) => pull.number === number)?.reference ?? null });
}

/**
 * A line in its three parts, so a narrow row cuts only the sentence: the word
 * that leads it, the sentence, and the background tasks a finished turn left
 * (`끝남 · … · 백그라운드 2`, status-marks B27) and the children still working under it
 * (`끝남 · … · 자식 2개 작업 중`). Empty parts are null.
 */
export type LineParts = { lead: string | null; text: string | null; tail: string | null };

/**
 * The sentence as a row draws it. A read row's news and a kept line lead with
 * their word (`일 남음 · …`, D-04), and so does a block (`막힘 · …`); a question,
 * an approval or a decision says only what is asked, since the row's turn mark and
 * the warning colour already say it is the operator's turn; a waiting in-progress
 * row leads with 대기 and says its sentence or, with none, the cause Hide
 * proved (B10, B29); the end of the checks a row waited on names the pull
 * request (B13). A View to look at leads with 볼 것 and names the newest, the
 * others counted in the tail a narrow row keeps, `볼 것 · login.ts · 외 2`; on
 * a row whose request outranks it, it ends the line as a count, `볼 것 1` (PRD
 * unseen-agent-views D-14, D-18).
 */
export function lineParts(t: TFunction<"translation">, agent: LineAgent, line: RowLine): LineParts {
  const word = leadWord(t, agent);
  const looks = line.look === undefined ? (agent.look ? t("agents.line.lookTail", { count: agent.look.count }) : null) : line.look > 1 ? t("agents.line.lookOthers", { count: line.look - 1 }) : null;
  const tail = [leftTail(t, agent), line.mode === "news" || line.mode === "request" ? asksBehindTail(t, agent) : null, looks].filter(Boolean).join(" · ") || null;
  const parts = (lead: string | null, text: string | null): LineParts => ({ lead, text: text || null, tail });
  const moving = movingWords(t, agent.limit_stop);
  if (moving) return parts(null, moving);
  switch (line.mode) {
    case "vanished":
      return parts(statusText(t, "stopped"), t("agents.line.vanished"));
    case "checks_passed":
      return parts(null, t("agents.line.checksPassed", { pull: linePull(agent, line) }));
    case "checks_failed":
      return parts(null, t("agents.line.checksFailed", { pull: linePull(agent, line) }));
    case "waiting":
      return parts(waitWord(t, agent), line.text || waitDetail(t, agent, line));
    case "kept":
      return parts(word ?? statusText(t, agent.status_code), line.text);
    case "request":
      if (line.look !== undefined) return parts(t("agents.mark.look"), line.text);
      if (line.subject) return parts(null, askSubjectText(t, line.subject));
      return parts(ASK_CODES.has(agent.status_code) ? null : word, line.text);
    case "news":
      return parts(word, line.text);
    case "quiet":
      return parts(null, line.text);
  }
}

/** The line as one string, its parts joined: what a tooltip, a phone row or a test reads. */
export function lineText(t: TFunction<"translation">, agent: LineAgent, line: RowLine): string {
  const { lead, text, tail } = lineParts(t, agent, line);
  return [lead, text, tail].filter(Boolean).join(" · ");
}

/**
 * What a waiting row's line leads with: what it waits for and how many,
 * `자식 2개 기다림`, `서브에이전트 3개 기다림`, `백그라운드 1개 기다림`, `답장 1개
 * 기다림` or `CI 기다림`, so 대기 never reads as waiting on the operator; children
 * and the row's own subagents together, `자식 1개 · 서브에이전트 2개 기다림`; the
 * background work the turn left beside a wait on children or subagents after it,
 * `서브에이전트 1개 기다림 · 백그라운드 1개 기다림`, the words the pane header says; with
 * no proven cause, `대기` (needs-you-cleanup D-14).
 */
export function waitWord(t: TFunction<"translation">, agent: WaitAgent): string {
  const { wait } = agent;
  if (!wait) return statusText(t, "waiting");
  const word = waitLead(t, wait, agent);
  // The background work the turn left beside what it waits on first, as the pane header says it (`turn.left`).
  const background = wait !== "background" && agent.turn?.phase === "waiting" ? agent.turn.left.background : 0;
  return background > 0 ? `${word} · ${t("agents.waitCount.background", { count: background })}` : word;
}

/** What a waiting row waits on first, with its count. */
function waitLead(t: TFunction<"translation">, wait: AgentWait, agent: WaitAgent): string {
  const count = agent.wait_count ?? 0;
  if (wait === "children" && count > 0 && agent.wait_subagents) return t("agents.wait.childrenAndSubagents", { children: count, subagents: agent.wait_subagents });
  if (wait !== "checks" && count > 0) return t(`agents.waitCount.${wait}`, { count });
  return t(`agents.wait.${wait}`);
}

/** The cause's detail a waiting row with no sentence says after its word (B10): the pull request its checks run on; null when the word says it all. */
function waitDetail(t: TFunction<"translation">, agent: LineAgent, line: RowLine): string | null {
  return agent.wait === "checks" && line.pull_request ? t("agents.line.pullRequest", { pull: linePull(agent, line) }) : null;
}

/** Whether the line is drawn without a pointer or selection on the row. */
export function lineShownAtRest(line: RowLine, selected: boolean): boolean {
  return line.mode !== "quiet" || selected;
}

/**
 * A session row's second line when nothing on it asks for the eye: the muted grey of line three, so the title alone
 * reads bright (operator decision 2026-12-06); every list that draws a session row takes it from here.
 */
export const QUIET_LINE_TONE = "text-muted-foreground";

/** The colour of a line: a request in its demand's colour, dimmed like its mark once read, news bright, failed checks in warning, a revealed or kept line quiet. */
export function lineTone(line: RowLine, agent: Pick<AgentRow, "state">): string {
  if (line.mode === "request") return toneClass(agent.state.chip_tone);
  if (line.mode === "checks_failed") return "text-warning";
  return line.mode === "news" || line.mode === "checks_passed" ? "text-foreground" : QUIET_LINE_TONE;
}

/**
 * A line's colour as its machine chose it for the rows it sends away (`tally.rs` `Line.tone`: a request or failed checks
 * `warning`, news `news`, else `subtle`), drawn by the rule `lineTone` draws a row's own line: what a phone's row and a
 * paired machine's row draw.
 */
export const TOLD_LINE_TONE = { warning: "text-warning", news: "text-foreground", subtle: QUIET_LINE_TONE } as const;

/** A task row's second line by its task state, in the task list: what asks for the operator in warning, the rest quiet. */
export function taskLineTone(state: string | null | undefined): string {
  return state === "needs_you" || state === "blocked" ? "text-warning" : QUIET_LINE_TONE;
}

/** The status mark's dimming: a read turn draws at the read-turn opacity (`StatusMark`'s `read`). */
export function markTone(agent: Pick<TabAgent, "state">): string {
  return agent.state.mark_tone.read ? "opacity-(--opacity-read-turn)" : "";
}

/** The name of a mark, in the operator's language: 내 차례, 볼 것, 진행 중, 읽을 것, 조용함, 재움. An unknown row has no mark to name. */
export function markName(t: TFunction<"translation">, mark: Exclude<RowMark, "unknown">): string {
  return t(`agents.mark.${mark}`);
}

/**
 * What a mark says on hover and in a row's accessible name (B3): the state,
 * then the word that leads its line, `내 차례 · 질문`, `읽을 것 · 일 남음`, or
 * the View to look at, `볼 것 · login.ts`. A
 * quiet row adds the word only when it says something (일 남음); a waiting row
 * names what it waits on, a delegated child's request its own word (질문,
 * 막힘); a working row names nothing more, its line says why. A row of unknown state
 * has no mark and says only `상태 모름`. A sleeping row says its
 * own words, `재움 · 열면 깨어남` (B31), and why when Hide slept it for
 * memory, `재움 · 메모리 부족 · 열면 깨어남`, and a finished turn with tasks left
 * adds them, `읽을 것 · 끝남 · 백그라운드 2개 남음` (B27), as it does the
 * children still working under it, `읽을 것 · 끝남 · 자식 2개 작업 중`. A person's turn names
 * the key and what it asks, `사람 차례 · 인증 · github.com/login`.
 */
export function markWords(t: TFunction<"translation">, agent: Pick<AgentRow, "mark" | "status_code" | "look"> & LeftAgent & WaitAgent & { human_turn?: { kind: HumanKind; place: string } | null; sleep?: Pick<AgentSleep, "cause"> | null }): string {
  // The key's name and what it asks, on the declaring row and its root (PRD ask-human B9).
  if (agent.human_turn && agent.mark !== "unknown") return [t("agents.human.mark"), humanTurnText(t, agent.human_turn)].join(" · ");
  if (agent.mark === "asleep") return agent.status_code === "sleeping" && agent.sleep?.cause ? t(`agents.sleepCause.${agent.sleep.cause}`) : statusText(t, agent.status_code);
  if (agent.mark === "look") return [markName(t, "look"), agent.look?.label].filter(Boolean).join(" · ");
  if (agent.mark === "unknown") return statusText(t, agent.status_code === "starting" ? "starting" : "unknown");
  const name = markName(t, agent.mark);
  const word = agent.mark === "going" ? null : agent.mark === "waiting" ? (!agent.wait && ASKING_WORDS.has(agent.status_code) ? statusText(t, agent.status_code) : waitWord(t, agent)) : agent.mark === "quiet" ? (agent.status_code === "unfinished" ? statusText(t, agent.status_code) : null) : agent.mark === "unread" && agent.status_code === "stopped" ? statusText(t, agent.status_code) : leadWord(t, agent);
  const left = agent.background_left ? t("agents.backgroundLeftWords", { count: agent.background_left }) : null;
  const children = agent.children_left ? t("agents.line.children", { count: agent.children_left }) : null;
  const subagents = agent.subagents_left ? t("agents.subagentsLeftWords", { count: agent.subagents_left }) : null;
  return [name, word, left, children, subagents].filter(Boolean).join(" · ");
}

/**
 * A mark in the task list's own words, the group a row with it stands in there: 내 차례 for a turn not read, 작업 중
 * for work in progress, 읽을 것 for a result to read, 쉬는 중 at rest or once its ask was read, and 잠듦 for one Hide put to
 * sleep; none for a mark of unknown state. A Hide Bot thread's session list says its sessions' states this way
 * (final.html ⑦, operator 2026-12-06), as short as the list's group heads.
 */
export function taskListWord(t: TFunction<"translation">, mark: RowMark | null, read: boolean): string | null {
  switch (mark) {
    case "turn":
      return t(read ? "taskLens.state.resting" : "taskLens.group.needs_you");
    case "going":
    case "waiting":
      return t("taskLens.group.working");
    case "done":
    case "unread":
    case "look":
      return t("taskLens.group.done");
    case "quiet":
      return t("taskLens.state.resting");
    case "asleep":
      return t("desk.job.sleeping");
    default:
      return null;
  }
}

/** A delegated child's own request, which waits on its parent's answer (B24): its word, 막힘 or 질문, says what it waits on. */
const ASKING_WORDS = new Set<AgentStatusCode>(["error", "question", "approval"]);

/** A row a surface draws dimmed with no mark: an agent the core marks unknown (B16). A disconnected device's rows are dimmed by their surface. */
export function rowDimmed(agent: Pick<AgentRow, "mark">): boolean {
  return agent.mark === "unknown";
}

/** A row the folded checkout still shows and the digits still number: it asks for the operator, and a resolved session rests however it ended. */
export function asksOperator(agent: Pick<AgentRow, "state" | "resolved">): boolean {
  return agent.state.needs_you && !agent.resolved;
}

/** A badge's counts: a project's or checkout's agents, or a parent's children. */
export type BadgeCounts = Partial<MarkCounts>;

/** One mark and count on a badge. */
export type BadgePart = { state: keyof MarkCounts; mark: RowMark; count: number };

const BADGE_ORDER: (keyof MarkCounts)[] = ["turn", "going", "done", "unread"];

/**
 * The badge's marks in the order whose move is next (B19): turn N, working N,
 * green dot N, plain dot N, zero states left out. A quiet agent, at rest, is
 * counted in none.
 */
export function badgeParts(counts: BadgeCounts | undefined): BadgePart[] {
  if (!counts) return [];
  return BADGE_ORDER.filter((state) => (counts[state] ?? 0) > 0).map((state) => ({ state, mark: state, count: counts[state] ?? 0 }));
}

/** The counts of several rows' agents added up, for the badge of a fold that holds them. */
export function sumMarks(counts: readonly (BadgeCounts | undefined)[]): BadgeCounts {
  const total: BadgeCounts = {};
  for (const row of counts) {
    for (const state of BADGE_ORDER) total[state] = (total[state] ?? 0) + (row?.[state] ?? 0);
  }
  return total;
}

/** A status badge in words, for the accessible name of the row it sits on: `내 차례 1개, 읽을 것 2개`. */
export function badgeWords(counts: BadgeCounts | undefined, t: TFunction<"translation">): string {
  return badgeParts(counts)
    .map((part) => t(`agents.count.${part.state}`, { count: part.count }))
    .join(", ");
}

/**
 * The branch chip: only a delegated row whose checkout differs from its
 * parent's carries one (B9). The core decides the difference and names the
 * checkout; a root's context in a group list has no checkout to differ from.
 */
export function branchChip(agent: Pick<AgentRow, "state">): string | null {
  return agent.state.branch_badge;
}

/**
 * The row's accessible name: title, the device and branch chips the row
 * shows, kind, status word, a letter waiting, then the sentence
 * (docs/status-model.md). The
 * row's visible text is hidden from assistive technology, so everything it
 * shows has to be here.
 */
/**
 * The agent's product name, and the account it runs in when that is not the
 * operator's default there (`Claude Code · work`): what the hover and the accessible
 * name say for a logo that wears the profile badge (PRD agent-profiles B17).
 */
export function agentWithProfile(t: TFunction<"translation">, agent: Pick<AgentRow, "agent_kind" | "profile"> & Partial<Pick<AgentRow, "tool">>): string {
  const product = agentProductName(agent.agent_kind);
  const named = agent.profile ? t("agentProfiles.agentWithProfile", { agent: product, profile: accountName(t, agent.profile) }) : product;
  // An agent a 전체-mode bot started is the operator's; its name says which bot started it, beside the bot's owl on its mark.
  const bot = botStarter(agent);
  return bot ? `${named} · ${t("common.bot.allStarted", { name: bot })}` : named;
}

export function rowAccessibleName(t: TFunction<"translation">, agent: AgentRow, device: string | null): string {
  return [agent.identity_label, recordWords(t,agent), agent.record_summary, device, branchChip(agent), agentWithProfile(t, agent), markWords(t, agent), hideAiWords(t, agent.hide_ai, undefined, agent.request?.pull_requests), waitingWords(t, agent), rowSentence(t, agent)].filter(Boolean).join(", ");
}

/** What waits on the row's pane, as its quiet envelope stands for it (`RowLetterMark`): letters, Hide's notices, or both; null with none. */
export function waitingWords(t: TFunction<"translation">, agent: Pick<AgentRow, "letters_waiting" | "notices_waiting">): string | null {
  const letters = (agent.letters_waiting ?? 0) > 0;
  const notices = (agent.notices_waiting ?? 0) > 0;
  if (letters && notices) return t("agents.lettersAndNoticesWaiting");
  if (notices) return t("agents.noticeWaiting");
  return letters ? t("agents.letterWaiting") : null;
}

export function recordPending(agent: Pick<AgentRow, "record_connection">): boolean {
  return agent.record_connection === "checking" || agent.record_connection === "unconfirmed";
}

export function recordWords(t: TFunction<"translation">, agent: Pick<AgentRow, "record_connection">): string | null {
  if (agent.record_connection === "checking") return t("agents.record.checking");
  if (agent.record_connection === "unconfirmed") return t("agents.record.unconfirmed");
  return null;
}

/**
 * The sentence a row's hover and accessible name end with: a waiting row's
 * whole line, so `대기 · …` tells it from a working dot without sight
 * (B29), else the agent's own sentence.
 */
export function rowSentence(t: TFunction<"translation">, agent: AgentRow): string | null {
  const line = rowLine(agent);
  if (line?.mode === "waiting" || line?.subject) return lineText(t, agent, line);
  return ownSentence(agent);
}

/** The agent's own sentence, what it says it does now (`detail`); blank is none. */
export function ownSentence(agent: Pick<AgentRow, "detail">): string | null {
  return agent.detail?.trim() || null;
}

/**
 * What a fork's mark says (PRD fork-operator-root B8, B9): the source by its title
 * while it still runs the conversation the fork came from, else that it came from
 * another pane. Null on a row that is not a fork.
 */
export function forkLabel(t: TFunction<"translation">, agent: Pick<AgentRow, "forked_from">): string | null {
  const source = agent.forked_from;
  if (!source) return null;
  return source.pane_id && source.label ? t("panes.fork.forkedFrom", { name: source.label }) : t("panes.fork.forked");
}

/** A row in a drawn agent tree: the row, its device, and how deep it sits under the root drawn above it. */
export type TreeRow = { agent: AgentRow; device: string | null; depth: number; descendants: number };

/**
 * `items` most urgent first by the core's sibling rank (`RowState::tree_rank`: asking or raised, waiting, working,
 * asleep, the rest), their own order among equals and an item with no rank last: a parent's children
 * (`childrenOf`) and the sessions one line of a list stands for (`urgentSessions`).
 */
export function byTreeRank<T>(items: readonly T[], rank: (item: T) => number | null): T[] {
  return items
    .map((item, index) => ({ item, index, rank: rank(item) ?? Number.POSITIVE_INFINITY }))
    .sort((a, b) => a.rank - b.rank || a.index - b.index)
    .map(({ item }) => item);
}
