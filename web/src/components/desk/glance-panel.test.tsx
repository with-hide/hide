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
// 개요's head with `⚙`, then the `최근 7일` line, the projects one row each, the automations part, the missions with the
// ended ones behind `› 끝남 n` and the files past three behind `› n개 더`, only the room's bot's; no sessions part and
// no recent threads.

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
const label = (thread: number) => `#${thread} 스레드`;
/** A part of 개요 as the core sends it: `threads` every one of the bot's there, `recent` the newest it lists. */
const part = (project: DeskThreadProject | null, start: boolean, threads: number): DeskBotPart => ({ project, start, threads, recent: [] });

/** 개요 for bot b2 with nothing pressed but what a test watches. */
function panel(gathered: BotGlance, projects: GlanceProjects = sceneProjects(gathered), on: { mission?: (conductor: DeskJob, id: string) => void; settings?: () => void } = {}) {
  return (
    <GlancePanel
      glance={gathered}
      week={<div data-test-week="true" />}
      projects={projects}
      automations={<GlanceAutomations automations={[]} desk={null} onOpen={noop} onNew={noop} onAction={noop} />}
      connections={<div data-test-connections="true" />}
      threadLabel={label}
      settings={on.settings ?? null}
      onMission={on.mission ?? noop}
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

it("stands the week line, projects, the bot's automations, its connections, missions and files in that order, with no sessions or recent threads (decisions 1, 5, 6)", async () => {
  const cards = [card("c1", "Conductor", "working", { bot: "b2", thread: 9, mission: mission("mission-126", "running") })];
  const files = [file("a", "c1", false, { bot: "b2" })];
  const settings = vi.fn();
  await render(panel(botGlance({ files }, cards, "b2"), undefined, { settings }));
  const order = all("[data-test-week], [data-desk-glance-part], [data-desk-glance-automations-empty], [data-test-connections]").map((one) => one.dataset.deskGlancePart ?? Object.keys(one.dataset)[0]);
  expect(order).toEqual(["testWeek", "projects", "automations", "deskGlanceAutomationsEmpty", "testConnections", "missions", "files"]);
  expect(document.querySelector("[data-desk-glance-session], [data-desk-glance-recent], [data-desk-glance-part='sessions'], [data-desk-glance-part='threads']")).toBeNull();
  // `⚙` stands in 개요's head (decision 7) and opens the bot's settings.
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance] [data-desk-glance-settings]")!.click());
  expect(settings).toHaveBeenCalledTimes(1);
});

it("draws no `⚙` on a core before many bots, which keeps no bot settings", async () => {
  await render(panel(botGlance({ files: [] }, [], "hide")));
  expect(document.querySelector("[data-desk-glance-settings]")).toBeNull();
  // A bot with nothing gathered still has every part (decision 3; operator 2026-12-06): its automations' `＋`, and its
  // missions and files named after their icons with one quiet line each, the line's words on the name's.
  expect(parts()).toEqual(["projects", "automations", "missions", "files"]);
  expect(document.querySelector("[data-desk-glance-automation-new]")).not.toBeNull();
  const head = (kind: string) => document.querySelector(`[data-desk-glance-part='${kind}'] > h3`)!;
  expect([head("missions").textContent, head("files").textContent]).toEqual(["Missions", "Files"]);
  expect(head("files").querySelector("[data-desk-glance-slot] .lucide-file")).not.toBeNull();
  expect(document.querySelector("[data-desk-glance-missions-empty]")?.textContent).toBe("Missions this bot starts show here");
  expect(document.querySelector("[data-desk-glance-files-empty]")?.textContent).toBe("Files this bot makes show here");
  for (const line of all("[data-desk-glance-missions-empty], [data-desk-glance-files-empty], [data-desk-glance-automations-empty]")) {
    expect(line.firstElementChild?.matches("[data-desk-glance-slot], span:empty")).toBe(true);
  }
});

it("gathers the room's bot's missions and files, a Conductor as its mission's row, and opens the ended ones in place (B21, B50, B51)", async () => {
  const cards = [
    card("p4", "Hide의 세션", "working", { thread: 2 }),
    card("c1", "Conductor", "working", { bot: "b2", thread: 9, mission: mission("mission-126", "running") }),
    card("c2", "끝난 Conductor", "done", { bot: "b2", thread: 4, mission: mission("mission-120", "done") }),
    card("p1", "release-check", "asking", { bot: "b2", thread: 8 }),
  ];
  const files = [file("a", "p1", false, { bot: "b2", opened_at_unix_ms: Date.now() - 3 * 60_000 }), file("b", null, true, { bot: "b2", thread: 9 }), file("c", "c1", true, { bot: "b2" }), file("d", "c1", true, { bot: "b2" }), file("e", "p4", true, { bot: "hide" })];
  const opened: string[] = [];
  await render(panel(botGlance({ files }, cards, "b2"), undefined, { mission: (conductor, id) => opened.push(`${conductor.pane_id} ${id}`) }));
  expect(all("[data-desk-glance-part='missions'] > h3, [data-desk-glance-part='files'] > h3").map((one) => one.textContent)).toEqual(["Missions 2", "Files 4"]);
  // Under way first; an ended mission behind `› 끝남 1`.
  expect(all("[data-desk-glance-mission]").map((row) => row.dataset.deskGlanceMission)).toEqual(["mission-126"]);
  expect(document.querySelector("[data-desk-glance-mission] [data-desk-glance-thread]")?.textContent).toBe("#9 스레드");
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-more='missions']")!.click());
  expect(all("[data-desk-glance-mission]").map((row) => row.dataset.deskGlanceMission)).toEqual(["mission-126", "mission-120"]);
  // The newest three files, each with the session that opened it and when; the rest behind `› 1개 더`.
  expect(all("[data-desk-glance-file]").map((row) => row.dataset.deskGlanceFile)).toEqual(["a", "b", "c"]);
  expect(document.querySelector("[data-desk-glance-file='a'] [data-desk-glance-by]")?.textContent).toBe("release-check·3m");
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-more='files']")!.click());
  expect(all("[data-desk-glance-file]")).toHaveLength(4);
  // A mission is a plain row, no boxed chip (Doop ⑬), and the whole row opens it.
  expect(document.querySelector("[data-desk-glance-mission] [data-mission-chip]")).toBeNull();
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-mission='mission-126']")!.click());
  expect(opened).toEqual(["c1 mission-126"]);
});

