// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskJob } from "../../desk";
import type { DeskBotFilter, DeskBotPart, DeskGlanceFile, DeskMission, DeskThreadProject } from "../../snapshot";
import { roomProjects } from "../../deskBots";
import { TooltipProvider } from "../ui/tooltip";
import { GlanceCrumb, GlancePanel, botGlance, sceneProjects, type BotGlance, type GlanceProjects } from "./glance-panel";
import { GlanceAutomations } from "./glance-automations";

// Expected answers are mission-134's decisions 1-7 and Doop `2MhprVVwTe`, over PRD Hide Bot 2 D-47, B21, B50, B51:
// 개요's head (the bot's `⚙` is the room head's, operator 2026-12-13), and contract B19's order: what goes on now, the lines
// of its pages, the automations part, the projects one row each, the files past three behind `› n개 더`, only the room's
// bot's, then the `최근 7일` line; no missions part, no sessions part and no recent threads.

/** A card by its place, or by what its agent does while it is open. */
type Shown = DeskJob["state"] | NonNullable<DeskJob["activity"]>;
const ACTIVITIES: readonly string[] = ["working", "asking", "done", "sleeping"];
const card = (pane: string, title: string, shown: Shown, extra: Partial<DeskJob> = {}): DeskJob => ({
  id: `pane:${pane}`, agent_id: null, pane_id: pane, title, agent_kind: "claude", project: { workspace_id: "w", label: "w" }, location: { kind: "checkout", label: "main" },
  ...(ACTIVITIES.includes(shown) ? { state: "open" as const, activity: shown as DeskJob["activity"] } : { state: shown as DeskJob["state"], activity: null }),
  queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
  reason: null, failure: null, ask: shown === "asking" ? "question" : null, mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [],
  ...extra,
});
const file = (id: string, pane: string | null, seen: boolean, extra: Partial<DeskGlanceFile> = {}): DeskGlanceFile => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/${id}.md`, url: null, pane_id: pane, ...extra });
const mission = (id: string, status: DeskMission["status"]): DeskMission => ({ id, title: `미션 ${id}`, status, done: 1, total: 3, turn: null, delay: null });
const noop = () => undefined;
/** A part of 개요 as the core sends it: `threads` every one of the bot's there, `recent` the newest it lists. */
const part = (project: DeskThreadProject | null, start: boolean, threads: number): DeskBotPart => ({ project, start, threads, recent: [] });

/** 개요 for bot b2 with nothing pressed but what a test watches. */
function panel(gathered: BotGlance, projects: GlanceProjects = sceneProjects(), conversation: number | null = null) {
  return (
    <GlancePanel
      glance={gathered}
      conversation={conversation}
      now={<div data-test-now="true" />}
      lines={<div data-test-lines="true" />}
      week={<div data-test-week="true" />}
      projects={projects}
      automations={<GlanceAutomations automations={[]} desk={null} onOpen={noop} newForm={null} onAction={noop} />}
      onFile={noop}
      onFold={noop}
    />
  );
}

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function render(node: React.ReactNode) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
}

const all = (selector: string) => [...document.body.querySelectorAll<HTMLElement>(selector)];
const parts = () => all("[data-desk-glance] [data-desk-glance-part]").map((part) => part.dataset.deskGlancePart);

it("stands what goes on now, the pages' lines, the automations, projects, files and the week in that order, with no missions, sessions or recent threads (contract B19)", async () => {
  const cards = [card("c1", "Session", "working", { bot: "b2", thread: 9, mission: mission("mission-126", "running") })];
  const files = [file("a", "c1", false, { bot: "b2" })];
  await render(panel(botGlance({ files }, cards, "b2")));
  const order = all("[data-test-now], [data-test-lines], [data-test-week], [data-desk-glance-part]").map((one) => one.dataset.deskGlancePart ?? Object.keys(one.dataset)[0]);
  expect(order).toEqual(["testNow", "testLines", "automations", "projects", "files", "testWeek"]);
});

it("keeps the parts with something to start for a bot with nothing gathered, and no files part", async () => {
  await render(panel(botGlance({ files: [] }, [], "hide")));
  // A bot with nothing gathered keeps the parts with something to start, its automations' `＋` (decision 3), and has no
  // files part, which offers nothing to do while empty (operator 2026-12-06); the automations' quiet line stands on the
  // name, past the icon's column.
  expect(parts()).toEqual(["automations", "projects"]);
  expect(document.querySelector("[data-desk-glance-automation-new]")).not.toBeNull();
  expect(document.querySelector("[data-desk-glance-automations-empty]")?.firstElementChild?.matches("span:empty")).toBe(true);
});

it("gathers the room's bot's files, each by the session or the thread that opened it and when, the rest opened in place (B21, B51)", async () => {
  const cards = [card("p4", "Hide의 세션", "working", { thread: 2 }), card("c1", "Former conductor", "working", { bot: "b2", thread: 7 }), card("p1", "release-check", "asking", { bot: "b2", thread: 8 })];
  const ago = (minutes: number) => ({ opened_at_unix_ms: Date.now() - minutes * 60_000 });
  const files = [file("a", "p1", false, { bot: "b2", ...ago(3) }), file("b", null, true, { bot: "b2", thread: 9, ...ago(4) }), file("c", null, true, { bot: "b2", thread: 900, ...ago(5) }), file("d", "c1", true, { bot: "b2" }), file("e", "p4", true, { bot: "hide" })];
  await render(panel(botGlance({ files }, cards, "b2"), sceneProjects(), 900));
  expect(document.querySelector("[data-desk-glance-part='files'] > h3")?.textContent).toBe("Files 4");
  expect(all("[data-desk-glance-file]").map((row) => row.dataset.deskGlanceFile)).toEqual(["a", "b", "c"]);
  // The lasting conversation's number is no one's to read, so a file it opened says when alone.
  expect(all("[data-desk-glance-by]").map((by) => by.textContent)).toEqual(["release-check·3m", "#9·4m", "5m"]);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-more='files']")!.click());
  expect(all("[data-desk-glance-file]")).toHaveLength(4);
});

// Operator 2026-12-06 (Doop `YGr_N3Z_iL` A): each part's name carries its kind's icon once, with its count dim; no row
// under it repeats the kind's icon.
it("names each part once with its kind's icon and its count dim", async () => {
  await render(panel(botGlance({ files: [file("a", "c1", true, { bot: "b2" })] }, [], "b2"), sceneProjects([part({ id: "w", label: "w", gone: false }, false, 2)])));
  const head = (kind: string) => document.querySelector(`[data-desk-glance-part='${kind}'] > h3`)!;
  expect(head("projects").querySelector(".lucide-folder")).not.toBeNull();
  expect(head("files").querySelector(".lucide-file")).not.toBeNull();
  expect(head("files").querySelector("[data-desk-glance-count]")?.className).toContain("text-muted-foreground");
  for (const row of all("[data-desk-glance-project]")) expect(row.querySelector(".lucide-folder:not([data-desk-glance-project-files] *)")).toBeNull();
});

it("stands one row per project, the core's order, each with its threads and 📁 Files; a press asks for its threads (decision 2, contract B20)", async () => {
  const rows = roomProjects([part({ id: "w-start", label: "start", gone: false }, true, 0), part({ id: "w-app", label: "app", gone: false }, false, 4), part({ id: "w-old", label: "old", gone: true }, false, 1), part(null, false, 1)], []);
  const listed = new Set(["w-app", "w-start"]);
  const opened: DeskBotFilter[] = [];
  const folders: string[] = [];
  await render(panel(botGlance({ files: [] }, [], "b2"), { rows, shown: null, opens: (id) => listed.has(id), onOpen: (filter) => opened.push(filter), onFiles: (id) => folders.push(id) }));
  expect(document.querySelector("[data-desk-glance-part='projects'] > h3")?.textContent).toBe("Projects 3");
  const row = (id: string) => document.querySelector<HTMLElement>(`[data-desk-glance-project='${id}']`)!;
  expect(all("[data-desk-glance-project]").map((one) => [one.dataset.deskGlanceProject, one.textContent])).toEqual([
    ["w-start", "startStart folder0 threadsFiles"], ["w-app", "app4 threadsFiles"], ["w-old", "old1 threadFiles"],
  ]);
  // A project Hide no longer lists is dimmed and its folder does not open.
  expect(row("w-old").dataset.deskGlanceProjectGone).toBe("true");
  expect(document.querySelector<HTMLButtonElement>("[data-desk-glance-project-files='w-old']")!.disabled).toBe(true);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-project-files='w-app']")!.click());
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-project-filter='w-app']")!.click());
  expect([folders, opened]).toEqual([["w-app"], [{ kind: "project", id: "w-app" }]]);
});

it("reaches each project row's filter and its 📁 Files by the keyboard, as buttons with their names", async () => {
  const gathered = botGlance({ files: [] }, [], "b2");
  const rows = roomProjects([part({ id: "w-app", label: "app", gone: false }, false, 2)], []);
  await render(panel(gathered, { rows, shown: null, opens: () => true, onOpen: noop, onFiles: noop }));
  const filter = document.querySelector<HTMLButtonElement>("[data-desk-glance-project-filter='w-app']")!;
  const files = document.querySelector<HTMLButtonElement>("[data-desk-glance-project-files='w-app']")!;
  for (const button of [filter, files]) {
    expect(button.tagName).toBe("BUTTON");
    expect(button.tabIndex).toBe(0);
  }
  expect(filter.getAttribute("aria-label")).toContain("app");
});

// Review round 2: the core keeps a file once per thread that opened it, so each thread's chips keep it.
it("lists a file two of the room's threads opened once, not looked at while either View is not", () => {
  const files = [file("a", null, true, { bot: "b2", thread: 1, path: "/repo/report.md" }), file("b", null, false, { bot: "b2", thread: 2, path: "/repo/report.md" }), file("c", null, true, { bot: "b2", thread: 2 })];
  const listed = botGlance({ files }, [], "b2").files;
  expect(listed.map((one) => [one.id, one.seen])).toEqual([["a", false], ["c", true]]);
});

it("lists no bot's work in any room, Hide's included: the operator's own session, a worker, a deleted bot's thread", () => {
  const cards = [card("p1", "내 세션", "working", { bot: null }), card("w1", "일꾼", "working", { bot: null, thread: 9 })];
  const files = [file("a", "p1", false, { bot: null }), file("b", null, false, { bot: null, thread: 4 })];
  for (const bot of ["hide", "b2"]) expect(botGlance({ files }, cards, bot)).toMatchObject({ files: [] });
});

it("goes back from the session to 개요 with `‹ 개요`", async () => {
  const back = vi.fn();
  await render(<GlanceCrumb title="하네스 강의 챕터 설계" onBack={back} />);
  const crumb = document.querySelector("[data-desk-glance-crumb]")!;
  expect(crumb.textContent).toContain("하네스 강의 챕터 설계");
  await act(async () => crumb.querySelector<HTMLElement>("[data-desk-glance-back]")!.click());
  expect(back).toHaveBeenCalledTimes(1);
});
