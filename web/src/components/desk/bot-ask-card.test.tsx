// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { DeskBotAskCard, type DeskBotAsk } from "./bot-ask-card";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

const ask: DeskBotAsk = {
  kind: "ask", id: 9, question: "Merge the fix?", choices: ["Merge", "Not yet"],
  session: { agent_id: "agent-1", pane_id: "w1:p4", name: "fix-login" }, at_ms: 0, answer: null,
};

let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function render(node: React.ReactNode): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
  return host;
}

function press(host: HTMLElement, selector: string) {
  const button = host.querySelector<HTMLButtonElement>(selector);
  expect(button, selector).not.toBeNull();
  act(() => button!.click());
}

/** B18, B46, B52: a choice sends its words as a choice; `직접 답하기` opens one line under the choices whose words go as the operator's own. */
it("sends a choice's words or the operator's own, and goes to the session it is about", async () => {
  const onAnswer = vi.fn(() => Promise.resolve(true));
  const onSession = vi.fn();
  const host = await render(<DeskBotAskCard item={ask} onAnswer={onAnswer} onSession={onSession} />);
  expect(host.querySelector("[data-desk-ask-question]")?.textContent).toBe("Merge the fix?");

  press(host, "[data-desk-ask-go]");
  expect(onSession).toHaveBeenCalledWith("w1:p4");

  press(host, "[data-desk-ask-choice='1']");
  expect(onAnswer).toHaveBeenLastCalledWith("Not yet", "choice");

  const again = await render(<DeskBotAskCard item={ask} onAnswer={onAnswer} onSession={onSession} />);
  expect(again.querySelector("[data-desk-ask-own]")).toBeNull();
  press(again, "[data-desk-ask-own-open]");
  const field = again.querySelector<HTMLInputElement>("[data-desk-ask-own]")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "  Wait for Monday ");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  press(again, "[data-desk-ask-send]");
  expect(onAnswer).toHaveBeenLastCalledWith("Wait for Monday", "direct");
});

// Verifier round 2 (O1): a made bot's card said Hide Bot asked.
it("is headed by the asking bot's name, and Hide Bot's with none given", async () => {
  const made = await render(<DeskBotAskCard item={ask} who="Release" onAnswer={() => Promise.resolve(true)} onSession={() => undefined} />);
  expect(made.querySelector("[data-desk-ask-card]")?.getAttribute("aria-label")).toBe("Release asks you");
  const hide = await render(<DeskBotAskCard item={ask} onAnswer={() => Promise.resolve(true)} onSession={() => undefined} />);
  expect(hide.querySelector("[data-desk-ask-card]")?.getAttribute("aria-label")).toBe("Hide Bot asks you");
});

/** A refused answer leaves the card to answer again; an answered card, or one the agent's next question replaced, is one dim line with nothing to press. */
it("can be answered again after a refusal and folds once answered or replaced", async () => {
  const onAnswer = vi.fn(() => Promise.resolve(false));
  const host = await render(<DeskBotAskCard item={ask} onAnswer={onAnswer} onSession={() => undefined} />);
  await act(async () => host.querySelector<HTMLButtonElement>("[data-desk-ask-choice='0']")!.click());
  expect(host.querySelector<HTMLButtonElement>("[data-desk-ask-choice='0']")!.disabled).toBe(false);

  const answered = await render(<DeskBotAskCard item={{ ...ask, answer: { choice: 0, text: "Merge", at_ms: 0, message: 10 } }} onAnswer={onAnswer} onSession={() => undefined} />);
  expect(answered.querySelector("[data-desk-ask-card]")?.getAttribute("data-desk-ask-card")).toBe("answered");
  expect(answered.querySelectorAll("button")).toHaveLength(0);

  const replaced = await render(<DeskBotAskCard item={{ ...ask, replaced: true }} onAnswer={onAnswer} onSession={() => undefined} />);
  expect(replaced.querySelector("[data-desk-ask-card]")?.getAttribute("data-desk-ask-card")).toBe("replaced");
  expect(replaced.querySelectorAll("button")).toHaveLength(0);
});
