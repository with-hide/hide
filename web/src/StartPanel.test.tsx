// @vitest-environment jsdom
import { Blob as NodeBlob } from "node:buffer";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { StartPanelHost } from "./StartPanel";
import { TooltipProvider } from "./components/ui/tooltip";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { START_TRAY, useStartPanel, type StartPreset } from "./startDraft";
import { configureAttachments, receiveAttachmentRefusal, receiveStartWords } from "./attachments";
import { trayFiles } from "./deskComposer";
import { HANDED_ANSWER_MS } from "./computerWork";
import type { RemoteWorkResult } from "./remoteView";
import { checkoutKey, worktreeKey } from "./startTargets";
import { useUiStore } from "./ui";

const canvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => canvas.restore());

it("shows a signed-out warning only when the chosen target runs on the machine whose login was checked", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const panel = useStartPanel.getState();
  const remote = "herdr-fixture-named-session";
  const project = { id: "remote-project", label: "new-project", path: "/remote/new-project", device_id: remote, remote_target_id: remote, registered: true, temporary: false, is_git: false, checkouts: [{ id: "remote-checkout", workspace_id: "remote-project", label: "main", path: "/remote/new-project", exists: true, is_primary: true }] };
  const snapshot = {
    navigator: {
      focused_device_id: remote,
      workspaces: [{ id: "local-project", label: "local", path: "/local/p", device_id: "core-machine", registered: true, temporary: false, is_git: false, checkouts: [{ id: "local-checkout", workspace_id: "local-project", label: "local", path: "/local/p", exists: true, is_primary: true }] }],
      devices: [
        { id: "core-machine", kind: "local", label: "Core machine", state: "local" },
        { id: remote, kind: "remote", label: "Fixture named session", state: "ready", kit: { busy: false, components: [], agents: [{ id: "claude-code", availability: "available", enabled: true, chosen: true }] } },
      ],
    },
    ui_state: { agent_start: { kind: "claude", models: {} } },
    status: {
      background_ai: { providers: [{ id: "claude", agent: "claude-code", state: "needs_login", selectable: false, models: [] }] },
      remote: [{ target_id: remote, state: "connected", session: { workspaces: [project] } }],
    },
  } as unknown as SnapshotRest;
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const warning = () => container.querySelector('[data-start-not-signed-in="claude"]');
  try {
    await act(async () => {
      useShellStore.setState({ rest: snapshot, connection: "live" });
      useUiStore.setState({ screen: { kind: "main" }, overlay: "none", workspaceDialog: null });
      useStartPanel.getState().open(false, { projectId: project.id, kind: "claude" });
      root.render(<TooltipProvider><StartPanelHost actions={createActions(() => true)} /></TooltipProvider>);
    });
    expect(container.querySelector("[data-start-target]")?.getAttribute("data-start-target")).toBe(checkoutKey(remote, project.path));
    expect(container.querySelector("[data-agent-kind]")?.getAttribute("data-agent-kind")).toBe("claude");
    expect(warning()).toBeNull();
    await act(async () => useStartPanel.getState().setTarget(checkoutKey("core-machine", "/local/p")));
    expect(warning()?.textContent).toContain("Not signed in");
    await act(async () => useStartPanel.getState().setTarget(checkoutKey(remote, project.path)));
    expect(warning()).toBeNull();
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    useStartPanel.setState(panel, true);
    vi.unstubAllGlobals();
  }
});

function targetSnapshot(connected: boolean) {
  const remote = "mini";
  const checkouts = [
    { id: "c-main", workspace_id: "w-hide", label: "hide", branch: "main", path: "/hide", exists: true, is_primary: true },
    { id: "c-tree", workspace_id: "w-hide", label: "rail", branch: "fix/rail", path: "/hide.worktrees/rail", exists: true, is_worktree: true },
  ];
  const remoteProject = { id: "w-app", label: "app", path: "/srv/app", device_id: remote, remote_target_id: remote, registered: true, temporary: false, checkouts: [{ id: "m-main", workspace_id: "w-app", label: "app", branch: "main", path: "/srv/app", exists: true, is_primary: true }] };
  return ({
    navigator: {
      focused_device_id: "core", focused_checkout_id: "c-tree",
      devices: [{ id: "core", kind: "local", label: "This Mac", state: "local" }, { id: remote, kind: "remote", label: "mini", state: "ready" }],
      workspaces: [{ id: "w-hide", label: "hide", path: "/hide", device_id: "core", registered: true, temporary: false, is_git: true, branches: ["main", "dev"], checkouts }],
    },
    ui_state: { agent_start: { kind: "claude", models: {} } },
    status: { remote: [{ target_id: remote, state: connected ? "connected" : "not_connected", session: connected ? { workspaces: [remoteProject] } : null }] },
  }) as unknown as SnapshotRest;
}

