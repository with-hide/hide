// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deviceMoment, type DeviceBotMoment } from "../../gallery/deviceBotData";
import { clientI18n } from "../../i18n/translator";
import type { DeskSection, DeskThreadRow } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { chatTalkOf, useTalkBots } from "./bot-talk";
import { DeskChat } from "./desk-chat";

// A bot of another device in a thread's conversation (PRD bot-other-device 3, 5; Doop page `다른 기기 봇과 대화 (12-21)`,
// frames 2-5), from the moments the gallery draws.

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

const noop = () => undefined;
const onApproval = vi.fn();
const onAsk = vi.fn(async () => true);

function Thread({ row, items, over }: { row: DeskThreadRow; items: ReturnType<typeof deviceMoment>["items"]; over?: ReadonlySet<number> }) {
  const bots = useTalkBots(row);
  const lead = bots.find((bot) => bot.id === (row.lead ?? "hide"))!;
  return <DeskChat items={items} row={row} talk={chatTalkOf(row, items, bots, "Hide", null)} bot={{ face: lead, name: lead.name, agent: "claude", device: lead.device }} jobs={{}} agents={[]} asked={over} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={onApproval} onAsk={onAsk} onCopy={async () => true} onMention={noop} />;
}

/** Draws moment `moment` in a window whose own bots hold Hide alone and whose menu lists no bot of a device: the thread's row names them. */
async function draw(moment: Exclude<DeviceBotMoment, "device-call">, over: Partial<DeskThreadRow> = {}) {
  onApproval.mockClear();
  onAsk.mockClear();
  const held = deviceMoment(moment, Date.UTC(2026, 11, 21, 7, 0));
  const row = { number: held.number, bot: "hide", ...held.row, ...over } as DeskThreadRow;
  await act(async () => {
    useShellStore.setState({ desk: { bots: [{ id: "hide", name: "Hide", default: true, look: null, photo: null }] } as unknown as DeskSection });
    root.render(<TooltipProvider><Thread row={row} items={held.items} /></TooltipProvider>);
  });
}
const q = <E extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<E>(selector);
const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];
const press = (selector: string) => act(async () => q<HTMLButtonElement>(selector)!.click());

it("says the device beside the bot's name on its messages, and beside no other's", async () => {
  await draw("device-answer");
  expect(q("[data-desk-message-head]")!.textContent).toMatch(/^빌드맥미니\d\d:\d\d$/u);
  await draw("device-guest");
  // Hide leads, and 빌드's answer and its card are one message under 빌드's own name.
  expect(all("[data-desk-message-head]").filter((head) => head.querySelector("b")).map((head) => head.textContent!.replace(/\d\d:\d\d$/u, ""))).toEqual(["Hide", "빌드맥미니@로 부름"]);
  expect(q('[data-desk-message="talk:core:mini:bot:b2"] [data-desk-approval="waiting"]')).not.toBeNull();
});

it("heads its card with the bot and where the work runs, and sends the agent's own option as any card's", async () => {
  await draw("device-approval");
  const card = q('[data-desk-approval="waiting"]')!;
  expect(card.textContent).toContain("빌드가 맥미니에서 이 일을 하려고 해요");
  expect(card.querySelector('[data-desk-approval-fact="device"]')!.textContent).toBe("기기맥미니");
  expect(all("[data-desk-approval-kind]").map((button) => button.textContent)).toEqual(["거절…", "항상 허용", "한 번 허용"]);
  await press('[data-desk-approval-kind="allow_once"]');
  expect(onApproval).toHaveBeenCalledWith(9, "allow-once", undefined);
});

