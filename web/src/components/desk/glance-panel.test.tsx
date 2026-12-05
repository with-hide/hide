// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskJob } from "../../desk";
import type { DeskBotFilter, DeskBotPart, DeskGlance, DeskGlanceFile, DeskMission, DeskThreadProject } from "../../snapshot";
import { roomGroups } from "../../deskBots";
import { TooltipProvider } from "../ui/tooltip";
import { GLANCE_THREAD_ROWS, GlanceCrumb, GlancePanel, botGlance, sceneProjects, type BotGlance, type GlanceProjects } from "./glance-panel";

// Expected answers are drawing ⑬ of PRD Hide Bot 2 (개요 plan B) and its D-47, B21, B50, B51, regrouped by project
// (operator 2026-12-04, drawing `overview-by-project-approved`): one part per project, the start folder first, then by
// threads, then 프로젝트 없음; under each only what it has, 세션, 미션, 파일 and 최근 스레드, only the room's bot's, a
// Conductor as its mission's row, ended missions and sessions behind `› 끝남 n`, files and threads past three behind
// `› n개 더`, each opened in place, and one line when there is nothing at all.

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
const part = (project: DeskThreadProject | null, start: boolean, threads: number, recent: number[]): DeskBotPart => ({
  project, start, threads, recent: recent.map((number) => ({ number, title: `스레드 ${number}`, replies: 2, last_at_unix_ms: Date.now() - number * 60_000 })),
});

/** 개요 for bot b2 with nothing pressed but what a test watches. */
function panel(gathered: BotGlance, projects: GlanceProjects = sceneProjects(gathered), on: { thread?: (thread: number) => void; mission?: (conductor: DeskJob, id: string) => void; session?: (job: DeskJob) => void } = {}) {
  return <GlancePanel glance={gathered} projects={projects} threadLabel={label} onThread={on.thread ?? noop} onMission={on.mission ?? noop} onSession={on.session ?? noop} onFile={noop} onFold={noop} />;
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
const parts = () => all("[data-desk-glance-part]").map((part) => [part.dataset.deskGlancePart, part.querySelector("h3")?.textContent]);

it("gathers the room's bot's missions, sessions and files from the top, a Conductor as its mission's row, and opens the ended ones in place (B21, B50, B51)", async () => {
  const cards = [
    card("p1", "release-check", "asking", { bot: "b2", thread: 8 }),
    card("p2", "win-install", "working", { bot: "b2", thread: 6 }),
    card("p3", "old-check", "done", { bot: "b2", thread: 5 }),
    card("p4", "Hide의 세션", "working", { thread: 2 }),
    card("c1", "Conductor", "working", { bot: "b2", thread: 9, mission: mission("mission-126", "running") }),
    card("c2", "끝난 Conductor", "done", { bot: "b2", thread: 4, mission: mission("mission-120", "done") }),
  ];
  const files = [file("a", "p1", false, { bot: "b2", opened_at_unix_ms: Date.now() - 3 * 60_000 }), file("b", null, true, { bot: "b2", thread: 9 }), file("c", "p2", true, { bot: "b2" }), file("d", "p2", true, { bot: "b2" }), file("e", "p4", true, { bot: "hide" })];
  const glance: DeskGlance = { sessions: ["p1", "p2", "p3", "p4", "c1"], files };
  const opened: string[] = [];
  const gathered = botGlance(glance, cards, "b2");
  const inRepo: GlanceProjects = { ...sceneProjects(gathered), groups: roomGroups([], gathered, (one) => (one.checkout === "/repo" ? { id: "w", label: "w" } : null)) };
  await render(panel(gathered, inRepo, { mission: (conductor, id) => opened.push(`${conductor.pane_id} ${id}`), session: (job) => opened.push(job.pane_id!) }));
  expect(all("[data-desk-glance-project]").map((part) => part.dataset.deskGlanceProject)).toEqual(["w"]);
  expect(parts()).toEqual([["sessions", "Sessions 3"], ["missions", "Missions 2"], ["files", "Files 4"]]);
  // Under way first; an ended mission and session behind their line.
  expect(all("[data-desk-glance-mission]").map((row) => row.dataset.deskGlanceMission)).toEqual(["mission-126"]);
  expect(all("[data-desk-glance-session]").map((row) => row.dataset.deskGlanceSession)).toEqual(["p1", "p2"]);
  expect(document.querySelector("[data-desk-glance-mission] [data-desk-glance-thread]")?.textContent).toBe("#9 스레드");
  for (const more of all("[data-desk-glance-more='missions'], [data-desk-glance-more='sessions']")) await act(async () => more.click());
  expect(all("[data-desk-glance-mission]").map((row) => row.dataset.deskGlanceMission)).toEqual(["mission-126", "mission-120"]);
  expect(all("[data-desk-glance-session]").map((row) => row.dataset.deskGlanceSession)).toEqual(["p1", "p2", "p3"]);
  // The newest three files, each with the session that opened it and when; the rest behind `› 1개 더`.
  expect(all("[data-desk-glance-file]").map((row) => row.dataset.deskGlanceFile)).toEqual(["a", "b", "c"]);
  expect(document.querySelector("[data-desk-glance-file='a'] [data-desk-glance-by]")?.textContent).toBe("release-check·3m");
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-more='files']")!.click());
  expect(all("[data-desk-glance-file]")).toHaveLength(4);

  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-session='p1']")!.click());
  // A mission is a plain row, no boxed chip (Doop ⑬), and the whole row opens it.
  expect(document.querySelector("[data-desk-glance-mission] [data-mission-chip]")).toBeNull();
  expect(document.querySelector("[data-desk-glance-mission='mission-126'] [data-mission-row-line]")).not.toBeNull();
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-mission='mission-126']")!.click());
  expect(opened).toEqual(["p1", "c1 mission-126"]);
});

