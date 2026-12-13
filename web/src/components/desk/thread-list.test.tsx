// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskOutput } from "../../desk";
import type { Mission, MissionNode, SessionPull, ViewDisplaySnapshot } from "../../snapshot";
import { pickKey, threadList, type ListSession, type ThreadListInput } from "../../threadList";
import { TooltipProvider } from "../ui/tooltip";
import { ThreadList, threadViews, type ThreadListActions } from "./thread-list";

// The list column of a thread's left as the design draws it (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi
// page rDxwRPDU0I, frames 1, 4, 5; mission-141 decisions D-A, D-B, D-C; operator, thread #94, 2026-12-11).

const roots: Root[] = [];
beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => {
  await act(async () => roots.splice(0).forEach((root) => root.unmount()));
  document.body.innerHTML = "";
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
  vi.unstubAllGlobals();
});

const output = (id: string, seen = false): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/${id}.md`, url: null });
const line = (pane: string, extra: Partial<ListSession> = {}): ListSession => ({ pane, name: `session ${pane}`, mark: "going", read: false, words: "Working", ended: false, agent: "claude", rank: 2, ...extra });
const pull = (number: number): SessionPull => ({ url: `https://github.com/o/r/pull/${number}`, number, title: `PR ${number}`, state: "pending", own: true, holders: [], stale: false, last_read_at_unix_ms: null });
const tab = (id: string): ViewDisplaySnapshot => ({ id, tab_id: null, path: "", label: id, kind: "browser", committed: null, preview: false, state: "open", reason: null, url: `https://${id}.example`, title: id });
const file = (id: string): ViewDisplaySnapshot => ({ id, tab_id: null, path: `/repo/notes/${id}.md`, label: `${id}.md`, kind: "file", origin: { device_id: "mac", path: "/repo" }, committed: null, preview: false, state: "open", reason: null });
const mission = { id: "mission-141", title: "Open list", conductor: { pane_id: "cond" }, nodes: [{ key: "a", status: "done", pane_id: "w1" }, { key: "b", status: "working", pane_id: null }] } as unknown as Mission & { nodes: MissionNode[] };

function model(extra: Partial<ThreadListInput> = {}) {
  const lines = new Map([line("cond", { name: "hide issues" }), line("w1", { name: "worker" }), line("mine", { name: "Windows check", mark: "turn", words: "Needs you" }), line("old", { name: "arrow key", ended: true, mark: null, words: "Ended" })].map((one) => [one.pane, one]));
  return threadList({ more: false, stamps: new Map(), outputs: [output("report"), output("mock"), output("a", true), output("b", true), output("c", true), output("d", true)], missions: [mission], started: ["cond", "mine", "old"], opened: ["w1"], lines, cleared: new Set(), pulls: [pull(1), pull(2), pull(3), pull(4)], desk: { device_id: "mac", path: "hide:desk/thread/1", displays: [tab("b1"), tab("b2"), file("plan")] }, ...extra });
}

async function draw(props: Partial<Parameters<typeof ThreadList>[0]> = {}) {
  const calls: string[] = [];
  const actions: ThreadListActions = {
    onView: (one) => calls.push(`view:${one.id}`), onViewClose: (one) => calls.push(`close:${one.id}`), onViewsAll: () => calls.push("all"),
    onMission: (id) => calls.push(`mission:${id}`), onSession: (pane) => calls.push(`session:${pane}`), onClear: (pane) => calls.push(`clear:${pane}`),
    onWorkspace: (pane) => calls.push(`workspace:${pane}`), onEnd: (pane) => calls.push(`end:${pane}`), onPull: (one) => calls.push(`pull:${one.number}`),
    onTab: (one) => calls.push(`tab:${one.id}`),
  };
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  await act(async () => root.render(<TooltipProvider><ThreadList model={model()} views={threadViews(props.model ?? model(), actions)} picked={{ session: null, views: false, line: null }} actions={actions} {...props} /></TooltipProvider>));
  const press = async (selector: string) => act(async () => host.querySelector<HTMLElement>(selector)!.click());
  return { host, calls, press };
}

it("draws 볼 것, 미션, 작업, PR, 브라우저 and 파일 in that order, five Views with the rest as one older line", async () => {
  const { host } = await draw();
  expect([...host.querySelectorAll("[data-thread-list-group]")].map((group) => group.getAttribute("data-thread-list-group"))).toEqual(["views", "missions", "work", "pulls", "browser", "files"]);
  expect([...host.querySelectorAll("[data-thread-list-view]")].map((row) => [row.getAttribute("data-thread-list-view"), row.getAttribute("data-thread-list-view-unseen")])).toEqual([["report", "true"], ["mock", "true"], ["a", null], ["b", null], ["c", null]]);
  expect(host.querySelector("[data-thread-list-older]")?.textContent).toBe("1 older");
  expect(host.querySelector("[data-thread-list-views-all]")?.textContent).toBe("To look at6");
});