it("says a card its bot's turn left, and a question of it, are closed, and gives a card back the press its device did not take", async () => {
  const held = deviceMoment("device-approval", Date.UTC(2026, 11, 21, 7, 0));
  const show = (state: "waiting" | "allowed" | "closed") => act(async () => root.render(<TooltipProvider><Thread row={{ number: held.number, bot: "hide", ...held.row } as DeskThreadRow} items={held.items.map((item) => (item.kind === "approval" ? { ...item, state } : item))} /></TooltipProvider>));
  await show("closed");
  expect(q('[data-desk-approval="closed"]')!.textContent).toContain("실행 안 함 · 묻던 일이 끝나 닫힘");
  await show("allowed");
  await show("waiting");
  expect(q<HTMLButtonElement>('[data-desk-approval-kind="allow_once"]')!.disabled).toBe(false);
  const asked = deviceMoment("device-lost", Date.UTC(2026, 11, 21, 7, 0));
  await act(async () => root.render(<TooltipProvider><Thread row={{ number: asked.number, bot: "hide", ...asked.row } as DeskThreadRow} items={asked.items.map((item) => (item.kind === "ask" ? { ...item, replaced: true } : item))} /></TooltipProvider>));
  expect(q('[data-desk-ask-card="replaced"]')!.textContent).toMatch(/^닫힘/u);
});

it("dims a card of a device that is away with when it can be answered, and gives its buttons back once it is there", async () => {
  await draw("device-approval-away");
  expect(q("[data-desk-card-waits]")!.textContent).toBe("맥미니가 연결되면 답할 수 있어요");
  expect(all("[data-desk-approval-kind]").every((button) => (button as HTMLButtonElement).disabled)).toBe(true);
  expect(q("[data-desk-drop]")!.textContent).toBe("맥미니와 연결이 끊겼어요. 다시 이어지면 그동안의 답을 가져올게요.");
  await draw("device-approval");
  expect(q("[data-desk-card-waits]")).toBeNull();
  expect(q("[data-desk-drop]")).toBeNull();
  expect(q<HTMLButtonElement>('[data-desk-approval-kind="allow_once"]')!.disabled).toBe(false);
});

it("says a short drop in one line with nothing to press", async () => {
  await draw("device-drop");
  const line = q("[data-desk-drop]")!;
  expect(line.textContent).toBe("맥미니와 연결이 끊겼어요. 다시 이어지면 그동안의 답을 가져올게요.");
  expect(line.querySelector("button")).toBeNull();
});

it("asks about the lost work in the frame's words with its two answers alone, and sends the answer the core wrote", async () => {
  await draw("device-lost");
  const card = q('[data-desk-ask-card="waiting"]')!;
  expect(card.querySelector("[data-desk-ask-lost]")!.textContent).toMatch(/^맥미니가 꺼졌다 켜졌어요·\d\d:\d\d$/u);
  expect(card.querySelector("[data-desk-ask-question]")!.textContent).toBe("빌드가 하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?");
  expect([...card.querySelectorAll("button")].map((button) => button.textContent)).toEqual(["이어서 시키기", "그만하기"]);
  await press('[data-desk-ask-choice="1"]');
  expect(onAsk).toHaveBeenCalledWith(9, "그만하기", "choice");
});

/** jsdom lays nothing out, so this holds the one inset the card and its line both take; a screen shows where it puts them. */
it("gives the line of lost work that stands over the box the inset its card has between messages", async () => {
  const held = deviceMoment("hide-lost", Date.UTC(2026, 11, 21, 7, 0));
  const row = { number: held.number, bot: "hide", ...held.row } as DeskThreadRow;
  await draw("hide-lost");
  const card = q('[data-desk-ask-card="waiting"]')!.closest(".px-lg");
  expect(card).not.toBeNull();
  await act(async () => root.render(<TooltipProvider><Thread row={row} items={held.items} over={new Set([9])} /></TooltipProvider>));
  expect(q('[data-desk-ask-card="over"]')!.closest(".px-lg")).not.toBeNull();
});