it("searches only the selected device and checkout and stops when the device goes offline", async () => {
  await withPanel(async ({ render, events, q }) => {
    await render(targetSnapshot(true), "w-hide");
    const draft = useStartPanel.getState();
    const field = q("[data-start-text]") as HTMLTextAreaElement;
    const reply = (device_id: string, root_path: string, relative_path: string, browse = true) => act(async () => {
      useShellStore.getState().applyFrame({ type: "file_index_result", payload: { browse, device_id, root_path, query: "ts", files: [{ relative_path, path: root_path + "/" + relative_path }], indexing: false, truncated: false, unavailable: null } });
    });
    await act(async () => {
      draft.setTarget(checkoutKey("core", "/hide.worktrees/rail"));
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, "검토 @ts");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    const requests = () => events.filter((event) => event.kind === "file_index").map((event) => event.payload);
    await vi.waitFor(() => expect(requests()).toEqual([{ root: "/hide.worktrees/rail", query: "ts", browse: true }]));
    // An Explorer filter can answer the same search before and after Start.
    await reply("core", "/hide.worktrees/rail", "first.ts", false);
    await reply("core", "/hide.worktrees/rail", "local.ts");
    expect(useShellStore.getState().fileIndex?.files[0]?.relative_path).toBe("first.ts");
    await reply("core", "/hide.worktrees/rail", "second.ts", false);
    expect(q('[data-desk-mention-file="local.ts"]')).not.toBeNull();
    await act(async () => draft.setTarget(worktreeKey("core", "/hide")));
    expect(q("[data-desk-mention-file]")).toBeNull();
    await vi.waitFor(() => expect(requests().at(-1)).toEqual({ root: "/hide", query: "ts", browse: true }));
    await act(async () => draft.setTarget(checkoutKey("mini", "/srv/app")));
    expect(field.value).toBe("검토 @ts");
    expect(q("[data-desk-mention-file]")).toBeNull();
    await vi.waitFor(() => expect(requests().at(-1)).toEqual({ device_id: "mini", root: "/srv/app", query: "ts", browse: true }));
    await reply("core", "/srv/app", "wrong-device.ts");
    expect(q("[data-desk-mention-file]")).toBeNull();
    await reply("mini", "/other", "wrong-root.ts");
    expect(q("[data-desk-mention-file]")).toBeNull();
    await act(async () => {
      useShellStore.getState().applyFrame({ type: "file_index_result", payload: { browse: true, device_id: "mini", root_path: "/srv/app", query: "ts", unavailable: "path.outside_checkout" } });
    });
    expect(q("[data-desk-mention-menu]")?.textContent).toContain("outside this checkout");
    await reply("mini", "/srv/app", "remote.ts");
    expect(q('[data-desk-mention-file="remote.ts"]')).not.toBeNull();
    await act(async () => useShellStore.setState({ rest: targetSnapshot(false) }));
    expect(q("[data-desk-mention-menu]")).toBeNull();
    expect(field.value).toBe("검토 @ts");
    expect(requests()).toHaveLength(3);
  });
});

it.each([
  { outcome: "nothing matches", unavailable: null },
  { outcome: "the checkout cannot be read", unavailable: "path.outside_checkout" },
])("holds Enter while searching, then starts with the literal text when $outcome", async ({ unavailable }) => {
  await withPanel(async ({ render, events, q }) => {
    await render(targetSnapshot(true), "w-hide");
    const field = q("[data-start-text]") as HTMLTextAreaElement;
    const prompt = "설치 @types/node";
    const starts = () => events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
    const enter = (repeat = false) => act(async () => {
      field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", repeat, bubbles: true, cancelable: true }));
    });
    const reply = (indexing: boolean) => act(async () => {
      useShellStore.getState().applyFrame({
        type: "file_index_result",
        payload: { browse: true, device_id: "core", root_path: "/hide", query: "types/node", files: [], indexing, unavailable: indexing ? null : unavailable },
      });
    });
    await act(async () => {
      useStartPanel.getState().setTarget(checkoutKey("core", "/hide"));
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, prompt);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    expect(q("[data-desk-mention-menu]")).not.toBeNull();
    await enter();
    expect(starts()).toHaveLength(0);
    await reply(true);
    await enter();
    expect(starts()).toHaveLength(0);
    await reply(false);
    await enter(true);
    expect(starts()).toHaveLength(0);
    await enter();
    expect(starts()).toMatchObject([{ prompt }]);
  });
});

it("stops requesting matches for a dismissed word even while typing continues", async () => {
  await withPanel(async ({ render, events, q }) => {
    await render(targetSnapshot(true), "w-hide");
    const field = q("[data-start-text]") as HTMLTextAreaElement;
    const type = (value: string) => act(async () => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, value);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    vi.useFakeTimers();
    try {
      await type("@src");
      expect(q("[data-desk-mention-menu]")).not.toBeNull();
      await act(async () => { field.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
      await type("@src/lo");
      await act(async () => { await vi.advanceTimersByTimeAsync(300); });
      expect(q("[data-desk-mention-menu]")).toBeNull();
      expect(events.filter((event) => event.kind === "file_index")).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });
});

it("keeps a picked path as plain text when the target changes", async () => {
  await withPanel(async ({ render, q }) => {
    await render(targetSnapshot(true), "w-hide");
    const field = q("[data-start-text]") as HTMLTextAreaElement;
    const draft = useStartPanel.getState();
    await act(async () => {
      draft.setTarget(checkoutKey("core", "/hide"));
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, "@");
      field.dispatchEvent(new Event("input", { bubbles: true }));
      useShellStore.getState().applyFrame({ type: "file_index_result", payload: { browse: true, device_id: "core", root_path: "/hide", query: "", files: [{ relative_path: "src/", path: "/hide/src" }] } });
    });
    await act(async () => q('[data-desk-mention-file="src/"]')!.click());
    expect(field.value).toBe("@src/ ");
    expect(q("[data-desk-mention-menu]")).toBeNull();
    await act(async () => draft.setTarget(checkoutKey("mini", "/srv/app")));
    expect(field.value).toBe("@src/ ");
    expect(q("[data-desk-mention-menu]")).toBeNull();
  });
});

it("asks which project and which branch, offers a new branch, and holds a start whose device stopped answering", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = () => {};
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const panel = useStartPanel.getState();
  const events: { kind: string; payload: unknown }[] = [];
  const remote = "mini";
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const q = (selector: string) => document.querySelector<HTMLElement>(selector);
  const press = async (selector: string) => act(async () => q(selector)!.click());
  try {
    await act(async () => {
      useShellStore.setState({ rest: targetSnapshot(true), connection: "live" });
      useUiStore.setState({ screen: { kind: "workspace" }, overlay: "none", workspaceDialog: null });
      useStartPanel.getState().open(false);
      root.render(<TooltipProvider><StartPanelHost actions={createActions((event) => { events.push(event as never); return true; })} /></TooltipProvider>);
    });
    // The checkout in front is where the start goes: its project, then its branch.
    expect(q("[data-start-project]")?.textContent).toBe("hide");
    expect(q("[data-start-branch]")?.getAttribute("data-start-branch")).toBe(checkoutKey("core", "/hide.worktrees/rail"));
    expect(q("[data-start-branch]")?.textContent).toBe("fix/rail");
    expect(q("[data-device-chip]")).toBeNull();

    await press("[data-start-branch]");
    const rows = [...document.querySelectorAll("[data-start-branch-menu] [data-start-target-option]")].map((row) => row.textContent);
    expect(rows).toEqual(["mainmain", "fix/railcurrent"]);
    expect(q("[data-start-new-branch]")).not.toBeNull();

    // A new branch takes the branch chip's place until it is named or given up.
    await press("[data-start-new-branch]");
    expect(q("[data-start-branch]")).toBeNull();
    expect(q("[data-start-submit]")).toHaveProperty("disabled", true);
    await press("[data-start-cancel-new-branch]");
    expect(q("[data-start-branch]")?.getAttribute("data-start-branch")).toBe(checkoutKey("core", "/hide"));

    // Another device's project shows that device, and a device that stops answering keeps the pick and locks the start.
    await act(async () => useStartPanel.getState().setTarget(checkoutKey(remote, "/srv/app")));
    expect(q("[data-device-chip]")?.textContent).toBe("mini");
    expect(q("[data-start-submit]")).toHaveProperty("disabled", false);
    await act(async () => useShellStore.setState({ rest: targetSnapshot(false) }));
    expect(q("[data-start-target]")?.getAttribute("data-start-target")).toBe(checkoutKey(remote, "/srv/app"));
    expect(q("[data-start-offline]")?.textContent).toContain("mini · not connected");
    expect(q("[data-start-submit]")).toHaveProperty("disabled", true);
    await press("[data-start-reconnect]");
    expect(events.at(-1)).toMatchObject({ kind: "retry_connect", payload: { target_id: remote } });
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    useStartPanel.setState(panel, true);
    vi.unstubAllGlobals();
  }
});

it("offers Add a project in place of Start when the device has no project, and opens it on that device (PRD retire-hide-home B1)", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const panel = useStartPanel.getState();
  const snapshot = {
    navigator: { focused_device_id: "core", devices: [{ id: "core", kind: "local", label: "This Mac", state: "local" }], workspaces: [] },
    ui_state: { agent_start: { kind: "claude", models: {} } },
    status: {},
  } as unknown as SnapshotRest;
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const q = (selector: string) => document.querySelector<HTMLElement>(selector);
  try {
    await act(async () => {
      useShellStore.setState({ rest: snapshot, connection: "live" });
      useUiStore.setState({ screen: { kind: "main" }, overlay: "none", workspaceDialog: null, addProjectDevice: null });
      useStartPanel.getState().open(false);
      root.render(<TooltipProvider><StartPanelHost actions={createActions(() => true)} /></TooltipProvider>);
    });
    expect(q("[data-start-submit]")).toBeNull();
    expect(q("[data-start-add-project]")?.textContent).toBe("Add project");
    expect(q("[data-start-target]")?.getAttribute("data-start-target")).toBe("");
    await act(async () => q("[data-start-add-project]")!.click());
    expect(useUiStore.getState().overlay).toBe("add_project");
    expect(useUiStore.getState().addProjectDevice).toBe("core");
    expect(useStartPanel.getState().isOpen).toBe(false);
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    useStartPanel.setState(panel, true);
    vi.unstubAllGlobals();
  }
});

const profileFixture = {
  listed: (id: string, name: string) => ({ id, kind: "claude-code", name, account: `/home/me/accounts/${name}`, program: null, env_keys: [], version: 1, install: "own", folder: null, hook: null, skill: null, startable: true }),
  project: (id: string) => ({ id, label: id, path: `/local/${id}`, device_id: "core-machine", registered: true, temporary: false, is_git: false, checkouts: [{ id: `${id}-main`, workspace_id: id, label: "main", path: `/local/${id}`, exists: true, is_primary: true }] }),
};

/** A core machine with projects `blog` and `docs`, the given profiles and the core's automatic choice per project. */
function profileSnapshot(profiles: unknown, automatic: Record<string, string>, projectProfile: string | null = null) {
  return {
    navigator: {
      focused_device_id: "core-machine",
      workspaces: [profileFixture.project("blog"), profileFixture.project("docs")],
      devices: [{ id: "core-machine", kind: "local", label: "Core machine", state: "local", kit: { busy: false, components: [], agents: [{ id: "claude-code", label: "Claude Code", availability: "available", enabled: true, chosen: true }], profiles } }],
    },
    ui_state: {
      agent_start: { kind: "claude", models: {} },
      project_settings: projectProfile ? { blog: { version: 1, device_id: "core-machine", root: "/local/blog", agent_profiles: { "claude-code": projectProfile } } } : {},
    },
    status: { start_profiles: Object.fromEntries(Object.entries(automatic).map(([id, profile]) => [id, { device_id: "core-machine", root: `/local/${id}`, profiles: { "claude-code": profile } }])) },
  } as unknown as SnapshotRest;
}

const weeklyLimits = (used: number) => ({ state: "reading", freshness: "fresh", observed_at_ms: Date.now(), value: { windows: [{ kind: "weekly", scope: { kind: "all" }, outcome: { state: "open", used_percent: used, resets_at_s: Date.now() / 1000 + 3600 } }] } });

async function withPanel(run: (panel: { render: (rest: SnapshotRest, project?: string, agent?: StartPreset["agent"]) => Promise<void>; events: { kind: string; payload: Record<string, unknown> }[]; q: (selector: string) => HTMLElement | null; openItems: () => Promise<void>; pickItem: (key: string) => Promise<void>; root: ReturnType<typeof createRoot> }) => Promise<void>) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = () => {};
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const panel = useStartPanel.getState();
  const events: { kind: string; payload: Record<string, unknown> }[] = [];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const q = (selector: string) => document.body.querySelector<HTMLElement>(selector);
  const key = async (element: HTMLElement) => {
    element.focus();
    await act(async () => { element.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  };
  try {
    await run({
      root,
      events,
      q,
      render: async (rest, project = "blog", agent = undefined) => {
        await act(async () => {
          useShellStore.setState({ rest, connection: "live" });
          useUiStore.setState({ screen: { kind: "main" }, overlay: "none", workspaceDialog: null });
          useStartPanel.setState(panel, true);
          useStartPanel.getState().open(false, { projectId: project, kind: "claude", agent });
          root.render(<TooltipProvider><StartPanelHost actions={createActions((event) => { events.push(event as never); return true; })} /></TooltipProvider>);
        });
      },
      openItems: () => key(q("[data-agent-item], [data-agent-kind]")!),
      pickItem: (item) => key(q(`[data-agent-item-option="${item}"]`)!),
    });
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    useStartPanel.setState(panel, true);
    vi.unstubAllGlobals();
  }
}

it("lists each agent with its profiles as items, shows the core's choice chosen and starts the item shown, the built-in one included (agent-profiles-phase2 B1-B5)", async () => {
  await withPanel(async ({ render, events, q, openItems, pickItem, root }) => {
    const started = () => events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
    // No profile on the machine: the agent names alone, no profile menu, no figure, and the start names none (B1).
    await render(profileSnapshot({ state: "listed", version: 1, profiles: [], defaults: {} }, { blog: "default" }));
    expect(q("[data-profile-pick]")).toBeNull();
    await openItems();
    expect(document.querySelectorAll("[data-slot=select-item-trailing]")).toHaveLength(0);
    expect(q('[data-agent-kind-option="claude"]')?.textContent).toBe("Claude");
    // The screen is as before, but a machine that keeps profiles is started on the item shown: the core would pick again at start (D-02).
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ provider: "claude", profile: "default" });
    await act(async () => root.render(<></>));

    // Profiles on the machine: one item each, the project's work chosen, no profile menu beside the agent (B2).
    const profiles = { state: "listed", version: 2, profiles: [profileFixture.listed("p-work", "work"), profileFixture.listed("p-side", "side")], defaults: { "claude-code": "p-side" } };
    await render(profileSnapshot(profiles, { blog: "p-work" }, "p-work"));
    expect(q("[data-profile-pick]")).toBeNull();
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/p-work");
    await openItems();
    const claude = [...document.querySelectorAll("[data-agent-item-option^='claude/']")].map((option) => option.getAttribute("data-agent-item-option"));
    expect(claude).toEqual(["claude/default", "claude/p-work", "claude/p-side"]);
    expect(q('[data-agent-item-option="claude/p-side"]')?.textContent).toContain("Claude Code · side");
    // Without a reading every item says it does not know (B3).
    expect(q('[data-agent-item-option="claude/p-work"]')?.textContent).toContain("—");
    // The chosen item starts as shown, though nothing was picked (D-02, B5).
    await pickItem("claude/p-work");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ checkout_path: "/local/blog", provider: "claude", profile: "p-work" });
    await act(async () => root.render(<></>));

    // `Claude Code` is the built-in account whatever the project preselected (B4).
    await render(profileSnapshot(profiles, { blog: "p-work" }, "p-work"));
    await openItems();
    await pickItem("claude/default");
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/default");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ provider: "claude", profile: "default" });
    await act(async () => root.render(<></>));

    // Asked for an account, such as one just added, it opens on that one; on another device it says nothing of it.
    for (const [deviceId, shown] of [["core-machine", "claude/p-side"], ["elsewhere", "claude/p-work"]] as const) {
      await render(profileSnapshot(profiles, { blog: "p-work" }, "p-work"), "blog", { kind: "claude", profile: "p-side", deviceId });
      expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe(shown);
      await act(async () => root.render(<></>));
    }
  });
});