it("opens a View from its line, takes it off with ×, and shows 볼 것 all from its head or its older line", async () => {
  const { host, calls, press } = await draw();
  await act(async () => host.querySelector<HTMLElement>("[data-thread-list-view='report'] [data-slot='row-overlay-button']")!.click());
  await press("[data-thread-list-view-close='report']");
  await press("[data-thread-list-views-all]");
  await press("[data-thread-list-older]");
  expect(calls).toEqual(["view:report", "close:report", "all", "all"]);
});

it("lists the mission's line, its Conductor and the worker opened here under it, and the thread's other sessions in 작업 (D-A, D-B)", async () => {
  const { host, calls, press } = await draw();
  const missions = host.querySelector("[data-thread-list-group='missions']")!;
  expect(missions.querySelector("[data-thread-list-mission='mission-141']")?.textContent).toBe("M141·1/2Open list");
  expect([...missions.querySelectorAll("[data-thread-list-session]")].map((row) => row.getAttribute("data-thread-list-session"))).toEqual(["cond", "w1"]);
  expect([...host.querySelectorAll("[data-thread-list-group='work'] [data-thread-list-session]")].map((row) => row.getAttribute("data-thread-list-session"))).toEqual(["mine", "old"]);
  await press("[data-thread-list-mission='mission-141']");
  await act(async () => host.querySelector<HTMLElement>("[data-thread-list-session='mine'] [data-slot='row-overlay-button']")!.click());
  expect(calls).toEqual(["mission:mission-141", "session:mine"]);
});

// Thread #80 (2026-12-10, operator decision): a mission's Conductor keeps its own name, so two missions' Conductors read
// apart, and `Conductor` follows it as a second word, as the session's head beside the thread says it.
it("names a mission's Conductor by its own name with Conductor after it, and the worker under it by its name alone", async () => {
  const { host } = await draw();
  const conductor = host.querySelector<HTMLElement>("[data-thread-list-session='cond']")!;
  expect(conductor.dataset.threadListConductor).toBe("true");
  expect(conductor.textContent).toBe("hide issuesConductor");
  expect(conductor.querySelector("[data-thread-list-conductor-word]")?.previousElementSibling?.textContent).toBe("hide issues");
  expect(conductor.querySelector("[data-slot='row-overlay-button']")?.getAttribute("aria-label")).toBe("hide issues · Conductor · Working");
  expect([...host.querySelectorAll("[data-thread-list-conductor-word]")].map((word) => word.closest("[data-thread-list-session]")?.getAttribute("data-thread-list-session")), "the worker under it keeps its name alone").toEqual(["cond"]);
});

it("draws each session's own mark, its words only in its name while its dot says them and on an ended row, gives a running one ⋯ and no close, and an ended one × alone", async () => {
  const { host, calls, press } = await draw();
  const mine = host.querySelector<HTMLElement>("[data-thread-list-session='mine']")!;
  expect(mine.dataset.threadListSessionMark).toBe("turn");
  // Operator, 2026-12-11: the dot beside a standing session says its state, so the row draws no words for it.
  expect(mine.querySelector("[data-thread-list-session-words]")).toBeNull();
  expect(mine.querySelector("[data-slot='row-overlay-button']")?.getAttribute("aria-label")).toContain("Needs you");
  expect(mine.querySelector("[data-thread-list-clear]")).toBeNull();
  expect(mine.querySelector("[data-thread-list-menu='mine']")).not.toBeNull();
  const old = host.querySelector<HTMLElement>("[data-thread-list-session='old']")!;
  expect(old.dataset.threadListSessionEnded).toBe("true");
  expect(old.querySelector("[data-thread-list-session-words]")?.textContent).toBe("Ended");
  expect(old.querySelector("[data-thread-list-menu]")).toBeNull();
  await press("[data-thread-list-clear='old']");
  expect(calls).toEqual(["clear:old"]);
});

