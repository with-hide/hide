// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { DESK_ROOM_CLOSED } from "./deskRoom";
import type { LinkOpen } from "./generated/hided-ws";
import { clickAsksSystem, linkWhere, type LinkPlace, type LinkPressed } from "./linkOpen";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore, type Screen } from "./ui";
import type { DispatchFn } from "./ws";

// Expected answers are the one link rule (docs/ui-behavior/terminal.md,
// Terminal links; operator decision 2026-12-04): a plain click opens inside
// Hide where the screen shows Views, the modifier hands the link to the
// operating system, and a press in a bot's room never leaves the room.

const front = { device_id: "core", path: "/repo" };
const desk = { device_id: "core", path: "hide:desk" };
const pressed: LinkPressed[] = ["page", "file", "folder", "outside"];
const at = (screen: Screen, seen: { front?: typeof front | null; desk?: typeof desk | null } = {}): LinkPlace => ({ screen, front: seen.front === undefined ? front : seen.front, desk: seen.desk === undefined ? desk : seen.desk });

describe("where a pressed link opens", () => {
  it("hands every link to the system on the modifier, whatever the screen", () => {
    for (const screen of [{ kind: "workspace" }, { kind: "desk" }, { kind: "main" }] as Screen[]) {
      for (const what of pressed) expect(linkWhere(what, true, at(screen))).toEqual({ to: "system" });
    }
  });

  it("opens every link in the Workspace in front on a plain click there", () => {
    for (const what of pressed) expect(linkWhere(what, false, at({ kind: "workspace" }))).toEqual({ to: "workspace", workspace: front });
  });

  it("opens a page, a checkout's file or a file outside every checkout on Hide Bot's desk in a bot's room, and gives the system a folder, which that desk cannot hold", () => {
    expect(linkWhere("page", false, at({ kind: "desk" }))).toEqual({ to: "desk", workspace: desk });
    expect(linkWhere("file", false, at({ kind: "desk" }))).toEqual({ to: "desk", workspace: desk });
    expect(linkWhere("outside", false, at({ kind: "desk" }))).toEqual({ to: "desk", workspace: desk });
    expect(linkWhere("folder", false, at({ kind: "desk" }))).toEqual({ to: "system" });
  });

  it("leaves a screen with no Views, or Hide Bot switched off, to the terminal's rule for no Workspace in front", () => {
    for (const screen of [{ kind: "main" }, { kind: "missions" }, { kind: "automations" }, { kind: "guest", paneId: "p" }] as Screen[]) {
      expect(linkWhere("page", false, at(screen))).toEqual({ to: "none" });
    }
    expect(linkWhere("page", false, at({ kind: "desk" }, { desk: null }))).toEqual({ to: "none" });
    expect(linkWhere("page", false, at({ kind: "workspace" }, { front: null }))).toEqual({ to: "none" });
  });

  it("hands a mail address to the system however it is pressed, on every screen", () => {
    for (const screen of [{ kind: "workspace" }, { kind: "desk" }, { kind: "main" }] as Screen[]) {
      for (const modifier of [false, true]) expect(linkWhere("mail", modifier, at(screen))).toEqual({ to: "system" });
    }
  });

  it("reads a click's modifier as the system, swapped for a web address alone when the default browser is chosen", () => {
    const table = (["hide", "browser"] as LinkOpen[]).flatMap((choice) => pressed.flatMap((what) => [false, true].map((modifier) => [choice, what, modifier, clickAsksSystem(what, modifier, choice)])));
    expect(table).toEqual([
      ["hide", "page", false, false], ["hide", "page", true, true],
      ["hide", "file", false, false], ["hide", "file", true, true],
      ["hide", "folder", false, false], ["hide", "folder", true, true],
      ["hide", "outside", false, false], ["hide", "outside", true, true],
      ["browser", "page", false, true], ["browser", "page", true, false],
      ["browser", "file", false, false], ["browser", "file", true, true],
      ["browser", "folder", false, false], ["browser", "folder", true, true],
      ["browser", "outside", false, false], ["browser", "outside", true, true],
    ]);
  });
});