// Operator 2026-12-06 (Doop `YGr_N3Z_iL` A): each part's name carries its kind's icon once, the mission's in the mission
// colour and never a flag, with its count dim; no row under it repeats the kind's icon, and a mission row leads with a dot
// in its state's colour, ✓ once done.
it("names each part once with its kind's icon and its count dim, and leads a mission row with its state's dot, ✓ once done", async () => {
  const cards = [
    card("c1", "Conductor", "working", { bot: "b2", thread: 9, mission: mission("mission-126", "running") }),
    card("c2", "끝난 Conductor", "done", { bot: "b2", thread: 4, mission: mission("mission-120", "done") }),
    card("c3", "계획 Conductor", "working", { bot: "b2", thread: 5, mission: { ...mission("mission-121", "planning"), turn: "attention" } }),
  ];
  const gathered = botGlance({ files: [file("a", "c1", true, { bot: "b2" })] }, cards, "b2");
  await render(panel(gathered, sceneProjects(gathered, [part({ id: "w", label: "w", gone: false }, false, 2)])));
  const head = (kind: string) => document.querySelector(`[data-desk-glance-part='${kind}'] > h3`)!;
  expect(head("projects").querySelector(".lucide-folder")).not.toBeNull();
  expect(head("missions").querySelector("[data-kind-icon='mission']")).not.toBeNull();
  expect(head("files").querySelector(".lucide-file")).not.toBeNull();
  expect(document.querySelector("[data-desk-glance] .lucide-flag")).toBeNull();
  expect(head("missions").querySelector("[data-desk-glance-count]")?.className).toContain("text-muted-foreground");
  expect(head("missions").textContent).toBe("Missions 3");
  // The rows keep the icon's column for their own state, never the kind's icon again.
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-more='missions']")!.click());
  for (const row of all("[data-desk-glance-mission], [data-desk-glance-project]")) {
    expect(row.querySelector("[data-kind-icon], .lucide-waypoints, .lucide-folder:not([data-desk-glance-project-files] *)")).toBeNull();
  }
  const state = (id: string) => document.querySelector<HTMLElement>(`[data-mission-row='${id}'] [data-mission-row-state]`)!;
  expect(state("mission-126").dataset.missionRowState).toBe("working");
  expect(state("mission-126").className).toContain("text-mission-working");
  expect(state("mission-126").querySelector("svg")).toBeNull();
  expect(state("mission-121").dataset.missionRowState).toBe("hold");
  expect(state("mission-120").dataset.missionRowState).toBe("done");
  expect(state("mission-120").querySelector(".lucide-check")).not.toBeNull();
});

