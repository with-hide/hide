// @vitest-environment jsdom
// 모아보기 in the place that holds it (docs/ui-behavior/dashboard.md): which
// page stands where, what a tile says of a page that is not there, and that
// the page opened whole is the View the core named, which Escape in the page
// leaves for the tiles.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { BrowserHost } from "./BrowserDisplay";
import { TooltipProvider } from "./components/ui/tooltip";
import type { DashboardPage } from "./generated/snapshot";
import type { BrowserHostEvent } from "./host";
import { clientI18n } from "./i18n/translator";
import { MainScreen } from "./MainScreen";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { workspaceKey } from "./viewLayout";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
const SHOP = "/work/shop";
const BLOG = "/work/blog";
let container: HTMLElement;
let root: Root;
let events: { kind: string; payload: Record<string, unknown> }[];
let hear: ((event: BrowserHostEvent) => void) | null;
// The one sync loop keeps the bridge it first met, so every test hears through this one.
const sync = vi.fn();
const bridge = { sync, endCycle: vi.fn(), capture: async () => null, command: vi.fn(), onEvent: (listener: typeof hear) => { hear = listener; return () => { hear = null; }; } };

const page = (id: string, given: Partial<DashboardPage>): DashboardPage => ({ id, device_id: "local", checkout_path: SHOP, kind: "file", group: "made", label: `${id}.html`, served: false, state: "plain", at_unix_ms: Date.now(), stays: true, ...given });
const server = (id: string, port: number, given: Partial<DashboardPage> = {}) => page(id, { kind: "address", group: "server", label: `localhost:${port}`, served: true, state: "on", ...given });
const project = (id: string, path: string) => ({ id, label: id, device_id: "local", repo_root: path, agent_scope: { members: [] }, checkouts: [{ id: `${id}:main`, path, tabs: [], strip: [] }] });

function rest(pages: DashboardPage[], more: Partial<SnapshotRest> = {}): SnapshotRest {
  return {
    navigator: { devices: [{ id: "local", kind: "local", label: "This Mac" }, { id: "mini", kind: "remote", label: "Mini" }], workspaces: [project("shop", SHOP), project("blog", BLOG)] },
    status: { remote: [] },
    dashboard: { pages, answers: [] },
    browser_views: [],
    ...more,
  } as unknown as SnapshotRest;
}

async function draw(pages: DashboardPage[], deviceId = "local", projectId: string | null = null) {
  useShellStore.setState({ rest: rest(pages), agents: [], connection: "live" });
  useUiStore.getState().setMainView("gathered");
  useUiStore.getState().setOverview({ projectId, panel: null });
  useUiStore.getState().setGathered({ whole: null, all: false });
  const actions = createActions((event) => { events.push(event as never); return true; });
  await act(async () => root.render(<TooltipProvider><BrowserHost actions={actions} /><MainScreen actions={actions} deviceId={deviceId} /></TooltipProvider>));
}

/** Each group on screen with its tiles, as `group: ids`. */
const groups = () => [...container.querySelectorAll<HTMLElement>("[data-gathered-group]")].map((group) => `${group.dataset.gatheredGroup}: ${[...group.querySelectorAll<HTMLElement>("[data-gathered-page]")].map((tile) => tile.dataset.gatheredPage).join(" ")}`);
const tile = (id: string) => container.querySelector<HTMLElement>(`[data-gathered-page="${id}"]`)!;
const press = (element: Element | null) => act(async () => (element as HTMLElement).click());
const sent = (kind: string) => events.filter((event) => event.kind === kind).map((event) => event.payload);

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  events = [];
  hear = null;
  sync.mockClear();
  vi.stubGlobal("hideHost", { kind: "electron", browser: bridge });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(new DOMRect(10, 80, 900, 600));
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

it("draws the device's pages in their groups, leaves an empty group out and follows the project choice", async () => {
  const pages = [
    page("mine", { group: "pinned", name: "내 투자" }),
    page("board", { group: "pinned", kind: "address", checkout_path: undefined, stays: false }),
    server("web", 3000),
    page("post", { checkout_path: BLOG }),
    page("gone", { checkout_path: "/work/removed" }),
    server("far", 3000, { device_id: "mini" }),
  ];
  await draw(pages);
  expect(groups()).toEqual(["pinned: mine board", "server: web", "made: post"]);
  expect(tile("web").textContent).toContain("shop");
  expect(tile("web").textContent).toContain("localhost:3000");
  await act(async () => useUiStore.getState().setOverview({ projectId: "blog" }));
  expect(groups()).toEqual(["made: post"]);
});