it("leaves out a part with nothing and says in one line when the bot has gathered nothing", async () => {
  await render(panel(botGlance({ sessions: ["p1"], files: [] }, [card("p1", "세션", "working", { bot: "b2" })], "b2")));
  expect(parts()).toEqual([["sessions", "Sessions 1"]]);
  document.body.innerHTML = "";
  await render(panel(botGlance({ sessions: [], files: [] }, [], "b2")));
  expect(parts()).toEqual([]);
  expect(document.querySelector("[data-desk-glance-empty]")?.textContent).toContain("gather here");
});

it("says a session on a device that is not connected is so, dimmed, as its card does", async () => {
  const away = { ...card("p1", "기기 세션", "working"), disconnected: true };
  await render(panel(botGlance({ sessions: ["p1"], files: [] }, [away], "hide"), sceneProjects(botGlance({ sessions: ["p1"], files: [] }, [away], "hide"))));
  const row = document.querySelector<HTMLElement>("[data-desk-glance-session]")!;
  expect(row.dataset.deskGlanceDisconnected).toBe("true");
  expect(row.textContent).toContain("Not connected");
});

it("stands one part per project, the start folder first, then by threads, then 프로젝트 없음, each with only what it has (operator 2026-12-04)", async () => {
  const cards = [card("p1", "덱 내보내기", "working", { bot: "b2", thread: 3, project: { workspace_id: "w-app", label: "app" } }), card("p2", "글 고치기", "asking", { bot: "b2", thread: 7, project: { workspace_id: null, label: "" } })];
  const files = [file("deck", "p1", true, { bot: "b2", checkout: "/app", path: "/app/deck.html" })];
  const gathered = botGlance({ sessions: ["p1", "p2"], files }, cards, "b2");
  // The core's parts in its order; the window draws them as they come.
  const parts = [
    part({ id: "w-start", label: "start", gone: false }, true, 0, []),
    part({ id: "w-app", label: "app", gone: false }, false, 4, [4, 3, 2, 1]),
    part({ id: "w-old", label: "old", gone: true }, false, 1, [2]),
    part(null, false, 1, [5]),
  ];
  const listed = new Set(["w-app", "w-start"]);
  const filters: (DeskBotFilter | null)[] = [];
  const files_: string[] = [];
  const threads: number[] = [];
  const groups = roomGroups(parts, gathered, (one) => (one.checkout === "/app" ? { id: "w-app", label: "app" } : null));
  const projects = (filter: DeskBotFilter | null): GlanceProjects => ({ groups, filter, shown: null, opens: (id) => listed.has(id), onFilter: (next) => filters.push(next), onFiles: (id) => files_.push(id) });
  await render(panel(gathered, projects(null), { thread: (number) => threads.push(number) }));
  const heads = all("[data-desk-glance-project]");
  expect(heads.map((head) => head.dataset.deskGlanceProject)).toEqual(["w-start", "w-app", "w-old", "none"]);
  const partsOf = (id: string) => [...document.querySelector(`[data-desk-glance-project='${id}']`)!.querySelectorAll<HTMLElement>("[data-desk-glance-part]")].map((part) => part.dataset.deskGlancePart);
  // The start folder with nothing yet says where a post starts; the others show only what they have, in order.
  expect(document.querySelector("[data-desk-glance-project='w-start'] [data-desk-glance-project-working]")?.textContent).toBe("Start folder");
  expect(document.querySelector("[data-desk-glance-project='w-start'] [data-desk-glance-start]")?.textContent).toBe("Ask in the box below and it starts in this project.");
  expect(partsOf("w-start")).toEqual([]);
  expect(partsOf("w-app")).toEqual(["sessions", "files", "threads"]);
  expect(partsOf("none")).toEqual(["sessions", "threads"]);
  // A project Hide no longer lists is dimmed and its folder does not open; 프로젝트 없음 has no folder.
  expect(document.querySelector<HTMLElement>("[data-desk-glance-project='w-old']")!.dataset.deskGlanceProjectGone).toBe("true");
  expect(document.querySelector<HTMLButtonElement>("[data-desk-glance-project-files='w-old']")!.disabled).toBe(true);
  expect(document.querySelector("[data-desk-glance-project='none'] [data-desk-glance-project-files]")).toBeNull();
  // The newest three threads of a project, the rest the core lists behind `› 1개 더`.
  const recent = (id: string) => [...document.querySelector(`[data-desk-glance-project='${id}']`)!.querySelectorAll<HTMLElement>("[data-desk-glance-recent]")].map((one) => Number(one.dataset.deskGlanceRecent));
  expect(recent("w-app")).toEqual([4, 3, 2]);
  expect(GLANCE_THREAD_ROWS).toBe(3);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-project='w-app'] [data-desk-glance-more='threads']")!.click());
  expect(recent("w-app")).toEqual([4, 3, 2, 1]);
  expect(recent("none")).toEqual([5]);
  // `📁 Files` in words; a project's press is the room's filter, a thread row opens the thread.
  const button = document.querySelector<HTMLElement>("[data-desk-glance-project-files='w-app']")!;
  expect(button.textContent).toBe("Files");
  await act(async () => button.click());
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-project-filter='w-app']")!.click());
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-recent='4']")!.click());
  expect([files_, filters, threads]).toEqual([["w-app"], [{ kind: "project", id: "w-app" }], [4]]);
  // Filtered, only that project's part stands, pressed; its press clears the filter.
  document.body.innerHTML = "";
  await render(panel(gathered, projects({ kind: "no_project" })));
  expect(all("[data-desk-glance-project]").map((head) => [head.dataset.deskGlanceProject, head.dataset.deskGlanceProjectSelected])).toEqual([["none", "true"]]);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-project-filter='none']")!.click());
  expect(filters.at(-1)).toBeNull();
});