it("keeps the Overview in front when an Overview project's + opened the panel, and brings the Workspace forward otherwise (issue 2514)", async () => {
  await withPanel(async ({ render, events, q }) => {
    const started = () => events.filter((event) => event.kind === "agent_start_in_checkout");
    // From an Overview project's `+`: the start goes to that project and the Overview over the Workspace stays.
    await render(profileSnapshot({ state: "listed", version: 1, profiles: [], defaults: {} }, { blog: "default" }), "docs");
    await act(async () => {
      useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: true, opening: null });
      useStartPanel.getState().open(false, { projectId: "docs" }, true);
    });
    expect(q("[data-start-target]")?.getAttribute("data-start-target")).toBe(checkoutKey("core-machine", "/local/docs"));
    await act(async () => q("[data-start-submit]")!.click());
    expect(started()).toHaveLength(1);
    expect(started()[0]!.payload).toMatchObject({ checkout_path: "/local/docs" });
    expect(useUiStore.getState()).toMatchObject({ overviewOpen: true, opening: null });
    // The answer follows what was sent: a device's new worktree is not opened either.
    expect(useStartPanel.getState().present).toBe(false);

    // Any other open presents the started pane: the Overview gives way to the opening.
    await act(async () => {
      useStartPanel.setState({ request: null });
      useStartPanel.getState().open(false, { projectId: "docs" });
    });
    await act(async () => q("[data-start-submit]")!.click());
    expect(started()).toHaveLength(2);
    expect(useUiStore.getState().overviewOpen).toBe(false);
    expect(useUiStore.getState().opening?.target).toMatchObject({ startRequestId: started()[1]!.payload.request_id });
    expect(useStartPanel.getState().present).toBe(true);
  });
});