it("asks about work an end of this Hide cut in the same card, by a guest's name and by none for the thread's own bot", async () => {
  await draw("hide-lost");
  const card = () => q('[data-desk-ask-card="waiting"]')!;
  expect(card().querySelector("[data-desk-ask-lost]")!.textContent).toMatch(/^Hide가 꺼졌다 켜졌어요·\d\d:\d\d$/u);
  expect(card().querySelector("[data-desk-ask-question]")!.textContent).toBe("하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?");
  expect([...card().querySelectorAll("button")].map((button) => button.textContent)).toEqual(["이어서 시키기", "그만하기"]);
  await press('[data-desk-ask-choice="0"]');
  expect(onAsk).toHaveBeenCalledWith(9, "이어서 시키기", "choice");

  const held = deviceMoment("hide-lost", Date.UTC(2026, 11, 21, 7, 0));
  const guest = { number: held.number, bot: "hide", ...held.row, participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: "b1", role: "guest", state: "asking" }] } as DeskThreadRow;
  await act(async () => {
    useShellStore.setState({ desk: { bots: [{ id: "hide", name: "Hide", default: true, look: null, photo: null }, { id: "b1", name: "마케팅", default: false, look: null, photo: null }] } as unknown as DeskSection });
    root.render(<TooltipProvider><Thread row={guest} items={held.items.map((item) => (item.kind === "ask" ? { ...item, bot: "b1" } : item))} /></TooltipProvider>);
  });
  expect(card().querySelector("[data-desk-ask-question]")!.textContent).toBe("마케팅이 하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?");
});

it("draws the answer to the question about lost work in this screen's words, whatever the core wrote it in", async () => {
  const held = deviceMoment("device-lost", Date.UTC(2026, 11, 21, 7, 0));
  const items = held.items.map((item) => (item.kind === "ask" ? { ...item, choices: ["Go on", "Stop here"], answer: { choice: 0, text: "Go on", at_ms: 1, message: 10 } } : item));
  await act(async () => root.render(<TooltipProvider><Thread row={{ number: held.number, bot: "hide", ...held.row } as DeskThreadRow} items={[...items, { kind: "user", id: 10, text: "Go on", at_ms: 2, mentions: [] }]} /></TooltipProvider>));
  expect(q("[data-desk-message-mine]")!.textContent).toContain("이어서 시키기");
  expect(document.body.textContent).not.toContain("Go on");
});

it("says whose call was taken back for a seat or an agent of this computer, as Hide's line", async () => {
  const held = deviceMoment("device-refused", Date.UTC(2026, 11, 21, 7, 0));
  const row = { number: held.number, bot: "hide", ...held.row, lead: undefined, participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: "b1", role: "guest", state: "done" }] } as unknown as DeskThreadRow;
  await act(async () => {
    useShellStore.setState({ desk: { bots: [{ id: "hide", name: "Hide", default: true, look: null, photo: null }, { id: "b1", name: "마케팅", default: false, look: null, photo: null }] } as unknown as DeskSection });
    root.render(<TooltipProvider><Thread row={row} items={[{ kind: "notice", id: 20, notice: "seats_full", agent: null, detail: "b1" }, { kind: "notice", id: 21, notice: "bot_refused", agent: null, detail: "agent_unavailable", bot: "b1" }]} /></TooltipProvider>);
  });
  const lines = [...document.querySelectorAll("[data-desk-notice]")];
  expect(lines.map((line) => line.textContent)).toEqual(["마케팅 · 빈 자리가 5분 동안 나지 않아 부르기를 거뒀어요", "마케팅 · 에이전트를 5분 동안 쓸 수 없어 부르기를 거뒀어요"]);
  expect(lines.every((line) => line.closest("[data-desk-message]") === null)).toBe(true);
});

it("says why a message never reached the bot, as Hide's line and not the bot's message", async () => {
  await draw("device-refused");
  const line = q('[data-desk-notice="bot_refused"]')!;
  expect(line.textContent).toBe("맥미니의 Hide가 옛 버전이라 빌드에게 전하지 못했어요 · 업데이트하면 부를 수 있어요");
  expect(line.closest("[data-desk-message]")).toBeNull();
});