// Operator, thread #94, 2026-12-11: PR, 브라우저 and 파일 stand open from the first draw, which thread #66 had folded to one line.
it("draws PR, 브라우저 and 파일 open, each its newest three and then 모두 보기, a tab's line bringing that tab to the front", async () => {
  const { host, calls, press } = await draw();
  expect(host.querySelector("[data-thread-list-group='pulls']")?.textContent).toMatch(/^PRs4/u);
  expect([...host.querySelectorAll("[data-thread-list-pull]")].map((row) => row.getAttribute("data-thread-list-pull"))).toEqual(["4", "3", "2"]);
  // A pull request's line never carries a dot, so it has no dot column and starts at the column's edge (operator, 2026-12-11, mockup B).
  expect(host.querySelector("[data-thread-list-pull='4'] [data-thread-list-mark]")).toBeNull();
  expect(host.querySelector("[data-thread-list-browser='b2'] [data-thread-list-mark]")).not.toBeNull();
  expect(host.querySelector("[data-thread-list-more='browser']"), "two tabs need no 모두 보기").toBeNull();
  await press("[data-thread-list-more='pulls']");
  expect(host.querySelectorAll("[data-thread-list-pull]")).toHaveLength(4);
  expect(host.querySelector("[data-thread-list-more='pulls']")).toBeNull();
  await press("[data-thread-list-pull='1']");
  await press("[data-thread-list-browser='b2']");
  expect(host.querySelector("[data-thread-list-file='plan']")?.textContent).toBe("plan.md");
  await press("[data-thread-list-file='plan']");
  expect(calls).toEqual(["pull:1", "tab:b2", "tab:plan"]);
});

// Operator, thread #94, 2026-12-11: the line of what the content shows reads picked, a tab's line as a session's does.
it("draws the line the content shows picked, whatever its kind", async () => {
  const picked = async (line: string) => {
    const { host } = await draw({ picked: { session: null, views: false, line } });
    return [...host.querySelectorAll("[aria-current='true']")].map((one) => one.closest("[data-thread-list-mission], [data-thread-list-pull], [data-thread-list-browser], [data-thread-list-file], [data-thread-list-view]")?.outerHTML.match(/data-thread-list-(mission|pull|browser|file|view)="([^"]+)"/)?.slice(1).join(":"));
  };
  expect(await picked(pickKey.mission("mission-141"))).toEqual(["mission:mission-141"]);
  expect(await picked(pickKey.pull(pull(2)))).toEqual(["pull:2"]);
  expect(await picked(pickKey.tab(tab("b1")))).toEqual(["browser:b1"]);
  expect(await picked(pickKey.tab(file("plan")))).toEqual(["file:plan"]);
  expect(await picked(pickKey.view(output("report")))).toEqual(["view:report"]);
});

it("draws 작업 like PR, its first three sessions and then 모두 보기, standing open while the session the left shows is past them", async () => {
  const many = ["s1", "s2", "s3", "s4", "s5"];
  const lines = new Map(many.map((pane) => [pane, line(pane)]));
  const work = () => [...host.querySelectorAll("[data-thread-list-group='work'] [data-thread-list-session]")].map((row) => row.getAttribute("data-thread-list-session"));
  const { host, press } = await draw({ model: model({ missions: [], started: many, opened: [], lines }) });
  expect(host.querySelector("[data-thread-list-group='work']")?.textContent).toMatch(/^Sessions5/u);
  expect(work()).toEqual(["s1", "s2", "s3"]);
  await press("[data-thread-list-more='work']");
  expect(work()).toEqual(many);
  const opened = await draw({ model: model({ missions: [], started: many, opened: [], lines }), picked: { session: "s5", views: false, line: null } });
  expect([...opened.host.querySelectorAll("[data-thread-list-group='work'] [data-thread-list-session]")]).toHaveLength(5);
  expect(opened.host.querySelector("[data-thread-list-more='work']")).toBeNull();
});

it("draws an operator's change tab in 파일 with the ± its tab wears on the strip, and brings that tab to the front", async () => {
  const changes: ViewDisplaySnapshot = { id: "c1", tab_id: null, path: "/repo/plan.md", label: "plan.md", kind: "diff", committed: false, preview: false, state: "open", reason: null };
  const { host, calls, press } = await draw({ model: model({ desk: { device_id: "mac", path: "hide:desk/thread/1", displays: [changes] } }) });
  expect(host.querySelector("[data-thread-list-file='c1'] [data-view-mark='diff']")?.textContent?.trim()).toBe("±");
  await press("[data-thread-list-file='c1']");
  expect(calls).toEqual(["tab:c1"]);
});

