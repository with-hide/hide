// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import tokensText from "../../../design/tokens.json?raw";
import { createActions } from "../actions";
import { SCENE_TILES } from "../gallery/botFixtures";
import { applySidebarSectionsEvent } from "../sidebarSections";
import { Sidebar } from "../sidebar";
import { sidebarSectionsOf, type DeskSection, type SidebarSections } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { TooltipProvider } from "./ui/tooltip";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.stubGlobal("PointerEvent", MouseEvent);
  vi.useFakeTimers();
  const tokens = (JSON.parse(tokensText) as { tokens: Record<string, { value: number }> }).tokens;
  for (const name of ["--size-sidebar-ideal", "--size-sidebar-min", "--size-sidebar-max"]) {
    document.documentElement.style.setProperty(name, `${tokens[name]?.value}px`);
  }
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => { root.unmount(); await vi.runOnlyPendingTimersAsync(); });
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

function seedSidebar(sections: SidebarSections = sidebarSectionsOf()) {
  const sent: Array<{ kind: string; payload: Record<string, unknown> }> = [];
  const local = {
    id: "local",
    label: "This Mac",
    kind: "local" as const,
    state: "local" as const,
    message: null,
    ssh_alias: null,
    agent_count: 0,
    test: null,
    agent_scope: {
      tasks: { cards: [], needs_you: 0, recency: "" },
      needs_you: 0,
      working: 0,
      done: 0,
      idle: 0,
      own_groups: [],
    },
  };
  const desk = {
    bots: SCENE_TILES.slice(0, 2).map((tile) => tile.bot),
    settings: { enabled: true },
    lane: {},
  } as unknown as DeskSection;
  useUiStore.setState({ screen: { kind: "main" }, overviewOpen: false });
  useShellStore.setState({
    connection: "live",
    engineState: "connected",
    agents: [],
    desk,
    deskThreads: { rows: [], live_rows: [] } as never,
    rest: {
      navigator: {
        devices: [local],
        workspaces: [],
        focused_device_id: "local",
        focused_checkout_id: null,
      },
      ui_state: {
        left_sidebar_visible: true,
        device_rail_visible: false,
        sidebar_lens: "projects",
        sidebar_sections: sections,
      },
    } as never,
  });
  const actions = createActions((event) => {
    sent.push({ kind: event.kind, payload: event.payload as Record<string, unknown> });
    if (event.kind === "sidebar_sections_set") {
      const current = sidebarSectionsOf(useShellStore.getState().rest?.ui_state?.sidebar_sections);
      const next = applySidebarSectionsEvent(current, event.payload as Record<string, unknown>);
      const prev = useShellStore.getState().rest!;
      useShellStore.setState({
        rest: { ...prev, ui_state: { ...prev.ui_state, sidebar_sections: next } },
      });
    }
    return true;
  });
  return { actions, sent };
}

async function openSectionMenu(section: "shortcuts" | "bots" | "list") {
  const trigger = container.querySelector<HTMLButtonElement>(`[data-sidebar-section-menu-trigger="${section}"]`)!;
  expect(trigger).not.toBeNull();
  await act(async () => {
    trigger.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, ctrlKey: false }));
    trigger.click();
  });
  const menu = document.querySelector<HTMLElement>(`[data-sidebar-section-menu="${section}"]`)!;
  expect(menu).not.toBeNull();
  return menu;
}

