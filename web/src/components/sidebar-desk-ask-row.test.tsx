// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { SCENE_BOTS } from "../gallery/botFixtures";
import { clientI18n } from "../i18n/translator";
import type { DeskAsk } from "../ownAsks";
import type { DeskSection } from "../snapshot";
import { useShellStore } from "../store";
import { SidebarDeskAskRow } from "./sidebar-desk-ask-row";
import { TooltipProvider } from "./ui/tooltip";

let root: Root;
let saved: ReturnType<typeof useShellStore.getState>;
beforeEach(async () => {
  saved = useShellStore.getState();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => { await clientI18n.changeLanguage("ko"); });
});
afterEach(async () => {
  await act(async () => root.unmount());
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

const ask = (bot?: string): DeskAsk => ({ id: "a1", thread: 7, ...(bot ? { bot } : {}), title: "1.3.1 서명 확인해 줘", since_unix_ms: Date.now(), ask: { kind: "bot", line: "서명 키를 새로 만들까요?" }, device_id: "local" });

async function render(one: DeskAsk, bots: DeskSection["bots"]) {
  await act(async () => {
    useShellStore.setState({ desk: { bots } as DeskSection });
    root.render(<TooltipProvider><ul><SidebarDeskAskRow ask={one} inset="0" actions={createActions(() => true)} /></ul></TooltipProvider>);
  });
}

// PRD Hide Bot 2 B18 (drawings ③ and ⑥): a bot's ask in 내 차례 wears that bot's face and says its name before the ask.
it("wears the asking bot's face and names it before what it asks, and stays Hide Bot's line on a core before many bots", async () => {
  await render(ask("b2"), SCENE_BOTS);
  expect(document.querySelector('[data-bot-face="penguin:teal"]')).not.toBeNull();
  expect(document.querySelector("[data-desk-ask-line]")?.textContent).toBe("배포 점검 · 서명 키를 새로 만들까요?");
  await render(ask(), undefined);
  expect(document.querySelector("[data-hide-bot-face]")).not.toBeNull();
  expect(document.querySelector("[data-desk-ask-line]")?.textContent).toBe("서명 키를 새로 만들까요?");
});

// Operator 2026-12-03: a bot's line in 내 차례 is the operator's turn to answer it, so its press opens the thread with
// the keyboard asked for in the reply box.
it("opens its thread asking for the reply box's keyboard", async () => {
  const actions = createActions(() => true);
  const opened = vi.spyOn(actions, "openDeskThread").mockImplementation(() => undefined);
  await act(async () => {
    useShellStore.setState({ desk: { bots: SCENE_BOTS } as DeskSection });
    root.render(<TooltipProvider><ul><SidebarDeskAskRow ask={ask()} inset="0" actions={actions} /></ul></TooltipProvider>);
  });
  await act(async () => document.querySelector<HTMLElement>("[data-desk-ask-open='7']")!.click());
  expect(opened).toHaveBeenCalledWith(7, undefined, { reply: true });
});
