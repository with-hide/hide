// The several-agents flow's world: one invented project with a lead agent at
// work, a docs agent in a tab of its own, and what happens when the learner
// runs more agents than one: a second terminal beside, a reviewer the lead is
// asked for in words (an agent of its own, in a tab of its own), the docs
// agent finishing into Unread while the reviewer asks into Needs You, the
// reviewer finishing and opening a file for the learner to look at (a View, the
// row's 볼 것, to read in Unread too), which opens beside it.
// Whatever words the learner sends the lead start the reviewer, since a
// practice understands no words; the reviewer's own turns end by themselves
// (`later`).

import type { ProjectTasksScope } from "../../agentScope";
import type { AgentRow, PaneHeader } from "../../snapshot";
import type { CoreEvent, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, deskSnapshot, focusedPane, panesOf, rowRequest, rowState, shellScreen, typed, typedText, viewedFileFrames, withViewedFile, type DeskModel, type PracticePane, type PracticePlace, type PracticeTab, type ViewedFile } from "./kit";

const PLACE: PracticePlace = { project: "hide-practice", label: "hide-practice", branch: "main" };
const ROOT = `/work/${PLACE.project}`;
const CHECKOUT = `${PLACE.project}:${PLACE.branch}`;
const MINUTE = 60_000;

export const LEAD = "lead";
export const DOCS = "docs";
export const REV = "rev";
const REVIEWER_TAB = "t3";

type Role = "lead" | "docs" | "rev";
const SESSION: Record<Role, string> = { lead: "practice-lead", docs: "practice-docs", rev: "practice-rev" };
const TITLE: Record<Role, string> = { lead: "Fix the checkout timeout", docs: "Update the API docs", rev: "Review the checkout fix" };

const roleOf = (pane: PracticePane): Role | null => (["lead", "docs", "rev"] as const).find((role) => SESSION[role] === pane.agent?.session_id) ?? null;
const paneOf = (model: AgentsModel, role: Role) => model.panes.find((pane) => roleOf(pane) === role) ?? null;

/**
 * Where the script stands: 0 before the learner's words to the lead, 1 the
 * reviewer started, 2 the docs agent finished, 3 the reviewer asking, 4 the
 * learner's answer given and the reviewer at work, 5 the reviewer finished with
 * a View to look at, 6 the View looked at.
 */
export type AgentsStage = 0 | 1 | 2 | 3 | 4 | 5 | 6;

/** How long each of the agents' own turns takes before the next stage, by the stage it ends. */
export const BEATS: Partial<Record<AgentsStage, number>> = { 1: 2200, 2: 2200, 4: 2800 };
const BEAT = "practice_beat";

export type AgentsModel = DeskModel & {
  stage: AgentsStage;
  /** When each stage began, which paces the next beat. */
  times: Partial<Record<AgentsStage, number>>;
  /** What the learner has typed into the prompt of `draftIn` and not sent yet. */
  draft: string;
  draftIn: string | null;
  /** What the learner said to the lead, and the answer they gave the reviewer. */
  said: string[];
  answer: string | null;
  /** The agent panes, the one the keyboard was in last first, as the core keeps them in `recent_places`. */
  recent: string[];
  /** Whether the learner opened the reviewer while it asked. */
  looked: boolean;
  /** Whether the reviewer's file is open in the lane's View, and the core's count of lane calls. */
  viewed: boolean;
  calls: number;
  /** The pane focus mode draws on the left, its View's chip having asked for it; null while the mode is off. */
  pair: string | null;
};

/** Whether a second pane stands beside the lead in its tab. */
export const besideLead = (model: AgentsModel) => {
  const lead = paneOf(model, "lead");
  const tab = lead && model.tabs.find((row) => panesOf(row.root).includes(lead.id));
  return tab ? panesOf(tab.root).length >= 2 : false;
};
const since = (model: AgentsModel, stage: AgentsStage) => model.times[stage] ?? Date.now();

// --- The desk ------------------------------------------------------------------------------