// Review round 3: a start folder Hide no longer lists (the core's `gone`) starts nothing there, so it does not say so.
it("says nothing of starting in a start folder Hide no longer lists, where a new thread starts in no project", async () => {
  const gathered = botGlance({ sessions: [], files: [] }, [], "b2");
  const start = (gone: boolean) => roomGroups([part({ id: "w-start", label: "start", gone }, true, 0, [])], gathered, () => null);
  const quiet = (gone: boolean): GlanceProjects => ({ groups: start(gone), filter: null, shown: null, opens: () => !gone, onFilter: null, onFiles: () => undefined });
  await render(panel(gathered, quiet(true)));
  const head = document.querySelector<HTMLElement>("[data-desk-glance-project='w-start']")!;
  expect(head.dataset.deskGlanceProjectGone).toBe("true");
  expect(head.querySelector("[data-desk-glance-project-working]")).not.toBeNull();
  expect(head.querySelector("[data-desk-glance-start]")).toBeNull();
  document.body.innerHTML = "";
  await render(panel(gathered, quiet(false)));
  expect(document.querySelector("[data-desk-glance-project='w-start'] [data-desk-glance-start]")).not.toBeNull();
});

// PR 3553 review round 3, 3: 개요 draws a project's threads as the core counts them over every thread of the bot, not
// over the rows a window holds: a quiet bot whose threads are older than the section's rows keeps its projects, its
// counts and its start folder's threads, and `› n개 더` opens the rest the core lists.
// Review round 1 of the room-projects-core node, O1: `› n개 더` says every thread past the three, and a part holding more
// than the core sent lists them all in the room instead of opening ten of them under a number that said the rest.
it("counts every thread past three in `n개 더`, opens them in place when the core sent them all, and else lists them in the room", async () => {
  const gathered = botGlance({ sessions: [], files: [] }, [], "b2");
  const groups = (filter: DeskBotFilter | null, filters: (DeskBotFilter | null)[]): GlanceProjects => ({
    ...sceneProjects(gathered, [part({ id: "w-start", label: "start", gone: false }, true, 24, [30, 29, 28, 27, 26, 25, 24, 23, 22, 21]), part({ id: "w-app", label: "app", gone: false }, false, 7, [9, 8, 7, 6, 5, 4, 3])]),
    filter, onFilter: (next) => filters.push(next),
  });
  const filters: (DeskBotFilter | null)[] = [];
  await render(panel(gathered, groups(null, filters)));
  const head = (id: string) => document.querySelector<HTMLElement>(`[data-desk-glance-project='${id}']`)!;
  const recent = (id: string) => [...head(id).querySelectorAll<HTMLElement>("[data-desk-glance-recent]")].map((one) => Number(one.dataset.deskGlanceRecent));
  const more = (id: string) => head(id).querySelector<HTMLElement>("[data-desk-glance-more='threads']");
  expect(all("[data-desk-glance-project]").map((one) => one.dataset.deskGlanceProject)).toEqual(["w-start", "w-app"]);
  expect(head("w-start").textContent).toContain("24 threads");
  expect(head("w-start").querySelector("[data-desk-glance-start]"), "a start folder with threads says nothing of starting").toBeNull();
  expect(recent("w-start")).toEqual([30, 29, 28]);
  expect(more("w-start")!.textContent, "every thread past the three, not the seven of the ten it was sent").toBe("21 more");
  await act(async () => more("w-start")!.click());
  expect(filters, "the press lists them all in the room, as the head's does").toEqual([{ kind: "project", id: "w-start" }]);
  expect(recent("w-start"), "nothing opens here under a number that said the rest").toEqual([30, 29, 28]);
  expect(more("w-app")!.textContent).toBe("4 more");
  await act(async () => more("w-app")!.click());
  expect(recent("w-app"), "every thread the part has opens in place").toEqual([9, 8, 7, 6, 5, 4, 3]);
  expect(filters).toHaveLength(1);
  await act(async () => mounted[0]!.render(<TooltipProvider>{panel(gathered, groups({ kind: "project", id: "w-start" }, filters))}</TooltipProvider>));
  expect(more("w-start"), "a part the room is filtered to has them all in the room's list beside it").toBeNull();
});

