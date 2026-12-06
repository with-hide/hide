// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import type { DeskItem } from "../../desk";
import { TooltipProvider } from "../ui/tooltip";
import { DeskChat, type DeskFound } from "./desk-chat";

it("draws the bot's interim words on the rail and only the closing text in the reply body", async () => {
  const interim = "The session id was `agent-56611`; send to it by name.";
  const mission = { id: "mission-63", title: "결제 흐름 정리" };
  const answer = "편지를 보냈어요.";
  const reply: DeskItem = {
    kind: "reply", id: 14, agent: "claude", text: answer, at_ms: 1, state: "done", thought_ms: null, mentions: [], missions: [mission],
    lines: [
      { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "first", title: "List", status: "completed" } },
      { kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: `${interim} @mission(${mission.id} ${mission.title})` } } },
      { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "second", title: "Send", status: "completed" } },
    ],
  };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={[reply]} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));

  expect(Array.from(container.querySelectorAll("[data-conversation-text]"), (row) => row.textContent)).toEqual([answer]);
  const progress = container.querySelector("[data-rail-progress]");
  expect(progress?.textContent).toContain("send to it by name.");
  expect(progress?.querySelector("[data-desk-mission-mention]")?.textContent).toBe(mission.title);
  expect(progress?.getAttribute("data-rail-link")).toBe("up down");
});

// mission-132 `find`: a find's hit in a Hide Bot thread lights its term where it first stands, in a reply's words, the
// operator's words or the first post, as a session's find lights its message, and brings it to the middle.
it("lights a find's hit in a reply, in the operator's words and in the first post, and brings it to the middle", async () => {
  const scrolled: string[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const items: DeskItem[] = [
    { kind: "user", id: 3, text: "포트를 바꿔 줘", at_ms: 1, mentions: [] },
    { kind: "reply", id: 4, agent: "claude", text: "Port 8080으로 바꿨어요.", at_ms: 2, state: "done", thought_ms: null, mentions: [], missions: [] },
  ];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const first = { item: 1, text: "배포 포트 점검", mentions: [], attachments: [], at_ms: 0, replies: 2 };
  const draw = (found: DeskFound) => root.render(
    <TooltipProvider>
      <DeskChat items={items} first={first} found={found} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  );
  const lit = () => Array.from(container.querySelectorAll("[data-desk-found] [data-markdown-lit]"), (one) => one.textContent);
  await act(async () => draw({ item: 4, term: "port", at: "1/3:4" }));
  expect(lit()).toEqual(["Port"]);
  expect(scrolled.at(-1)).toBe("Port");
  await act(async () => draw({ item: 3, term: "포트", at: "2/3:3" }));
  expect(lit()).toEqual(["포트"]);
  expect(container.querySelector("[data-desk-found] [data-desk-item='user']")).not.toBeNull();
  await act(async () => draw({ item: 1, term: "포트", at: "3/3:1" }));
  expect(lit()).toEqual(["포트"]);
  expect(container.querySelector("[data-desk-found]")?.hasAttribute("data-desk-thread-first")).toBe(true);
  expect(scrolled).toHaveLength(3);
});

// Mission-132 thread-chips: a bot thread's working line has no owl, since the bot's face says who works, and a reply that
// names a thread in its words draws the thread's chip, which opens it.
it("draws a bot thread's working line without the owl and a thread its reply names as the thread's chip", async () => {
  const reply: DeskItem = { kind: "reply", id: 3, agent: "claude", text: "이어갈 만한 건 @thread(18 커리큘럼 정리)예요.", at_ms: 1, state: "done", thought_ms: null, mentions: [], missions: [] };
  const asked: DeskItem = { kind: "user", id: 4, text: "그럼 그걸로", at_ms: 2, mentions: [] };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const onMention = vi.fn();
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={[reply, asked]} live={{ text: "", lines: [], cut: 0, mentions: [], missions: [] }} working={{ phase: "thinking", since: null }} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={onMention} onHanded={noop} />
    </TooltipProvider>,
  ));

  expect(container.querySelector("[data-working-line]")).not.toBeNull();
  expect(container.querySelector("[data-working-owl]")).toBeNull();
  const chip = container.querySelector<HTMLElement>('[data-conversation-text] [data-mention-chip="thread"]')!;
  expect(chip.textContent).toBe("#18 커리큘럼 정리");
  await act(async () => chip.click());
  expect(onMention).toHaveBeenCalledWith({ kind: "thread", id: "18", name: "커리큘럼 정리" });
});