/** A pane's agent as the desk keeps it before the snapshot draws it: its role (the session) and whether closing it asks. */
function placeholder(role: Role, paneId: string, kind: string, confirm: boolean): AgentRow {
  return agent({ pane_id: paneId, identity_label: TITLE[role], agent_kind: kind, group: "working", mark: "going", status_code: "working", activity: "working", elapsed: "3m", session_id: SESSION[role], requires_close_confirmation: confirm });
}

function initial(): AgentsModel {
  const pane = (id: string, role: Role, kind: string, confirm: boolean): PracticePane => ({ id, title: TITLE[role], agent: placeholder(role, id, kind, confirm) });
  const tab = (id: string, paneId: string): PracticeTab => ({ id, name: null, root: { type: "pane", pane_id: paneId }, focused: paneId, zoomed: false });
  return {
    panes: [pane(LEAD, "lead", "claude", true), pane(DOCS, "docs", "codex", true)],
    tabs: [tab("t1", LEAD), tab("t2", DOCS)],
    groups: [{ id: null, name: null, tabs: ["t1", "t2"] }],
    selectedGroup: null, activeTab: "t1", nextId: 4, operations: [],
    stage: 0, times: { 0: Date.now() }, draft: "", draftIn: null, said: [], answer: null,
    recent: [LEAD, DOCS], looked: false, viewed: false, calls: 0, pair: null,
  };
}

/** The reviewer the lead starts: an agent of its own in a tab of its own, which Hide leaves behind the screen the learner is on. */
function startReviewer(model: AgentsModel): AgentsModel {
  const rev: PracticePane = { id: REV, title: TITLE.rev, agent: placeholder("rev", REV, "codex", false) };
  return {
    ...model,
    panes: [...model.panes, rev],
    tabs: [...model.tabs, { id: REVIEWER_TAB, name: null, root: { type: "pane", pane_id: REV }, focused: REV, zoomed: false }],
    groups: model.groups.map((group) => (group.id === null ? { ...group, tabs: [...group.tabs, REVIEWER_TAB] } : group)),
    recent: [...model.recent, REV],
  };
}

// --- The script ----------------------------------------------------------------------------

/** The model moved to `stage`, which begins now. */
const to = (model: AgentsModel, stage: AgentsStage): AgentsModel => ({ ...model, stage, times: { ...model.times, [stage]: Date.now() } });

/** The prompt of `paneId`, sent: the lead's first words start the reviewer, the reviewer's answer to its question lets it go on. */
function submit(model: AgentsModel, paneId: string): AgentsModel {
  const text = model.draft.trim();
  const cleared = { ...model, draft: "", draftIn: null };
  if (!text) return cleared;
  const role = roleOf(model.panes.find((pane) => pane.id === paneId)!);
  if (role === "lead" && model.stage === 0) return to({ ...startReviewer(cleared), said: [...model.said, text] }, 1);
  if (role === "rev" && model.stage === 3) return to({ ...cleared, answer: text }, 4);
  return role === "lead" ? { ...cleared, said: [...model.said, text] } : cleared;
}

/** The pane moved to the front of the recent order when it runs an agent. */
function visited(model: AgentsModel): AgentsModel {
  const pane = focusedPane(model);
  return model.recent.includes(pane) && model.recent[0] !== pane ? { ...model, recent: [pane, ...model.recent.filter((id) => id !== pane)] } : model;
}

