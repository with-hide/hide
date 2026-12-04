// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { linkWhere, type LinkPressed } from "./linkOpen";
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

describe("where a pressed link opens", () => {
  it("hands every link to the system on the modifier, whatever the screen", () => {
    for (const screen of [{ kind: "workspace" }, { kind: "desk" }, { kind: "main" }] as Screen[]) {
      for (const what of pressed) expect(linkWhere(what, true, screen, front, desk)).toEqual({ to: "system" });
    }
  });

  it("opens every link in the Workspace in front on a plain click there", () => {
    for (const what of pressed) expect(linkWhere(what, false, { kind: "workspace" }, front, desk)).toEqual({ to: "workspace", workspace: front });
  });

  it("opens a page or a checkout's file on Hide Bot's desk in a bot's room, and gives the system what that desk cannot hold", () => {
    expect(linkWhere("page", false, { kind: "desk" }, front, desk)).toEqual({ to: "desk", workspace: desk });
    expect(linkWhere("file", false, { kind: "desk" }, front, desk)).toEqual({ to: "desk", workspace: desk });
    expect(linkWhere("folder", false, { kind: "desk" }, front, desk)).toEqual({ to: "system" });
    expect(linkWhere("outside", false, { kind: "desk" }, front, desk)).toEqual({ to: "system" });
  });

  it("leaves a screen with no Views, or Hide Bot switched off, to the terminal's rule for no Workspace in front", () => {
    for (const screen of [{ kind: "main" }, { kind: "missions" }, { kind: "automations" }, { kind: "guest", paneId: "p" }] as Screen[]) {
      expect(linkWhere("page", false, screen, front, desk)).toEqual({ to: "none" });
    }
    expect(linkWhere("page", false, { kind: "desk" }, front, null)).toEqual({ to: "none" });
    expect(linkWhere("page", false, { kind: "workspace" }, null, desk)).toEqual({ to: "none" });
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
    const external = { open: vi.fn(async () => null), read: vi.fn(), describe: vi.fn(), live: vi.fn() };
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

  it("opens a web address as a page of the Workspace in front, or of Hide Bot's desk in a bot's room, and in the default browser on the modifier", () => {
    const browser = vi.spyOn(window, "open").mockReturnValue(null);
    useUiStore.setState({ screen: { kind: "workspace" } });
    actions.openLink("https://example.com/a", false, "w1:p1");
    useUiStore.setState({ screen: { kind: "desk" } });
    actions.openLink("https://example.com/b", false);
    expect(sent.map((event) => [event.kind, (event.payload as { url: string; workspace: unknown }).url, (event.payload as { workspace: unknown }).workspace])).toEqual([
      ["browser_open", "https://example.com/a", front],
      ["browser_open", "https://example.com/b", desk],
    ]);
    actions.openLink("https://example.com/c", true);
    expect(browser).toHaveBeenCalledWith("https://example.com/c", "_blank", "noopener,noreferrer");
    expect(sent).toHaveLength(2);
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

  it("hands a file outside every checkout to the system in a bot's room, and opens it in Hide in a Workspace", async () => {
    const { openPath, external } = host();
    useUiStore.setState({ screen: { kind: "desk" } });
    actions.openFileLink({ kind: "outside", path: "/tmp/shot.png", folder: false }, false);
    expect(openPath).toHaveBeenCalledWith("/tmp/shot.png");
    expect(external.open).not.toHaveBeenCalled();
    useUiStore.setState({ screen: { kind: "workspace" } });
    actions.openFileLink({ kind: "outside", path: "/tmp/shot.png", folder: false }, false, "w1:p1");
    await vi.waitFor(() => expect(external.open).toHaveBeenCalledWith("/tmp/shot.png", "auto"));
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