it("shows each item's account usage left, the same figure on two items of one account, and a dash where it is not known (agent-profiles-phase2 B3, D-11)", async () => {
  await withPanel(async ({ render, q, openItems }) => {
    const profiles = { state: "listed", version: 2, profiles: [profileFixture.listed("p-work", "work"), profileFixture.listed("p-also", "also"), profileFixture.listed("p-gate", "gate")], defaults: {} };
    useShellStore.setState({
      usage: { nodes: [{ node: "core-machine", agents: [{ agent: "claude", limits: weeklyLimits(60), consumption: { state: "unsupported" }, profiles: [{ id: "p-work", limits: weeklyLimits(28) }, { id: "p-also", shared: true, limits: weeklyLimits(28) }, { id: "p-gate", limits: { state: "unavailable", cause: "no_account", last_checked_at_ms: null } }] }] }] },
    } as never);
    try {
      await render(profileSnapshot(profiles, { blog: "default" }));
      await openItems();
      const text = (item: string) => q(`[data-agent-item-option="claude/${item}"]`)?.textContent ?? "";
      expect(text("default")).toContain("40% left");
      expect(text("p-work")).toContain("72% left");
      expect(text("p-also")).toContain("72% left");
      expect(text("p-gate")).toContain("—");
    } finally {
      useShellStore.setState({ usage: null } as never);
    }
  });
});

it("shows the core's choice for another project and opens again on the core's choice rather than the last pick (agent-profiles I-1.8)", async () => {
  await withPanel(async ({ render, q, openItems, pickItem, root }) => {
    const profiles = { state: "listed", version: 2, profiles: [profileFixture.listed("p-work", "work"), profileFixture.listed("p-side", "side")], defaults: {} };
    const rest = profileSnapshot(profiles, { blog: "p-side", docs: "default" });
    await render(rest);
    await openItems();
    await pickItem("claude/p-work");
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/p-work");
    await act(async () => useStartPanel.getState().setTarget(checkoutKey("core-machine", "/local/docs")));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/default");
    await act(async () => root.render(<></>));
    await render(rest);
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/p-side");
  });
});

it("opens a profile item on its own default model when the remembered model is not in its list, and sends the listed one as it is (agent-profiles-phase2 B5)", async () => {
  await withPanel(async ({ render, events, q, openItems, pickItem, root }) => {
    const profiles = { state: "listed", version: 2, profiles: [profileFixture.listed("p-gate", "gate")], defaults: {} };
    const rest = profileSnapshot(profiles, { blog: "p-gate" }) as unknown as { ui_state: { agent_start: unknown }; status: Record<string, unknown> };
    rest.ui_state.agent_start = { kind: "claude", models: { claude: "opus" } };
    rest.status.background_ai = { providers: [{ id: "claude", agent: "claude-code", state: "ready", selectable: true, models: ["opus", "sonnet"], profile_models: [{ profile: "p-gate", version: 1, models: ["deepseek-v4", "glm-5"], model_labels: { "deepseek-v4": "DeepSeek V4" }, models_fixed: false }] }] };
    await render(rest as unknown as SnapshotRest);
    const started = () => events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
    // The remembered `opus` is the agent's, not this item's: the item opens on its default.
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ profile: "p-gate" });
    expect(started().at(-1)).not.toHaveProperty("model");
    await act(async () => root.render(<></>));
    await render(rest as unknown as SnapshotRest);
    // The item's own models show their labels and are sent by value.
    const model = q("[data-agent-model-kind]");
    expect(model).not.toBeNull();
    expect(model!.hasAttribute("disabled")).toBe(false);
    model!.focus();
    await act(async () => { model!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
    expect([...document.querySelectorAll("[data-agent-model-option]")].map((row) => row.getAttribute("data-agent-model-option"))).toEqual(["deepseek-v4", "glm-5"]);
    expect(q('[data-agent-model-option="deepseek-v4"]')?.textContent).toBe("DeepSeek V4");
    const option = q('[data-agent-model-option="deepseek-v4"]')!;
    option.focus();
    await act(async () => { option.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ profile: "p-gate", model: "deepseek-v4" });
    // The built-in item takes the agent's remembered model again.
    await act(async () => root.render(<></>));
    await render(rest as unknown as SnapshotRest);
    await openItems();
    await pickItem("claude/default");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ profile: "default", model: "opus" });
  });
});