function apply(model: AgentsModel, event: CoreEvent): AgentsModel | null {
  const p = event.payload;
  switch (event.kind) {
    case BEAT:
      return p.stage === model.stage + 1 && BEATS[model.stage] !== undefined ? to(model, p.stage as AgentsStage) : null;
    // Only the lead and, while it asks, the reviewer are talked to here; keys typed into another pane reach no one.
    case "key": {
      const id = String(p.pane_id);
      const pane = model.panes.find((row) => row.id === id);
      const role = pane && roleOf(pane);
      if (typeof p.bytes_base64 !== "string" || (role !== "lead" && role !== "rev")) return null;
      const base = model.draftIn === id ? model : { ...model, draft: "", draftIn: id };
      return typed(base, typedText({ bytes_base64: p.bytes_base64, paste: p.paste }), (one) => submit(one, id));
    }
    case "focus_pane": {
      const id = String(p.pane_id);
      const desk = applyDesk(model, event);
      const pane = model.panes.find((row) => row.id === id);
      if (!desk || !pane) return null;
      let next: AgentsModel = { ...model, ...desk };
      const role = roleOf(pane);
      if (role === "rev" && model.stage === 3) next = { ...next, looked: true };
      // Going to another pane takes focus mode with it, as the core's `follow_pair_focus` does.
      if (next.pair !== null) next = { ...next, pair: id };
      return visited(next);
    }
    // A View's chip enters focus mode on the agent that opened it with that View in front, which sees it (`pair_view`
    // with `bring_forward`, operator decision 2026-11-23); with no pane the mode ends.
    case "pair_view": {
      if (typeof p.pane_id !== "string") return model.pair === null ? null : { ...model, pair: null };
      const id = p.pane_id;
      const pane = model.panes.find((row) => row.id === id);
      const desk = pane && applyDesk(model, { kind: "focus_pane", payload: { pane_id: id, origin: "operator" } });
      if (!pane || !desk) return null;
      let next: AgentsModel = { ...model, ...desk, pair: id };
      if (roleOf(pane) === "rev" && model.stage === 5 && p.display_id === REVIEW_VIEW) next = to({ ...next, viewed: true, calls: model.calls + 1 }, 6);
      return visited(next);
    }
    case "focus_tab": {
      const desk = applyDesk(model, event);
      return desk ? visited({ ...model, ...desk }) : null;
    }
    // The lane put away takes the reviewer's file with it.
    case "workspace_view":
      return p.open === false && model.viewed ? { ...model, viewed: false } : null;
    default: {
      const desk = applyDesk(model, event);
      return desk && visited({ ...model, ...desk });
    }
  }
}

// --- The rows ------------------------------------------------------------------------------

const request = (role: Role, at: number, extra = {}) => rowRequest(TITLE[role], TITLE[role], at, null, extra);

/** The agent row of `role` in `paneId` at the model's stage, as the core would send it. */
function rowOf(model: AgentsModel, role: Role, paneId: string, nowMs: number): AgentRow {
  const stage = model.stage;
  const base = { pane_id: paneId, identity_label: TITLE[role], session_id: SESSION[role] };
  if (role === "lead") {
    return agent({ ...base, agent_kind: "claude", group: "working", mark: "going", status_code: "working", activity: "working", elapsed: "3m", requires_close_confirmation: true, state: rowState("working", true, nowMs - 3 * MINUTE), request: request("lead", nowMs - 3 * MINUTE) });
  }
  if (role === "docs") {
    const at = nowMs - 8 * MINUTE;
    return stage >= 2
      ? agent({ ...base, agent_kind: "codex", group: "done", mark: "done", status_code: "done", activity: "stopped", elapsed: "1m", state: rowState("done", true, at, { session: { group: "done", line: "The API docs are current", unfinished: false } }), request: request("docs", at, { end: "done", line: "The API docs are current" }) })
      : agent({ ...base, agent_kind: "codex", group: "working", mark: "going", status_code: "working", activity: "working", elapsed: "8m", requires_close_confirmation: true, state: rowState("working", true, at), request: request("docs", at) });
  }
  const at = since(model, 1);
  const common = { ...base, agent_kind: "codex", request: request("rev", at) };
  if (stage === 3) {
    const what = "Run the full test suite?";
    const asked = since(model, 3);
    // Opened, the question is read: it leaves Needs You and waits first among the resting tasks, its turn mark dimmed
    // (operator decision 2026-11-23).
    if (model.looked) {
      return agent({
        ...common, group: "seen", mark: "turn", status_code: "question", demand: "question", activity: "idle", elapsed: "2s",
        revisit: { starred: false, read_ask: true, since_unix_ms: asked },
        state: rowState("asking", true, asked, { attention: false, needs_you: false, title_emphasized: false, ask: { verb: "answer", what, more: 0 }, line: { text: what, mode: "request", tone: { kind: "warning", read: true } } }),
      });
    }
    return agent({ ...common, group: "needs_you", mark: "turn", status_code: "question", demand: "question", activity: "idle", unread: true, elapsed: "2s", state: rowState("asking", true, asked, { ask: { verb: "answer", what, more: 0 }, line: { text: what, mode: "request", tone: { kind: "warning", read: false } } }) });
  }
  // Finished with its notes open, it is something to read, never Needs You (operator decision 2026-12-03).
  if (stage === 5) {
    return agent({
      ...common, group: "done", mark: "look", status_code: "done", activity: "stopped", unread: true, elapsed: "3s",
      state: rowState("look", true, since(model, 5)),
      look: { group: "done", count: 1, view_id: REVIEW_VIEW, label: REVIEW_FILE, workspace_id: PLACE.project, checkout_id: CHECKOUT },
    });
  }
  if (stage === 6) return agent({ ...common, group: "seen", mark: "quiet", status_code: "done", activity: "stopped", elapsed: "10s", state: rowState("quiet", true, since(model, 6)) });
  return agent({ ...common, group: "working", mark: "going", status_code: "working", activity: "working", elapsed: "1m", state: rowState("working", true, at) });
}