it("draws no empty group", async () => {
  const { host } = await draw({ model: threadList({ outputs: [], more: false, stamps: new Map(), missions: [], started: [], opened: [], lines: new Map(), cleared: new Set(), pulls: [pull(1)], desk: null }) });
  expect([...host.querySelectorAll("[data-thread-list-group]")].map((group) => group.getAttribute("data-thread-list-group"))).toEqual(["pulls"]);
});

it("puts every line's mark in one left column but a pull request's, which never has a dot, the 볼 것 dot of a View not looked at there and no dot on its kind's mark, and the agent's logo after a session's dot (operator 2026-12-10; gate d1; 2026-12-11, mockup B)", async () => {
  const { host } = await draw();
  const lines = [...host.querySelectorAll<HTMLElement>("[data-thread-list-view], [data-thread-list-older], [data-thread-list-mission], [data-thread-list-session], [data-thread-list-browser], [data-thread-list-file]")];
  expect(lines.length).toBeGreaterThan(10);
  for (const line of lines) expect([...line.children].find((part) => part.getAttribute("data-slot") !== "row-overlay-button")?.hasAttribute("data-thread-list-mark"), line.outerHTML.slice(0, 80)).toBe(true);
  const marks = (selector: string) => [...host.querySelectorAll(selector)].map((line) => line.querySelector("[data-thread-list-mark]")!.getAttribute("data-thread-list-mark"));
  expect(marks("[data-thread-list-view]")).toEqual(["look", "look", "none", "none", "none"]);
  expect(marks("[data-thread-list-session]")).toEqual(["going", "going", "turn", "none"]);
  expect(marks("[data-thread-list-mission], [data-thread-list-browser], [data-thread-list-file]").every((mark) => mark === "none")).toBe(true);
  expect(host.querySelector("[data-thread-list-pull] [data-thread-list-mark]"), "a pull request's line has no dot column").toBeNull();
  expect(host.querySelector("[data-thread-list] [data-corner-dot]"), "no dot on a kind's mark").toBeNull();
  const row = host.querySelector<HTMLElement>("[data-thread-list-session='mine']")!;
  const order = [...row.children].map((part) => (part.hasAttribute("data-thread-list-mark") ? "dot" : part.hasAttribute("data-thread-list-session-agent") ? "agent" : part.textContent));
  expect(order.indexOf("agent")).toBe(order.indexOf("dot") + 1);
});

it("names only the pulls of a multi-repository mission, even with the same title and number", async () => {
  const repos = ["back", "front"].map((key) => ({ key, label: key === "back" ? "be" : "fe", root: "/" + key, git: true, worked: true }));
  const pulls = ["back", "front", "other"].map((key) => ({ ...pull(1), url: `https://github.com/o/${key}/pull/1`, title: "Login", stale: key === "back" }));
  const nodes = mission.nodes.map((node, i) => ({ ...node, repos: [{ key: repos[i]!.key }], prs: [pulls[i]!] }));
  const rows = async (members: MissionNode[]) => {
    const { host } = await draw({ model: model({ missions: [{ ...mission, repos, nodes: members }], pulls }) });
    return [...host.querySelectorAll("[data-thread-list-pull] [data-pr-mark]")].map((mark) => [mark.textContent, mark.getAttribute("data-stale")]);
  };
  expect(await rows(nodes)).toEqual([["be #1", "true"], ["fe #1", null], ["#1", null]]);
  expect(await rows(nodes.slice(0, 1))).toEqual([["#1", "true"], ["#1", null], ["#1", null]]);
});

it("keeps the host's number and matches by reference when two mission pulls have different addresses in the list", async () => {
  const reference = (repo: string) => ({
    repository: { host: "gitlab", authority: "gitlab.com", path: "o/" + repo }, number: 1, key: repo + "!1", label: "!1",
    url: `https://gitlab.com/o/${repo}/-/merge_requests/1`, checks_url: "", files_url: "",
  });
  const repos = ["api", "site"].map((key) => ({ key, label: "service", git: true, root: key + "/service", worked: true }));
  const nodes = mission.nodes.map((node, i) => ({ ...node, repos: [{ key: repos[i]!.key }], prs: [{ ...pull(1), url: null, reference: reference(repos[i]!.key) }] }));
  const pulls = [...repos].reverse().map(({ key }) => ({ ...pull(1), reference: reference(key), url: reference(key).url }));
  const { host } = await draw({ model: model({ missions: [{ ...mission, repos, nodes }], pulls }) });
  expect([...host.querySelectorAll("[data-thread-list-pull]")].map((row) => row.textContent)).toEqual(["service (site) !1PR 1", "service (api) !1PR 1"]);
});