it("stands one row per project, the core's order, each with its threads and 📁 Files; a press is the room's filter and every row stays (decision 2)", async () => {
  const gathered = botGlance({ files: [] }, [], "b2");
  const rows = roomProjects([part({ id: "w-start", label: "start", gone: false }, true, 0), part({ id: "w-app", label: "app", gone: false }, false, 4), part({ id: "w-old", label: "old", gone: true }, false, 1), part(null, false, 1)], []);
  const listed = new Set(["w-app", "w-start"]);
  const filters: (DeskBotFilter | null)[] = [];
  const folders: string[] = [];
  const projects = (filter: DeskBotFilter | null): GlanceProjects => ({ rows, filter, shown: null, opens: (id) => listed.has(id), onFilter: (next) => filters.push(next), onFiles: (id) => folders.push(id) });
  await render(panel(gathered, projects(null)));
  expect(document.querySelector("[data-desk-glance-part='projects'] > h3")?.textContent).toBe("Projects 4");
  const row = (id: string) => document.querySelector<HTMLElement>(`[data-desk-glance-project='${id}']`)!;
  expect(all("[data-desk-glance-project]").map((one) => [one.dataset.deskGlanceProject, one.textContent])).toEqual([
    ["w-start", "startStart folder0 threadsFiles"], ["w-app", "app4 threadsFiles"], ["w-old", "old1 threadFiles"], ["none", "No project1 thread"],
  ]);
  // A project Hide no longer lists is dimmed and its folder does not open; 프로젝트 없음 has no folder.
  expect(row("w-old").dataset.deskGlanceProjectGone).toBe("true");
  expect(document.querySelector<HTMLButtonElement>("[data-desk-glance-project-files='w-old']")!.disabled).toBe(true);
  expect(row("none").querySelector("[data-desk-glance-project-files]")).toBeNull();
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-project-files='w-app']")!.click());
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-project-filter='w-app']")!.click());
  expect([folders, filters]).toEqual([["w-app"], [{ kind: "project", id: "w-app" }]]);
  // Filtered, the row is pressed and every other row still stands; its press lifts the filter.
  await act(async () => mounted[0]!.render(<TooltipProvider>{panel(gathered, projects({ kind: "no_project" }))}</TooltipProvider>));
  expect(all("[data-desk-glance-project]").map((one) => [one.dataset.deskGlanceProject, one.dataset.deskGlanceProjectSelected ?? ""])).toEqual([["w-start", ""], ["w-app", ""], ["w-old", ""], ["none", "true"]]);
  const none = document.querySelector<HTMLButtonElement>("[data-desk-glance-project-filter='none']")!;
  expect(none.getAttribute("aria-pressed")).toBe("true");
  await act(async () => none.click());
  expect(filters.at(-1)).toBeNull();
});

it("reaches each project row's filter and its 📁 Files by the keyboard, as buttons with their names", async () => {
  const gathered = botGlance({ files: [] }, [], "b2");
  const rows = roomProjects([part({ id: "w-app", label: "app", gone: false }, false, 2)], []);
  await render(panel(gathered, { rows, filter: null, shown: null, opens: () => true, onFilter: noop, onFiles: noop }));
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
  const cards = [card("p1", "내 세션", "working", { bot: null }), card("w1", "일꾼", "working", { bot: null, thread: 9 }), card("c1", "Conductor", "working", { bot: null, thread: 4, mission: mission("mission-130", "running") })];
  const files = [file("a", "p1", false, { bot: null }), file("b", null, false, { bot: null, thread: 4 })];
  for (const bot of ["hide", "b2"]) expect(botGlance({ files }, cards, bot)).toMatchObject({ missions: [], files: [] });
});

it("goes back from the session to 개요 with `‹ 개요`", async () => {
  const back = vi.fn();
  await render(<GlanceCrumb title="하네스 강의 챕터 설계" onBack={back} />);
  const crumb = document.querySelector("[data-desk-glance-crumb]")!;
  expect(crumb.textContent).toContain("하네스 강의 챕터 설계");
  await act(async () => crumb.querySelector<HTMLElement>("[data-desk-glance-back]")!.click());
  expect(back).toHaveBeenCalledTimes(1);
});