// Review round 2: the core keeps a file once per thread that opened it, so each thread's chips keep it.
it("lists a file two of the room's threads opened once, not looked at while either View is not", () => {
  const files = [file("a", null, true, { bot: "b2", thread: 1, path: "/repo/report.md" }), file("b", null, false, { bot: "b2", thread: 2, path: "/repo/report.md" }), file("c", null, true, { bot: "b2", thread: 2 })];
  const listed = botGlance({ sessions: [], files }, [], "b2").files;
  expect(listed.map((one) => [one.id, one.seen])).toEqual([["a", false], ["c", true]]);
});

it("lists no bot's work in any room, Hide's included: the operator's own session, a worker, a deleted bot's thread", () => {
  const cards = [card("p1", "내 세션", "working", { bot: null }), card("w1", "일꾼", "working", { bot: null, thread: 9 }), card("c1", "Conductor", "working", { bot: null, thread: 4, mission: mission("mission-130", "running") })];
  const files = [file("a", "p1", false, { bot: null }), file("b", null, false, { bot: null, thread: 4 })];
  for (const bot of ["hide", "b2"]) expect(botGlance({ sessions: ["p1", "w1", "c1"], files }, cards, bot)).toMatchObject({ missions: [], sessions: [], files: [] });
});

it("goes back from the session to 개요 with `‹ 개요`", async () => {
  const back = vi.fn();
  await render(<GlanceCrumb title="하네스 강의 챕터 설계" onBack={back} />);
  const crumb = document.querySelector("[data-desk-glance-crumb]")!;
  expect(crumb.textContent).toContain("하네스 강의 챕터 설계");
  await act(async () => crumb.querySelector<HTMLElement>("[data-desk-glance-back]")!.click());
  expect(back).toHaveBeenCalledTimes(1);
});