describe("sidebar section heads and ⋯ menus (mission-170)", () => {
  it("gives every section an icon-xs ⋯ trigger reachable by keyboard and opens a menu navigated with arrows", async () => {
    const { actions } = seedSidebar();
    await act(async () => root.render(<TooltipProvider><Sidebar actions={actions} /></TooltipProvider>));

    const order = [...container.querySelectorAll<HTMLElement>("[data-sidebar-section]")].map((el) => el.dataset.sidebarSection);
    expect(order).toEqual(["shortcuts", "bots", "list"]);

    for (const section of ["shortcuts", "bots", "list"] as const) {
      const trigger = container.querySelector<HTMLButtonElement>(`[data-sidebar-section-menu-trigger="${section}"]`)!;
      expect(trigger).not.toBeNull();
      expect(trigger.dataset.size).toBe("icon-xs");
      expect(trigger.getAttribute("aria-label")).toContain("section menu");
      // Kept at opacity-0 rather than display:none so keyboard Tab reaches it.
      expect(trigger.className).toContain("opacity-0");
      expect(trigger.className).toContain("focus-visible:opacity-100");
    }

    // Open shortcuts menu via keyboard Enter and wait for Radix's initial item focus.
    const trigger = container.querySelector<HTMLButtonElement>('[data-sidebar-section-menu-trigger="shortcuts"]')!;
    await act(async () => {
      trigger.focus();
      trigger.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await vi.runOnlyPendingTimersAsync();
    });
    const menu = document.querySelector<HTMLElement>('[data-sidebar-section-menu="shortcuts"]')!;
    expect(menu).not.toBeNull();
    const moveUp = menu.querySelector<HTMLElement>('[data-sidebar-section-action="move-up"]')!;
    const moveDown = menu.querySelector<HTMLElement>('[data-sidebar-section-action="move-down"]')!;
    const fold = menu.querySelector<HTMLElement>('[data-sidebar-section-action="fold"]')!;
    const hide = menu.querySelector<HTMLElement>('[data-sidebar-section-action="hide"]')!;
    expect(moveUp.hasAttribute("data-disabled")).toBe(true);
    expect(moveDown.hasAttribute("data-disabled")).toBe(false);
    expect(fold.hasAttribute("data-disabled")).toBe(false);
    expect(hide.hasAttribute("data-disabled")).toBe(false);

    // First enabled item receives focus on keyboard open; ArrowDown/ArrowUp move deterministically across enabled items.
    expect(document.activeElement?.getAttribute("data-sidebar-section-action")).toBe("move-down");
    await act(async () => {
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
      await vi.runOnlyPendingTimersAsync();
    });
    expect(document.activeElement?.getAttribute("data-sidebar-section-action")).toBe("fold");
    await act(async () => {
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
      await vi.runOnlyPendingTimersAsync();
    });
    expect(document.activeElement?.getAttribute("data-sidebar-section-action")).toBe("hide");
    await act(async () => {
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
      await vi.runOnlyPendingTimersAsync();
    });
    expect(document.activeElement?.getAttribute("data-sidebar-section-action")).toBe("fold");
  });

  it("moves, folds to head only, and hides sections via ⋯ while keeping list non-hideable", async () => {
    const { actions, sent } = seedSidebar();
    await act(async () => root.render(<TooltipProvider><Sidebar actions={actions} /></TooltipProvider>));

    // Move shortcuts down below bots.
    let menu = await openSectionMenu("shortcuts");
    await act(async () => { menu.querySelector<HTMLElement>('[data-sidebar-section-action="move-down"]')!.click(); });
    expect([...container.querySelectorAll<HTMLElement>("[data-sidebar-section]")].map((el) => el.dataset.sidebarSection)).toEqual(["bots", "shortcuts", "list"]);
    expect(sent.at(-1)).toEqual({ kind: "sidebar_sections_set", payload: { order: ["bots", "shortcuts", "list"] } });

    // Fold shortcuts to head only: overview/missions/automations leave the DOM, head stays.
    menu = await openSectionMenu("shortcuts");
    await act(async () => { menu.querySelector<HTMLElement>('[data-sidebar-section-action="fold"]')!.click(); });
    expect(container.querySelector('[data-sidebar-section="shortcuts"]')?.getAttribute("data-sidebar-section-folded")).toBe("true");
    expect(container.querySelector("[data-sidebar-overview]")).toBeNull();
    expect(container.querySelector('[data-sidebar-section-head="shortcuts"]')).not.toBeNull();
    expect(sent.at(-1)).toEqual({ kind: "sidebar_sections_set", payload: { fold: { section: "shortcuts", folded: true } } });

    // Fold list to head only: lens switch and list body leave the DOM, head stays.
    menu = await openSectionMenu("list");
    expect(menu.querySelector<HTMLElement>('[data-sidebar-section-action="hide"]')?.hasAttribute("data-disabled")).toBe(true);
    await act(async () => { menu.querySelector<HTMLElement>('[data-sidebar-section-action="fold"]')!.click(); });
    expect(container.querySelector('[data-sidebar-section="list"]')?.getAttribute("data-sidebar-section-folded")).toBe("true");
    expect(container.querySelector("[data-sidebar-lens]")).toBeNull();
    expect(container.querySelector('[data-sidebar-section-head="list"]')).not.toBeNull();

    // Hide bots: bots section leaves the sidebar completely.
    menu = await openSectionMenu("bots");
    await act(async () => { menu.querySelector<HTMLElement>('[data-sidebar-section-action="hide"]')!.click(); });
    expect(container.querySelector('[data-sidebar-section="bots"]')).toBeNull();
    expect([...container.querySelectorAll<HTMLElement>("[data-sidebar-section]")].map((el) => el.dataset.sidebarSection)).toEqual(["shortcuts", "list"]);
    expect(sent.at(-1)).toEqual({ kind: "sidebar_sections_set", payload: { hide: { section: "bots", hidden: true } } });
  });

  it("restores persisted order, fold, and hidden state on a fresh mount", async () => {
    const persisted = sidebarSectionsOf({
      order: ["list", "shortcuts", "bots"],
      folded: ["shortcuts"],
      hidden: ["bots"],
    });
    const { actions } = seedSidebar(persisted);
    await act(async () => root.render(<TooltipProvider><Sidebar actions={actions} /></TooltipProvider>));

    expect([...container.querySelectorAll<HTMLElement>("[data-sidebar-section]")].map((el) => el.dataset.sidebarSection)).toEqual(["list", "shortcuts"]);
    expect(container.querySelector('[data-sidebar-section="bots"]')).toBeNull();
    expect(container.querySelector('[data-sidebar-section="shortcuts"]')?.getAttribute("data-sidebar-section-folded")).toBe("true");
    expect(container.querySelector("[data-sidebar-overview]")).toBeNull();
  });
});