/** The id the desk gives the reviewer's file (`withViewedFile`), which its row's `look` names. */
const REVIEW_VIEW = "view1";
const REVIEW_FILE = "review-notes.md";
const REVIEW_PATH = `${ROOT}/${REVIEW_FILE}`;

/** What each pane's head says on its second row. */
function headerOf(model: AgentsModel, role: Role | null): PaneHeader {
  if (role === "lead") return { working: true, notice: null, band: null, request: { text: TITLE.lead, images: 0 }, progress: "Editing src/payment/timeout.ts" };
  if (role === "docs") {
    return model.stage >= 2
      ? { working: false, notice: null, band: null, request: { text: TITLE.docs, images: 0 }, finished: true, progress: "The API docs are current" }
      : { working: true, notice: null, band: null, request: { text: TITLE.docs, images: 0 }, progress: "Writing docs/api.md" };
  }
  if (role === "rev") {
    if (model.stage === 3) return { working: false, notice: null, band: { kind: "answer", reason: "Run the full test suite?", since_unix_ms: since(model, 3), read: model.looked, action: null, more: 0 }, request: { text: TITLE.rev, images: 0 }, progress: null };
    if (model.stage >= 5) return { working: false, notice: null, band: null, request: { text: TITLE.rev, images: 0 }, finished: true, progress: "The review notes are ready" };
    return { working: true, notice: null, band: null, request: { text: TITLE.rev, images: 0 }, progress: "Reading src/payment/timeout.ts" };
  }
  return { working: false, notice: null, band: null, progress: null };
}

/** The tasks the list shows, in the core's order: the operator's turn first. */
function tasks(model: AgentsModel, nowMs: number): ProjectTasksScope {
  const at = (minutes: number) => new Date(nowMs - minutes * MINUTE).toISOString();
  const card = (role: Role, state: "needs_you" | "working" | "done" | "resting", minutes: number, extra: { read?: true } = {}) => {
    const pane = paneOf(model, role);
    return pane ? [{ root: pane.id, state, group: state, members: [pane.id], checkouts: [CHECKOUT], recency: at(minutes), stage: 1 as const, ...extra }] : [];
  };
  const stage = model.stage;
  const rev = stage === 3 ? (model.looked ? card("rev", "resting", 0, { read: true }) : card("rev", "needs_you", 0)) : stage === 5 ? card("rev", "done", 0) : stage === 6 ? card("rev", "resting", 0) : card("rev", "working", 1);
  const docs = card("docs", stage >= 2 ? "done" : "working", stage >= 2 ? 1 : 8);
  const cards = [...rev.filter((one) => one.state === "needs_you"), ...card("lead", "working", 3), ...rev.filter((one) => one.state !== "needs_you"), ...docs];
  return { cards, needs_you: cards.filter((one) => one.state === "needs_you").length, recency: at(0) };
}