it("shows four of the agents' pages until all are asked for", async () => {
  await draw(["a", "b", "c", "d", "e", "f"].map((id) => page(id, {})));
  expect(groups()).toEqual(["made: a b c d"]);
  const all = container.querySelector("[data-gathered-all]")!;
  expect(all.textContent).toBe("6개 모두 보기");
  await press(all);
  expect(groups()).toEqual(["made: a b c d e f"]);
});

it("says when a stopped server went off, and offers a gone file another or its way out", async () => {
  const stopped = new Date(Date.now() - 86_400_000);
  stopped.setHours(23, 10, 0, 0);
  await draw([server("web", 3000, { group: "pinned", state: "off", stopped_unix_ms: stopped.getTime() }), page("mine", { group: "pinned", state: "missing", label: "invest.html" })]);
  expect(tile("web").textContent).toContain("어제 23:10에 꺼졌어요");
  expect(tile("mine").textContent).toContain("파일이 없어졌어요: invest.html");
  expect(tile("mine").querySelector<HTMLButtonElement>("[data-gathered-open]")!.disabled).toBe(true);
  await press(tile("mine").querySelector("[data-gathered-remove]"));
  expect(sent("dashboard_remove")).toEqual([{ id: "mine" }]);
  await press(tile("mine").querySelector("[data-gathered-choose-again]"));
  expect(document.querySelector('[data-gathered-dialog="mine"]')).not.toBeNull();
});

it("lays the very View the core names over the tab, and Escape in the page returns to the tiles", async () => {
  await draw([server("web", 3000)]);
  await press(tile("web").querySelector("[data-gathered-open]"));
  const [ask] = sent("dashboard_open");
  expect(ask).toMatchObject({ id: "web" });
  const view = { device_id: "local", path: SHOP, display_id: "d7" };
  await act(async () => useShellStore.setState({ rest: rest([server("web", 3000)], {
    dashboard: { pages: [server("web", 3000)], answers: [{ request_id: ask!.request_id as string, id: "web", view }] },
    browser_views: [{ device_id: "local", path: SHOP, area_id: "a1", view_id: "d7", url: "http://localhost:3000/", load: 9 }],
  } as unknown as Partial<SnapshotRest>) }));
  expect(container.querySelector('[data-gathered-slot="d7"]')).not.toBeNull();
  await act(async () => { await new Promise((done) => requestAnimationFrame(() => done(null))); });
  const placed = JSON.stringify(sync.mock.calls.at(-1));
  expect(placed).toContain(JSON.stringify(workspaceKey(view)));
  expect(placed).toContain('"id":"d7"');
  expect(placed).toContain('"escape":true');

  await act(async () => hear!({ kind: "escape", workspace: workspaceKey(view), id: "d7" }));
  expect(container.querySelector("[data-gathered-whole-page]")).toBeNull();
  expect(groups()).toEqual(["server: web"]);
});

it("adds a typed address, and refuses here what is no page", async () => {
  await draw([]);
  expect(container.querySelector("[data-gathered-empty]")).not.toBeNull();
  await press(container.querySelector("[data-gathered-add]"));
  const field = document.querySelector<HTMLInputElement>("[data-gathered-what]")!;
  const type = (value: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const submit = () => press(document.querySelector("[data-gathered-submit]"));
  await type("/work/shop/notes.md");
  await submit();
  expect(document.querySelector("[data-gathered-refused]")?.textContent).toBe("HTML 파일만 붙일 수 있어요");
  await type("localhost:3000");
  await submit();
  const [add] = sent("dashboard_add");
  expect(add).toMatchObject({ device_id: "local", url: "http://localhost:3000" });
  await act(async () => useShellStore.setState({ rest: rest([], { dashboard: { pages: [], answers: [{ request_id: add!.request_id as string, id: "web" }] } } as never) }));
  expect(document.querySelector("[data-gathered-dialog]")).toBeNull();
});