it("types the model of an agent that has no list, sent trimmed as one name, and an empty line sends none", async () => {
  await withPanel(async ({ render, events, q, openItems, pickItem, root }) => {
    const rest = profileSnapshot({ state: "listed", version: 2, profiles: [], defaults: {} }, {}) as unknown as { ui_state: { agent_start: unknown }; status: Record<string, unknown> };
    rest.ui_state.agent_start = { kind: "hermes", models: { hermes: "kept/model" } };
    rest.status.background_ai = { providers: [] };
    const started = () => events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
    const type = async (name: string) => {
      await act(async () => q("[data-agent-model-kind]")!.click());
      const line = q("[data-agent-model-name]") as HTMLInputElement;
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(line, name);
        line.dispatchEvent(new Event("input", { bubbles: true }));
      });
      const why = q("[data-agent-model-reason]")!.textContent;
      await act(async () => { line.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
      expect(q("[data-agent-model-name]")).toBeNull();
      return why;
    };
    await render(rest as unknown as SnapshotRest);
    await openItems();
    await pickItem("hermes/default");
    expect(q("[data-agent-model-kind]")?.textContent).toBe("kept/model");
    expect(await type("  vendor/new-model:2 ")).toBe("There is no model list to choose from.");
    expect(q("[data-agent-model-kind]")?.textContent).toBe("vendor/new-model:2");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ provider: "hermes", model: "vendor/new-model:2" });
    await act(async () => root.render(<></>));
    await render(rest as unknown as SnapshotRest);
    await openItems();
    await pickItem("hermes/default");
    await type("  ");
    expect(q("[data-agent-model-kind]")?.textContent).toBe("Default model");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started()).toHaveLength(2);
    expect(started().at(-1)).not.toHaveProperty("model");
  });
});

it("names what the default runs, marks it in the menu, and a press on it chooses nothing again, by the remembered choice of each agent (S2-S4)", async () => {
  await withPanel(async ({ render, events, q, openItems, pickItem, root }) => {
    const rest = profileSnapshot({ state: "listed", version: 2, profiles: [], defaults: {} }, {}) as unknown as { ui_state: { agent_start: unknown }; status: Record<string, unknown> };
    rest.ui_state.agent_start = { kind: "claude", models: {}, efforts: { claude: "low" } };
    rest.status.background_ai = { providers: [{ id: "claude", agent: "claude-code", device_id: null, state: "ready", selectable: true, models: ["opus", "sonnet"], model_labels: { opus: "Opus 5.6", sonnet: "Sonnet 5.6" }, cli_default_model: "opus", model_efforts: { opus: { default: "xhigh" }, sonnet: { default: "high" } } }] };
    await render(rest as unknown as SnapshotRest);
    const started = () => events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
    const pick = async (menu: string, value: string) => {
      q(`[data-agent-${menu}]`)!.focus();
      await act(async () => { q(`[data-agent-${menu}]`)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
      const option = q(`[data-agent-${menu}-option="${value}"]`)!;
      const words = option.textContent;
      option.focus();
      await act(async () => { option.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
      return words;
    };
    // Each row once, with the default's marked, whatever is chosen.
    const menu = async (name: string) => {
      q(`[data-agent-${name}]`)!.focus();
      await act(async () => { q(`[data-agent-${name}]`)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
      const rows = [...document.querySelectorAll(`[data-agent-${name}-option]`)].map((row) => [row.textContent, row.querySelector("[data-default-mark]")?.getAttribute("aria-label") ?? null, row.getAttribute("data-state")]);
      await act(async () => { document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
      return rows;
    };
    expect(q("[data-agent-model]")?.textContent).toBe("Opus 5.6");
    expect(await menu("model")).toEqual([["Opus 5.6", "Default", "checked"], ["Sonnet 5.6", null, "unchecked"]]);
    expect(q("[data-agent-effort]")?.textContent).toBe("low");
    expect((await menu("effort")).filter((row) => row[1] !== null || row[2] === "checked")).toEqual([["low", null, "checked"], ["xhigh", "Default", "unchecked"]]);
    await pick("effort", "xhigh");
    expect(q("[data-agent-effort]")?.getAttribute("data-agent-effort")).toBe("");
    expect(q("[data-agent-effort]")?.textContent).toBe("xhigh");
    // The effort's default follows the model chosen.
    await pick("model", "sonnet");
    expect(q("[data-agent-effort]")?.textContent).toBe("high");
    expect((await menu("model")).map((row) => row.slice(1))).toEqual([["Default", "unchecked"], [null, "checked"]]);
    await pick("effort", "max");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ provider: "claude", model: "sonnet", effort: "max" });
    // A model remembered from before that is the default itself goes back to nothing chosen by the same press.
    await act(async () => root.render(<></>));
    rest.ui_state.agent_start = { kind: "claude", models: { claude: "opus" } };
    await render({ ...rest } as unknown as SnapshotRest);
    await pick("model", "opus");
    await act(async () => q("[data-start-submit]")!.click());
    // A start that names neither leaves both out, so the checkout's own settings decide.
    expect(started()).toHaveLength(2);
    expect(started().at(-1)).not.toHaveProperty("model");
    expect(started().at(-1)).not.toHaveProperty("effort");
    // An agent whose start takes no effort has no menu for one, and is sent none.
    await act(async () => root.render(<></>));
    await render(rest as unknown as SnapshotRest);
    await openItems();
    await pickItem("grok/default");
    expect(q("[data-agent-effort]")).toBeNull();
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ provider: "grok" });
    expect(started().at(-1)).not.toHaveProperty("effort");
  });
});

it("keeps the item shown when the project's preselection moves under the open panel, and names the last list kept when a list could not be read (agent-profiles-phase2 D-02, I-1.20)", async () => {
  await withPanel(async ({ render, events, q, openItems, pickItem, root }) => {
    const started = () => events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
    const work = { state: "listed", version: 2, profiles: [profileFixture.listed("p-work", "work")], defaults: {} };
    const moved = async (rest: SnapshotRest) => act(async () => useShellStore.setState({ rest }));
    // The panel opens on `Claude Code`; pressing the item already shown makes no change event, and another window then
    // preselects work: the item shown, and started, is still `Claude Code`.
    await render(profileSnapshot(work, { blog: "default" }));
    await openItems();
    await pickItem("claude/default");
    await moved(profileSnapshot(work, { blog: "p-work" }, "p-work"));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/default");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ profile: "default" });
    await act(async () => root.render(<></>));
    // The same holds with nothing touched, and a panel opened again reads the core again.
    await render(profileSnapshot(work, { blog: "default" }));
    await moved(profileSnapshot(work, { blog: "p-work" }, "p-work"));
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ profile: "default" });
    await act(async () => root.render(<></>));
    await render(profileSnapshot(work, { blog: "p-work" }, "p-work"));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/p-work");
    await act(async () => root.render(<></>));
    // A list that could not be read now is the last one kept: its item is named too, the built-in one included.
    await render(profileSnapshot({ ...work, state: "unreadable" }, { blog: "default" }));
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ profile: "default" });
    expect(q("[data-agent-item-note]")).toBeNull();
  });
});