// --- The reviewer's file --------------------------------------------------------------------

const NOTES = [
  "# Review of the checkout fix",
  "",
  "- The timeout now reads from settings, as asked.",
  "- A slow card still has no test. Add one before merging.",
  "",
].join("\n");

const REVIEW: ViewedFile = { path: REVIEW_PATH, label: REVIEW_FILE, contents: NOTES, workspaceId: PLACE.project, checkoutId: CHECKOUT };

/** The lane as the core draws it, with the reviewer's notes as the View's one display. */
function viewOf(model: AgentsModel, view: NonNullable<WorldSnapshot["rest"]["workspace_view"]>): NonNullable<WorldSnapshot["rest"]["workspace_view"]> {
  const lane = { ...view, open: model.viewed, lane_called: model.calls, lane_calls: model.calls, lane_called_side: "view" as const };
  const desk = model.viewed ? withViewedFile(lane, REVIEW) : lane;
  // Focus mode draws its pane beside the desk while the reviewer's file is on it, and alone otherwise (D-53).
  const tab = model.pair === null ? undefined : model.tabs.find((row) => panesOf(row.root).includes(model.pair!));
  if (!tab || model.pair === null) return desk;
  const shown = model.viewed && roleOf(model.panes.find((row) => row.id === model.pair)!) === "rev";
  return {
    ...desk,
    tray: { ...desk.tray, pair: { tab_id: tab.id, pane_id: model.pair, alone: !shown, shown: shown ? 1 : 0, folded: [] } },
    pair_mode: { on: true },
    panes_with_views: shown ? [model.pair] : [],
  };
}

// --- The snapshot --------------------------------------------------------------------------

function snapshot(model: AgentsModel, nowMs: number): WorldSnapshot {
  const rows: Record<string, AgentRow> = {};
  const headers: Record<string, PaneHeader> = {};
  for (const pane of model.panes) {
    const role = roleOf(pane);
    headers[pane.id] = headerOf(model, role);
    if (role) rows[pane.id] = rowOf(model, role, pane.id, nowMs);
  }
  const desk: DeskModel = { ...model, panes: model.panes.map((pane) => ({ ...pane, agent: rows[pane.id] ?? null })) };
  const drawn = deskSnapshot([{ place: PLACE, model: desk }], PLACE.project, nowMs);
  const navigator = drawn.rest.navigator!;
  const scope = { ...navigator.devices![0]!.agent_scope, tasks: tasks(model, nowMs) };
  return {
    ...drawn,
    rest: {
      ...drawn.rest,
      navigator: { ...navigator, devices: navigator.devices!.map((device) => ({ ...device, agent_scope: scope })), changes_root_path: ROOT },
      ui_state: { ...drawn.rest.ui_state, sidebar_lens: "tasks", recent_places: model.recent.map((pane_id) => ({ kind: "pane" as const, pane_id })) },
      workspace_view: viewOf(model, drawn.rest.workspace_view!),
      terminal: { headers },
    },
    ...(model.viewed ? { frames: viewedFileFrames(REVIEW) } : {}),
  };
}

// --- What the terminals show ---------------------------------------------------------------

const CLAUDE = "\x1b[38;2;215;119;87m";
const CODEX = "\x1b[36m";
const DIM = "\x1b[90m";
const BOLD = "\x1b[1m";
const GREEN = "\x1b[32m";
const RESET = "\x1b[0m";
const rule = (cols: number) => `${DIM}${"─".repeat(cols)}${RESET}`;
const said = (text: string) => ["", `${DIM}>${RESET} ${text}`, ""];

