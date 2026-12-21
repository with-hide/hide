// @vitest-environment jsdom
import { act, type KeyboardEvent } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished } from "vitest";
import type { DeskMentions, DeskSection, DeskThreadsSection } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { useComposerMenus, type ComposerMenus } from "./composer-menus";

// The `@` menu of a Hide Bot box (PRD bot-to-bot-talk 3): the other bots first, a `@` closed with Esc opens again once
// its word is gone, and the 스레드 group names neither a bot's lasting conversation nor the thread the box writes in.

const bot = (id: string, name: string, role: string) => ({ id, name, role, default: id === "hide", look: null, look_picked: false, photo: null });
const MENTIONS: DeskMentions = { sessions: [], projects: [], threads: [
  { number: 4_503_599_627_370_496, bot: "hide", title: "Hide", state: "done" },
  { number: 143, bot: "hide", title: "1.6 변경 내역 정리", state: "done" },
  { number: 146, bot: "hide", title: "변경 내역", state: "done" },
] };

// The menu's list measures itself and brings its highlighted row into view, which jsdom does not do.
globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as unknown as typeof ResizeObserver;
Element.prototype.scrollIntoView ??= () => undefined;

let menus: ComposerMenus | null = null;

function Box({ text }: { text: string }) {
  menus = useComposerMenus({ text, caret: text.length, commands: null, mentions: MENTIONS, projects: true, threads: { id: "hide", default: true, name: "Hide", look: null, photo: null }, bots: { room: "hide" }, ownThread: 146, onCommand: () => undefined, onMention: () => undefined });
  return <TooltipProvider>{menus.menu}</TooltipProvider>;
}

function mount() {
  useShellStore.setState({
    desk: { bots: [bot("hide", "Hide", ""), bot("mk", "마케팅", "영상, 공지, 블로그 글을 맡아요")], bot_talk: true } as unknown as DeskSection,
    deskThreads: { rows: [], live_rows: [], bots: [{ bot: "hide", conversation: { number: 4_503_599_627_370_496 } }] } as unknown as DeskThreadsSection,
  } as never);
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  onTestFinished(() => {
    act(() => root.unmount());
    host.remove();
  });
  return { host, show: (text: string) => act(() => root.render(<Box text={text} />)) };
}

it("lists the other bots first and names no lasting conversation nor the box's own thread", () => {
  const { host, show } = mount();
  show("@");
  expect([...host.querySelectorAll("[data-desk-mention-bot]")].map((one) => one.getAttribute("data-desk-mention-bot"))).toEqual(["mk"]);
  expect([...host.querySelectorAll("[data-desk-mention-thread]")].map((one) => one.getAttribute("data-desk-mention-thread"))).toEqual(["143"]);
});

it("opens again for an @ typed where one was closed, once that word is gone", () => {
  const { host, show } = mount();
  show("@");
  act(() => menus!.onKeyDown({ key: "Escape", preventDefault: () => undefined, stopPropagation: () => undefined, nativeEvent: {} } as unknown as KeyboardEvent<HTMLElement>));
  show("@");
  expect(menus!.menuOpen).toBe(false);
  show("");
  show("@");
  expect(menus!.menuOpen).toBe(true);
  expect(host.querySelector('[data-desk-mention-bot="mk"]')).not.toBeNull();
});
