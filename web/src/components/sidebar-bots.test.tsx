// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SCENE_TILES } from "../gallery/botFixtures";
import { SidebarBots, type BotTileAction } from "./sidebar-bots";
import { TooltipProvider } from "./ui/tooltip";

let root: Root;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  vi.useFakeTimers();
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => { root.unmount(); await vi.runOnlyPendingTimersAsync(); });
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

type Pressed = { open: string[]; fold: boolean[]; add: number; action: [string, BotTileAction][] };

async function render(props: { selected?: string | null; folded?: boolean; off?: readonly string[] | null } = {}): Promise<Pressed> {
  const pressed: Pressed = { open: [], fold: [], add: 0, action: [] };
  await act(async () => root.render(
    <TooltipProvider>
      <SidebarBots tiles={SCENE_TILES} selected={props.selected ?? null} folded={props.folded ?? false} off={props.off}
        onOpen={(bot) => pressed.open.push(bot)} onFold={(next) => pressed.fold.push(next)} onAdd={() => { pressed.add += 1; }} onAction={(bot, action) => pressed.action.push([bot, action])} />
    </TooltipProvider>,
  ));
  return pressed;
}
const tile = (id: string) => document.querySelector<HTMLElement>(`[data-sidebar-bot="${id}"]`)!;
async function press(element: HTMLElement) {
  await act(async () => { element.click(); await vi.runOnlyPendingTimersAsync(); });
}
async function menu(id: string): Promise<string[]> {
  await act(async () => {
    tile(id).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await vi.runOnlyPendingTimersAsync();
  });
  return [...document.querySelectorAll<HTMLElement>("[data-menu-item]")].map((item) => `${item.dataset.menuItem}${item.hasAttribute("data-disabled") ? " (off)" : ""}`);
}

it("draws a tile per bot, Hide first, with its name and its dot alone, and opens a bot's room on its press", async () => {
  const pressed = await render({ selected: "b2" });
  expect([...document.querySelectorAll<HTMLElement>("[data-sidebar-bot]")].map((one) => one.dataset.sidebarBot)).toEqual(["hide", "b1", "b2", "b3", "b4", "b5", "b6"]);
  expect(tile("hide").querySelector('[data-bot-face="hide"]')).not.toBeNull();
  expect(tile("b2").querySelector('[data-bot-face="penguin:teal"]')).not.toBeNull();
  expect(tile("b1").dataset.sidebarBotDot).toBe("unread");
  expect(tile("b2").dataset.sidebarBotDot).toBe("turn");
  // One dot by priority (operator 2026-12-04): b1 and b2 work too, and their unread and turn dots stand over it.
  expect(tile("b1").querySelector('[data-bot-dot="unread"]')?.className).toContain("bg-success");
  // The dot is cut out of the face as a hole, so the tile's own fill, hovered or selected, shows round it (operator 2026-12-05).
  expect(tile("b1").querySelector('[data-bot-face-hole="dot"]')?.className).toContain("badge-hole-top");
  expect(tile("b3").dataset.sidebarBotDot).toBe("working");
  expect(tile("b3").getAttribute("aria-label")).toBe("고객 문의 정리 · working");
  const working = tile("b3").querySelectorAll("[data-bot-dot]");
  expect([...working].map((dot) => [dot.getAttribute("data-bot-dot"), dot.getAttribute("data-mark")])).toEqual([["working", "going"]]);
  const circle = working[0]!.querySelector("circle")!;
  expect(circle.getAttribute("class")).toContain("motion-safe:animate-working-pulse");
  // The working dot fills the same slot as the other dots, with its stroke wholly inside the viewBox.
  const radius = Number(circle.getAttribute("r"));
  const stroke = Number(circle.getAttribute("stroke-width") ?? 1);
  const [, , width, height] = circle.ownerSVGElement!.getAttribute("viewBox")!.split(" ").map(Number);
  expect(2 * radius + stroke).toBeCloseTo(width!);
  expect(2 * radius + stroke).toBeCloseTo(height!);
  expect(tile("b4").querySelector("[data-bot-dot]")).toBeNull();
  expect(tile("hide").dataset.sidebarBotDot).toBeUndefined();
  expect(tile("b2").getAttribute("aria-current")).toBe("page");
  expect(tile("b1").getAttribute("aria-label")).toBe("리뷰 · new reply");
  await press(tile("b1"));
  expect(pressed.open).toEqual(["b1"]);
});

it("folds on its head and makes a bot on its +", async () => {
  const pressed = await render();
  await press(document.querySelector<HTMLElement>("[data-sidebar-bots-fold]")!);
  await press(document.querySelector<HTMLElement>("[data-sidebar-bots-add]")!);
  expect(pressed.fold).toEqual([true]);
  expect(pressed.add).toBe(1);
});

// Operator 2026-12-03: folded to its first row, a section whose bots all
// stand in one row hid nothing, so the head seemed not to fold.
it("leaves only its head when folded, however few bots it has", async () => {
  await render({ folded: true });
  expect(document.querySelector("[data-sidebar-bots-grid]")).toBeNull();
  expect(document.querySelector("[data-sidebar-bot]")).toBeNull();
  expect(document.querySelector("[data-sidebar-bots-fold]")!.getAttribute("aria-expanded")).toBe("false");
});

it("offers M1 on a tile, the default bot's delete off with its reason", async () => {
  await render();
  expect(await menu("b1")).toEqual(["open", "settings", "rename", "read_all", "delete"]);
  await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); await vi.runOnlyPendingTimersAsync(); });
  expect(await menu("hide")).toEqual(["open", "settings", "rename", "read_all", "delete (off)"]);
});

it("is dimmed with its reason on a device that has no bots here, and its presses do nothing", async () => {
  const pressed = await render({ off: ["SSH 기기에서는 쓸 수 없어요"] });
  expect(document.querySelector("[data-sidebar-bots]")!.getAttribute("aria-disabled")).toBe("true");
  await press(tile("b1"));
  await press(document.querySelector<HTMLElement>("[data-sidebar-bots-add]")!);
  expect(pressed.open).toEqual([]);
  expect(pressed.add).toBe(0);
});