it("holds a replacement for an item the machine stops listing, and drops the held item when the project changes (agent-profiles-phase2 D-02, I-1.8)", async () => {
  await withPanel(async ({ render, events, q, openItems, pickItem }) => {
    const started = () => events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
    const moved = async (rest: SnapshotRest) => act(async () => useShellStore.setState({ rest }));
    const both = { state: "listed", version: 2, profiles: [profileFixture.listed("p-work", "work"), profileFixture.listed("p-side", "side")], defaults: {} };
    const sideOnly = { ...both, version: 3, profiles: [profileFixture.listed("p-side", "side")] };
    // The panel held work; work is deleted and the menu shows `Claude Code`, which the operator confirms; then the project's choice becomes side.
    await render(profileSnapshot(both, { blog: "p-work", docs: "default" }, "p-work"));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/p-work");
    await moved(profileSnapshot(sideOnly, { blog: "default", docs: "default" }));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/default");
    await openItems();
    await pickItem("claude/default");
    await moved(profileSnapshot(sideOnly, { blog: "p-side", docs: "default" }, "p-side"));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/default");
    await act(async () => q("[data-start-submit]")!.click());
    expect(started().at(-1)).toMatchObject({ profile: "default" });
  });
});

it("drops the item the operator picked when the project changes, and shows the core's choice when they return (agent-profiles I-1.8)", async () => {
  await withPanel(async ({ render, q, openItems, pickItem }) => {
    const both = { state: "listed", version: 2, profiles: [profileFixture.listed("p-work", "work"), profileFixture.listed("p-side", "side")], defaults: {} };
    await render(profileSnapshot(both, { blog: "p-side", docs: "default" }));
    await openItems();
    await pickItem("claude/p-work");
    await act(async () => useStartPanel.getState().setTarget(checkoutKey("core-machine", "/local/docs")));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/default");
    await act(async () => useStartPanel.getState().setTarget(checkoutKey("core-machine", "/local/blog")));
    expect(q("[data-agent-item]")?.getAttribute("data-agent-item")).toBe("claude/p-side");
  });
});