function leadScreen(model: AgentsModel, cols: number): string {
  const rows = [
    "", `${CLAUDE}✻${RESET} ${BOLD}Claude Code${RESET}`, `  ${DIM}~/${PLACE.project} · ${PLACE.branch}${RESET}`,
    ...said("Checkout times out on slow cards. Fix it"),
    `${CLAUDE}●${RESET} The timeout is fixed at three seconds.`,
    `  ${DIM}⎿${RESET}  Editing src/payment/timeout.ts…`,
  ];
  if (model.stage >= 1) {
    rows.push(...said(model.said[0]!), `${CLAUDE}●${RESET} ${BOLD}Bash${RESET}(hide agent spawn --name reviewer …)`, `  ${DIM}⎿${RESET}  Started ${TITLE.rev} in a tab of its own`);
    for (const later of model.said.slice(1)) rows.push(...said(later), `${CLAUDE}●${RESET} Noted.`);
  }
  rows.push("", `${CLAUDE}✻ ${DIM}Working… (esc to interrupt)${RESET}`, "", rule(cols), `${DIM}>${RESET} ${model.draftIn === paneOf(model, "lead")?.id ? model.draft : ""}`, rule(cols));
  return rows.join("\r\n");
}

function docsScreen(model: AgentsModel): string {
  return [
    `${BOLD}>_ Codex${RESET}`, "", `${CODEX}›${RESET} ${TITLE.docs}`, "",
    `${DIM}•${RESET} ${BOLD}Edited${RESET} docs/api.md`,
    ...(model.stage >= 2 ? [`  ${GREEN}+ The timeout setting${RESET}`, "", `${DIM}•${RESET} The API docs are current.`] : [`  ${DIM}└${RESET} writing…`]),
  ].join("\r\n");
}

function revScreen(model: AgentsModel, cols: number): string {
  const rows = [`${BOLD}>_ Codex${RESET}`, "", `${CODEX}›${RESET} ${TITLE.rev}`, "", `${DIM}•${RESET} ${BOLD}Read${RESET} src/payment/timeout.ts`, `  ${DIM}└${RESET} the timeout now comes from settings`];
  if (model.stage >= 3) rows.push("", `${DIM}•${RESET} ${BOLD}Run the full test suite?${RESET}`, `  ${CODEX}› 1. Yes${RESET}   2. No`);
  if (model.stage >= 4) rows.push(...said(model.answer ?? ""), `${DIM}•${RESET} ${BOLD}Ran${RESET} pnpm test`, `  ${DIM}└${RESET} ${GREEN}41 passed${RESET}`);
  if (model.stage >= 5) rows.push("", `${DIM}•${RESET} ${BOLD}Ran${RESET} hide file open ${REVIEW_FILE}`, `  ${DIM}└${RESET} opened for you to look at`, "", `${DIM}•${RESET} The review notes are ready.`);
  rows.push("", rule(cols), `${DIM}›${RESET} ${model.draftIn === paneOf(model, "rev")?.id ? model.draft : ""}`);
  return rows.join("\r\n");
}

export const AGENTS_WORLD: PracticeWorld<AgentsModel> = {
  initial,
  apply,
  snapshot,
  prompt: (model, paneId) => (model.draftIn === paneId ? model.draft : ""),
  // The agents' own turns end by themselves, as agents at work would.
  later: (model) => {
    const wait = BEATS[model.stage];
    return wait === undefined ? null : { at: since(model, model.stage) + wait, event: { kind: BEAT, payload: { stage: model.stage + 1 } } };
  },
  panes: (model) => model.panes.map((pane) => pane.id),
  screen: (model, paneId, cols) => {
    const pane = model.panes.find((row) => row.id === paneId)!;
    const role = roleOf(pane);
    return role === "lead" ? leadScreen(model, cols) : role === "docs" ? docsScreen(model) : role === "rev" ? revScreen(model, cols) : shellScreen(PLACE);
  },
};
