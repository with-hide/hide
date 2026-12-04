// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import type { DeskItem } from "../../desk";
import { TooltipProvider } from "../ui/tooltip";
import { DeskChat } from "./desk-chat";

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