it("lists a device's items by whether it is connected and whether its Hide keeps profiles (agent-profiles-phase2 B6)", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = () => {};
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const panel = useStartPanel.getState();
  const events: { kind: string; payload: Record<string, unknown> }[] = [];
  const remote = "mini";
  const project = { id: "remote-project", label: "app", path: "/remote/app", device_id: remote, remote_target_id: remote, registered: true, temporary: false, is_git: false, checkouts: [{ id: "remote-main", workspace_id: "remote-project", label: "main", path: "/remote/app", exists: true, is_primary: true }] };
  const snapshot = (profiles: unknown, connected: boolean) => ({
    navigator: {
      focused_device_id: remote,
      workspaces: [],
      devices: [
        { id: "core-machine", kind: "local", label: "Core machine", state: "local" },
        { id: remote, kind: "remote", label: "Mac mini", state: "ready", kit: { busy: false, components: [], agents: [{ id: "claude-code", label: "Claude Code", availability: "available", enabled: true, chosen: true }], ...(profiles ? { profiles } : {}) } },
      ],
    },
    ui_state: { agent_start: { kind: "claude", models: {} } },
    status: { remote: [{ target_id: remote, state: connected ? "connected" : "disconnected", session: connected ? { workspaces: [project] } : null }] },
  }) as unknown as SnapshotRest;
  const listed = { state: "listed", version: 1, profiles: [profileFixture.listed("p-work", "work")], defaults: {} };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const q = (selector: string) => document.body.querySelector<HTMLElement>(selector);
  const options = () => [...document.querySelectorAll("[data-agent-item-option^='claude/']")].map((option) => option.getAttribute("data-agent-item-option"));
  const show = async (rest: SnapshotRest) => {
    await act(async () => {
      useShellStore.setState({ rest, connection: "live" });
      useUiStore.setState({ screen: { kind: "main" }, overlay: "none", workspaceDialog: null });
    });
  };
  const open = async () => {
    const trigger = q("[data-agent-item]");
    if (!trigger) throw new Error(`no item menu: ${document.body.querySelector("[data-start-panel]")?.textContent ?? "no panel"}`);
    trigger.focus();
    await act(async () => { trigger.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  };
  try {
    await show(snapshot(listed, true));
    await act(async () => {
      useStartPanel.setState(panel, true);
      useStartPanel.getState().open(false, { projectId: project.id, kind: "claude" });
      root.render(<TooltipProvider><StartPanelHost actions={createActions((event) => { events.push(event as never); return true; })} /></TooltipProvider>);
    });
    await act(async () => useStartPanel.getState().setTarget(checkoutKey(remote, "/remote/app")));
    // Connected: its profiles, with no figure, since a device's usage is not read here.
    await open();
    expect(options()).toEqual(["claude/default", "claude/p-work"]);
    expect(q('[data-agent-item-option="claude/p-work"]')?.textContent).toContain("—");
    expect(q("[data-agent-item-note]")).toBeNull();
    await act(async () => { q('[data-agent-item-option="claude/default"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
    // Connected, then it stops answering: the panel holds the target, the menu goes back to the built-in items and says why.
    await show(snapshot(listed, false));
    await open();
    expect(options()).toEqual(["claude/default"]);
    expect(q("[data-agent-item-note]")?.textContent).toContain("Mac mini");
    expect(q("[data-agent-item-note]")?.textContent).toContain("not connected");
    await act(async () => root.render(<></>));
    // A device whose Hide predates profiles: the built-in items, the reason, and a start that names no profile.
    for (const profiles of [{ state: "unsupported", version: 0, profiles: [], defaults: {} }, null]) {
      await show(snapshot(profiles, true));
      await act(async () => {
        useStartPanel.setState(panel, true);
        useStartPanel.getState().open(false, { projectId: project.id, kind: "claude" });
        root.render(<TooltipProvider><StartPanelHost actions={createActions((event) => { events.push(event as never); return true; })} /></TooltipProvider>);
      });
      await open();
      expect(options()).toEqual(["claude/default"]);
      expect(q("[data-agent-item-note]")?.textContent).toContain("does not support profiles");
      await act(async () => q("[data-start-submit]")!.click());
      expect(events.filter((event) => event.kind === "agent_start_in_checkout").at(-1)?.payload).not.toHaveProperty("profile");
      await act(async () => root.render(<></>));
    }
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    useStartPanel.setState(panel, true);
    vi.unstubAllGlobals();
  }
});

// PRD device-connect-iroh D-59, D-73, B64: a start on a paired computer is
// that computer's own work, so the panel hands it to that computer's screen
// and keeps the operator's words until that computer says it went; where no
// screen of it can be drawn, nothing starts here in its place.
/** A file of the system dropped on the panel, read in by the time it answers. */
async function dropFile(name: string) {
  const file = new File(["x"], name, { type: "text/plain" });
  // jsdom's File has no stream.
  file.stream = () => new NodeBlob(["x"]).stream() as ReadableStream<Uint8Array<ArrayBuffer>>;
  const drop = new Event("drop", { bubbles: true, cancelable: true });
  Object.defineProperty(drop, "dataTransfer", { value: { types: ["Files"], files: [file] } });
  await act(async () => void document.querySelector("[data-start-panel]")!.dispatchEvent(drop));
  await act(async () => vi.waitFor(() => expect(trayFiles(START_TRAY).at(-1)).toMatchObject({ name, state: "ready" })));
}

it("starts with the words that name its files on the target's machine, and keeps words and files until the agent is up", async () => {
  await withPanel(async ({ render, events, q }) => {
    const previous = configureAttachments({ dispatch: (event) => { events.push(event as never); return true; }, sendBinary: () => undefined });
    const sent = (kind: string) => events.filter((event) => event.kind === kind).map((event) => event.payload);
    const press = () => act(async () => q("[data-start-submit]")!.click());
    const held = () => ({ text: useStartPanel.getState().text, files: trayFiles(START_TRAY).map((file) => file.name) });
    const draft = { text: "이 화면 고쳐 줘", files: ["login form.txt", "trace.log"] };
    try {
      await render(targetSnapshot(true), "w-hide");
      await act(async () => {
        useStartPanel.getState().setTarget(checkoutKey("mini", "/srv/app"));
        useStartPanel.getState().setText(draft.text);
      });
      for (const name of draft.files) await dropFile(name);

      // The files go first, to the machine the agent starts on, and nothing has started.
      await press();
      const [asked] = sent("start_words") as { request_id: string }[];
      expect(asked).toEqual({ request_id: asked!.request_id, device_id: "mini", text: draft.text, stages: [`${asked!.request_id}-0`, `${asked!.request_id}-1`] });
      expect(sent("attachment_stage").map((stage) => stage.name)).toEqual(draft.files);
      expect((q("[data-start-submit]") as HTMLButtonElement).disabled).toBe(true);
      // One that cannot go there is said, and the draft is whole for another press.
      await act(async () => receiveAttachmentRefusal({ request_id: asked!.request_id, reason: "device_unreachable" }));
      expect(q("[data-start-failure]")?.textContent).toBeTruthy();
      expect(held()).toEqual(draft);
      expect(sent("agent_start_in_checkout")).toEqual([]);

      await press();
      const again = (sent("start_words") as { request_id: string }[])[1]!;
      expect(again.request_id).not.toBe(asked!.request_id);
      const words = `"/home/me/login form.txt" "/home/me/trace.log" ${draft.text}`;
      await act(async () => receiveStartWords({ request_id: again.request_id, text: words }));
      expect(sent("agent_start_in_checkout")).toMatchObject([{ device_id: "mini", checkout_path: "/srv/app", prompt: words }]);
      expect(held()).toEqual(draft);

      // The tab opened: the draft is spent, and an agent that then fails to start gives both back.
      const request_id = sent("agent_start_in_checkout")[0]!.request_id;
      const answer = (agent_phase: string) => act(async () => useShellStore.setState({ rest: { ...targetSnapshot(true), task_operation: { id: 7, kind: "agent_start", phase: "ready", request_id, pane_id: null, agent_phase, agent_reason: null, agent_line: null } } as unknown as SnapshotRest }));
      await answer("starting");
      expect(held()).toEqual({ text: "", files: [] });
      await answer("failed");
      expect(held()).toEqual(draft);

      // A lost connection started nothing, so the draft stays as well.
      await act(async () => useStartPanel.getState().open(false, { projectId: "w-hide", kind: "claude" }));
      await press();
      await act(async () => useShellStore.setState({ connection: "reconnecting" as never }));
      expect(useStartPanel.getState().request).toBeNull();
      expect(held()).toEqual(draft);
      expect(sent("agent_start_in_checkout")).toHaveLength(1);
    } finally {
      await act(async () => useStartPanel.getState().finish(null));
      configureAttachments(previous);
    }
  });
});

it("holds the start while a file cannot go to the chosen machine", async () => {
  await withPanel(async ({ render, events, q }) => {
    const snapshot = targetSnapshot(true);
    Object.assign(snapshot.navigator!.devices![1]!, { dials_in: true });
    await render(snapshot, "w-hide");
    await act(async () => useStartPanel.getState().setTarget(checkoutKey("core", "/hide")));
    await dropFile("trace.log");
    const submit = () => q("[data-start-submit]") as HTMLButtonElement;
    expect(submit().disabled).toBe(false);
    await act(async () => useStartPanel.getState().setTarget(checkoutKey("mini", "/srv/app")));
    expect(q("[data-start-no-files]")?.textContent).toContain("mini");
    expect(submit().disabled).toBe(true);
    await act(async () => q('[data-desk-attachment-remove="trace.log"]')!.click());
    expect(submit().disabled).toBe(false);
    expect((q("[data-desk-composer-attach]") as HTMLButtonElement).disabled).toBe(true);
    expect(events.filter((event) => event.kind === "start_words")).toEqual([]);
  });
});

it("hands a start on a paired computer to its screen, gives the words back when it did not go, and refuses where no screen is drawn", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const panel = useStartPanel.getState();
  const key = "ab".repeat(32);
  const mini = "mini-device";
  const project = { id: "mini-project", label: "web-app", path: "/home/me/web-app", device_id: mini, remote_target_id: mini, registered: true, temporary: false, is_git: false, checkouts: [{ id: "mini-checkout", workspace_id: "mini-project", label: "main", path: "/home/me/web-app", exists: true, is_primary: true }] };
  const snapshot = {
    navigator: {
      focused_device_id: "core-machine",
      workspaces: [],
      devices: [
        { id: "core-machine", kind: "local", label: "Core machine", state: "local" },
        { id: mini, kind: "remote", label: "Mini", state: "ready", peer_key: key, kit: { busy: false, components: [], agents: [{ id: "claude-code", availability: "available", enabled: true, chosen: true }] } },
      ],
      peers: [{ device_id: mini, key, name: "Mini", connected: true, opens: "active" }],
    },
    ui_state: { agent_start: { kind: "claude", models: {} } },
    status: { remote: [{ target_id: mini, state: "connected", session: { workspaces: [project] } }] },
  } as unknown as SnapshotRest;
  const events: { kind: string }[] = [];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const go = vi.fn();
  let answer: ((result: RemoteWorkResult & { device: string }) => void) | null = null;
  const press = async (text: string) => {
    await act(async () => {
      useStartPanel.getState().open(false, { projectId: project.id, kind: "claude" });
      useStartPanel.getState().setTarget(checkoutKey(mini, project.path));
      useStartPanel.getState().setText(text);
    });
    await act(async () => (container.querySelector("[data-start-submit]") as HTMLButtonElement).click());
  };
  const failure = () => container.querySelector("[data-start-failure]")?.textContent ?? null;
  const render = async () => {
    await act(async () => {
      useShellStore.setState({ rest: snapshot, connection: "live" });
      useUiStore.setState({ screen: { kind: "main" }, overlay: "none", workspaceDialog: null, remoteScreen: null });
      root.render(<TooltipProvider><StartPanelHost actions={createActions((event) => { events.push(event as { kind: string }); return true; })} /></TooltipProvider>);
    });
  };
  try {
    // A browser tab draws no other computer's screen: the start is refused with why, and its words stay.
    await render();
    await press("fix the build");
    expect(events.filter((event) => event.kind === "agent_start_in_checkout" || event.kind === "create_worktree")).toEqual([]);
    expect(failure()).toContain("starts on its own screen");
    expect(useStartPanel.getState()).toMatchObject({ isOpen: true, text: "fix the build", handed: null });
    await act(async () => root.render(<></>));

    // The desktop app: the start goes to that computer's screen, which comes forward, and the panel keeps its words.
    window.hideHost = { kind: "electron", platform: "darwin", remoteScreens: { show: vi.fn(), go, onState: () => () => {}, onWorkResult: (listener: typeof answer) => ((answer = listener), () => {}) } } as never;
    await render();
    await press("fix the build");
    const first = go.mock.calls[0]![0] as { device: string; key: string; work: { request: string; place: unknown } };
    expect(first).toMatchObject({ device: mini, key, work: { op: "start", place: { checkout: project.path }, prompt: "fix the build", provider: "claude" } });
    expect(events.filter((event) => event.kind === "agent_start_in_checkout")).toEqual([]);
    expect(useUiStore.getState().remoteScreen).toBe(mini);
    expect(useStartPanel.getState()).toMatchObject({ isOpen: false, text: "", handed: { request: first.work.request, text: "fix the build" } });

    // It did not go there: the panel opens again on its words and its target, saying why.
    await act(async () => answer!({ device: mini, request: "another-request", outcome: "not_shown" }));
    expect(useStartPanel.getState().isOpen).toBe(false);
    await act(async () => answer!({ device: mini, request: first.work.request, outcome: "not_shown" }));
    expect(useStartPanel.getState()).toMatchObject({ isOpen: true, text: "fix the build", target: checkoutKey(mini, project.path), handed: null });
    expect(failure()).toContain("did not open");

    // It went: nothing comes back.
    await act(async () => (container.querySelector("[data-start-submit]") as HTMLButtonElement).click());
    const second = (go.mock.calls[1]![0] as { work: { request: string } }).work.request;
    await act(async () => answer!({ device: mini, request: second, outcome: "started" }));
    expect(useStartPanel.getState()).toMatchObject({ isOpen: false, text: "", handed: null });

    // No answer at all within the bound: the words come back; an answer that arrives later touches nothing newer.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    await press("third words");
    const third = (go.mock.calls[2]![0] as { work: { request: string } }).work.request;
    await act(async () => vi.advanceTimersByTime(HANDED_ANSWER_MS));
    expect(useStartPanel.getState()).toMatchObject({ isOpen: true, text: "third words", handed: null });
    expect(failure()).toContain("No answer from");
    await act(async () => useStartPanel.getState().setText("newer words"));
    await act(async () => answer!({ device: mini, request: third, outcome: "not_shown" }));
    expect(useStartPanel.getState()).toMatchObject({ text: "newer words", failure: null });

    // Its tab exists there and its agent is coming up: no silence bound any more; the agent's failure gives the words back.
    await act(async () => useStartPanel.getState().setText(""));
    await press("fourth words");
    const fourth = (go.mock.calls[3]![0] as { work: { request: string } }).work.request;
    await act(async () => answer!({ device: mini, request: fourth, outcome: "starting" }));
    await act(async () => vi.advanceTimersByTime(2 * HANDED_ANSWER_MS));
    expect(useStartPanel.getState()).toMatchObject({ isOpen: false, text: "", handed: { request: fourth, starting: true } });
    await act(async () => answer!({ device: mini, request: fourth, outcome: "agent_failed", reason: "exited", line: "boom" }));
    expect(useStartPanel.getState()).toMatchObject({ isOpen: true, text: "fourth words", handed: null });
    expect(failure()).toContain("boom");

    // That computer's screen went while its agent was coming up: the words come back, asking to check there first.
    await act(async () => useStartPanel.getState().setText(""));
    await press("fifth words");
    const fifth = (go.mock.calls[4]![0] as { work: { request: string } }).work.request;
    await act(async () => answer!({ device: mini, request: fifth, outcome: "starting" }));
    await act(async () => answer!({ device: mini, request: fifth, outcome: "unconfirmed" }));
    expect(useStartPanel.getState()).toMatchObject({ isOpen: true, text: "fifth words", target: checkoutKey(mini, project.path), handed: null });
    expect(failure()).toContain("Check its screen");
  } finally {
    vi.useRealTimers();
    await act(async () => root.unmount());
    container.remove();
    delete (window as { hideHost?: unknown }).hideHost;
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    useStartPanel.setState(panel, true);
    vi.unstubAllGlobals();
  }
});