describe("a link pressed in a conversation or a chip opens as a terminal's does", () => {
  const checkout = { id: "c1", workspace_id: "w1", path: "/repo", exists: true, tabs: [] };
  const rest = {
    navigator: { devices: [{ id: "core", kind: "local" }], workspaces: [{ id: "w1", device_id: "core", path: "/repo", checkouts: [checkout] }] },
    status: { remote: [] },
    workspace_view: { device_id: "core", path: "/repo" },
    desk_view: { device_id: "core", path: "hide:desk", layout: { root: { area: { id: "a1", active: null, displays: [] } }, active_area: "a1", display_count: 0 }, opened: 0 },
  } as unknown as SnapshotRest;
  let sent: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => (sent.push(event), true));
  const host = () => {
    const openPath = vi.fn();
    const external = { open: vi.fn(async (): Promise<{ id: string; name: string; kind: string } | null> => null), read: vi.fn(), describe: vi.fn(), live: vi.fn() };
    Object.assign(window, { hideHost: { kind: "electron", platform: "darwin", probePaths: async (paths: string[]) => paths.map((path) => ({ real: path, kind: path === "/repo" ? "directory" : "file" })), openPath, external } });
    return { openPath, external };
  };
  const kinds = () => sent.map((event) => event.kind);

  beforeEach(() => {
    window.location.hash = "#token=t";
    useShellStore.setState({ rest, desk: { settings: { enabled: true } } as never, agents: [], connection: "live", deskJobs: null });
    sent = [];
  });
  afterEach(() => {
    window.location.hash = "";
    Reflect.deleteProperty(window, "hideHost");
    vi.restoreAllMocks();
    useShellStore.setState({ rest: null, desk: null });
  });

  it("opens a web address as a page of the Workspace in front, or of Hide Bot's desk in a bot's room, that thread's own in a thread, and in the default browser on the modifier", () => {
    const browser = vi.spyOn(window, "open").mockReturnValue(null);
    useUiStore.setState({ screen: { kind: "workspace" } });
    actions.openLink("https://example.com/a", false, "w1:p1");
    useUiStore.setState({ screen: { kind: "desk" }, deskRoom: DESK_ROOM_CLOSED });
    actions.openLink("https://example.com/b", false);
    // Operator decision 2026-12-04: each thread has its own desk, so a link pressed in thread 12 opens on 12's.
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, tab: "threads", thread: 12, shown: true } });
    actions.openLink("https://example.com/t", false);
    expect(sent.map((event) => [event.kind, (event.payload as { url: string; workspace: unknown }).url, (event.payload as { workspace: unknown }).workspace])).toEqual([
      ["browser_open", "https://example.com/a", front],
      ["browser_open", "https://example.com/b", desk],
      ["browser_open", "https://example.com/t", { device_id: "core", path: "hide:desk/thread/12" }],
    ]);
    actions.openLink("https://example.com/c", true);
    expect(browser).toHaveBeenCalledWith("https://example.com/c", "_blank", "noopener,noreferrer");
    expect(sent).toHaveLength(3);
  });

  it("follows the operator's choice of the default browser for a clicked web address, the modifier opening it in Hide, and leaves a named choice as named", () => {
    const browser = vi.spyOn(window, "open").mockReturnValue(null);
    useShellStore.setState({ rest: { ...rest, ui_state: { link_open: "browser" } } as unknown as SnapshotRest });
    useUiStore.setState({ screen: { kind: "workspace" } });
    actions.openClickedLink("https://example.com/a", false, "w1:p1");
    expect(browser).toHaveBeenCalledWith("https://example.com/a", "_blank", "noopener,noreferrer");
    expect(sent).toEqual([]);
    actions.openClickedLink("https://example.com/b", true, "w1:p1");
    expect(sent.map((event) => [event.kind, (event.payload as { url: string }).url])).toEqual([["browser_open", "https://example.com/b"]]);
    // A menu's Open in default browser and a help link name the browser; Open in Hide names Hide.
    actions.openLink("https://example.com/c", true);
    actions.openLink("https://example.com/d", false, "w1:p1");
    expect(browser).toHaveBeenLastCalledWith("https://example.com/c", "_blank", "noopener,noreferrer");
    expect(sent.map((event) => (event.payload as { url: string }).url)).toEqual(["https://example.com/b", "https://example.com/d"]);
  });

  it("hands a clicked mail address to the system's mail app under either Opening setting, with or without the modifier", () => {
    const browser = vi.spyOn(window, "open").mockReturnValue(null);
    useUiStore.setState({ screen: { kind: "workspace" } });
    for (const linkOpen of ["hide", "browser"] as LinkOpen[]) {
      useShellStore.setState({ rest: { ...rest, ui_state: { link_open: linkOpen } } as unknown as SnapshotRest });
      for (const modifier of [false, true]) actions.openClickedLink("mailto:team@example.com", modifier, "w1:p1");
    }
    expect(browser.mock.calls).toEqual(Array.from({ length: 4 }, () => ["mailto:team@example.com", "_blank", "noopener,noreferrer"]));
    expect(sent).toEqual([]);
  });

  it("opens a palette pick of an HTML file, and its pick to the side, as its source, the side pick beside the active area", () => {
    useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator, focused_workspace_id: "w1", focused_checkout_id: "c1" } } as unknown as SnapshotRest });
    actions.openIndexEntry("/repo/index.html");
    actions.openIndexEntryBeside("/repo/index.html");
    expect(sent.filter((event) => event.kind === "file_open").map((event) => event.payload)).toEqual([
      expect.objectContaining({ path: "/repo/index.html", preview: true, source: true }),
      expect.objectContaining({ path: "/repo/index.html", preview: false, beside: true, source: true }),
    ]);
  });

  it("opens a checkout's file chip on Hide Bot's desk in a bot's room, and in its default application on the modifier", () => {
    const { openPath } = host();
    useUiStore.setState({ screen: { kind: "desk" } });
    actions.openFileLink({ kind: "project", path: "/repo/plan.md", device: "core", root: "/repo" }, false);
    expect(kinds()).toEqual(["desk_view_open"]);
    actions.openFileLink({ kind: "project", path: "/repo/plan.md", device: "core", root: "/repo" }, true);
    expect(openPath).toHaveBeenCalledWith("/repo/plan.md");
    expect(kinds()).toEqual(["desk_view_open"]);
  });

  it("opens a file outside every checkout on the thread's own desk in a bot's room by its grant alone, as in the Workspace in front there, and a folder in the system", async () => {
    const { openPath, external } = host();
    const grant = { id: "0123456789abcdef0123456789abcdef", name: "shot.png", kind: "image" };
    external.open.mockResolvedValue(grant);
    useUiStore.setState({ screen: { kind: "desk" }, deskRoom: { ...DESK_ROOM_CLOSED, tab: "threads", thread: 12, shown: true } });
    actions.openFileLink({ kind: "outside", path: "/tmp/shot.png", folder: false }, false);
    await vi.waitFor(() => expect(kinds()).toEqual(["desk_view_open"]));
    expect(sent[0]?.payload).toEqual(expect.objectContaining({ kind: "outside", grant: grant.id, name: "shot.png", file_kind: "image", thread: 12, request_id: expect.any(String) }));
    expect(JSON.stringify(sent)).not.toContain("/tmp/shot.png");
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
    useUiStore.setState({ screen: { kind: "workspace" } });
    actions.openFileLink({ kind: "outside", path: "/tmp/shot.png", folder: false }, false, "w1:p1");
    await vi.waitFor(() => expect(kinds()).toEqual(["desk_view_open", "external_open"]));
    expect(external.open).toHaveBeenCalledTimes(2);
    useUiStore.setState({ screen: { kind: "desk" } });
    actions.openFileLink({ kind: "outside", path: "/tmp/shots", folder: true }, false);
    expect(openPath).toHaveBeenCalledWith("/tmp/shots");
    expect(openPath).toHaveBeenCalledTimes(1);
  });

  it("opens a terminal's link to a checkout's file on Hide Bot's desk in a bot's room, never leaving the room", async () => {
    host();
    useUiStore.setState({ screen: { kind: "desk" } });
    actions.openTerminalPath({ real: "/repo/plan.md", kind: "file" }, null, null, false, "auto", "w1:p1");
    await vi.waitFor(() => expect(kinds()).toEqual(["desk_view_open"]));
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
  });
});
