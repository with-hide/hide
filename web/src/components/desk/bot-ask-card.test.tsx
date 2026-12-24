// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { DeskBotAskCard, questionFoldOf, type DeskBotAsk } from "./bot-ask-card";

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

/** The core keeps a card's fold (`desk_ask_fold`): a card its page names folded draws as `다시 보기`, which opens it; `×` folds one the core would fold, and a card it would not fold has no `×`. */
it("draws the folds the page carries and sends × and 다시 보기 to the core", async () => {
  const onAnswer = vi.fn();
  const send = vi.fn();
  const folded = questionFoldOf(4, { folded_asks: [ask.id] }, send);
  const closed = await render(<DeskBotAskCard item={ask} who="Marketing" fold={folded} onAnswer={onAnswer} />);
  expect(closed.querySelector("[data-desk-ask-choice]")).toBeNull();
  press(closed, "[data-desk-ask-reopen]");
  expect(send).toHaveBeenLastCalledWith("desk:4:9", "open");

  const open = questionFoldOf(4, { question: { id: "desk:4:10" }, question_folds: true }, send);
  const next = await render(<DeskBotAskCard item={{ ...ask, id: 10 }} fold={open} onAnswer={onAnswer} />);
  press(next, "[data-desk-ask-collapse]");
  expect(send).toHaveBeenLastCalledWith("desk:4:10", "dismissed");

  const held = await render(<DeskBotAskCard item={{ ...ask, id: 11 }} fold={questionFoldOf(4, { question: { id: "desk:4:12" }, held_question: { id: "desk:4:11" } }, send)} onAnswer={onAnswer} />);
  press(held, "[data-desk-ask-collapse]");
  expect(send).toHaveBeenLastCalledWith("desk:4:11", "dismissed");

  const fixed = await render(<DeskBotAskCard item={{ ...ask, id: 10 }} fold={questionFoldOf(4, { question: { id: "desk:4:10" } }, send)} onAnswer={onAnswer} />);
  expect(fixed.querySelector("[data-desk-ask-collapse]")).toBeNull();
  expect(onAnswer).not.toHaveBeenCalled();
});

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
  expect(hide.querySelector("[data-desk-ask-card]")?.getAttribute("aria-label")).toBe("The bot asks you");
});

/** A refused answer leaves the card to answer again; an answered card, or one the agent's next question replaced, is one dim line with nothing to press. */
it("can be answered again after a refusal and folds once answered or replaced", async () => {
  const onAnswer = vi.fn(() => Promise.resolve(false));
  const host = await render(<DeskBotAskCard item={ask} onAnswer={onAnswer} onSession={() => undefined} />);
  await act(async () => host.querySelector<HTMLButtonElement>("[data-desk-ask-choice='0']")!.click());
  expect(host.querySelector<HTMLButtonElement>("[data-desk-ask-choice='0']")!.disabled).toBe(false);

  const fold = { folded: [ask.id], foldable: [ask.id], set: vi.fn() };
  const answered = await render(<DeskBotAskCard fold={fold} item={{ ...ask, answer: { choice: 0, text: "Merge", at_ms: 0, message: 10 } }} onAnswer={onAnswer} onSession={() => undefined} />);
  expect(answered.querySelector("[data-desk-ask-card]")?.getAttribute("data-desk-ask-card")).toBe("answered");
  expect(answered.querySelectorAll("button")).toHaveLength(0);
  const replaced = await render(<DeskBotAskCard fold={fold} item={{ ...ask, replaced: true }} onAnswer={onAnswer} onSession={() => undefined} />);
  expect(replaced.querySelector("[data-desk-ask-card]")?.getAttribute("data-desk-ask-card")).toBe("replaced");
  expect(replaced.querySelectorAll("button")).toHaveLength(0);
  expect(fold.set).not.toHaveBeenCalled();
});

/** A step Hide asks about before it makes it: the line, then everything that goes with it as it stands, and the act's own word or the operator doing it; a choice is the only answer the card takes. */
it("draws what goes with Hide's own question apart, whole and as written, and offers its two answers alone", async () => {
  const onAnswer = vi.fn(() => Promise.resolve(true));
  const words = "첫 줄\n\n  둘째 줄 <b>";
  const step: DeskBotAsk = { ...ask, session: null, screen: "s-1-a", question: `카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?\n글을 전부 읽지 못했어요.\n\n${words}`, choices: ["보내기", "직접 할게요"] };
  const host = await render(<DeskBotAskCard item={step} fold={{ folded: [step.id], foldable: [step.id], set: vi.fn() }} onAnswer={onAnswer} />);
  expect(host.querySelector("[data-desk-ask-question]")?.textContent).toBe("카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?");
  expect(host.querySelector("[data-ask-note]")?.textContent).toBe("글을 전부 읽지 못했어요.");
  expect(host.querySelector("[data-ask-words]")?.textContent).toBe(words);
  expect([...host.querySelectorAll("button")].map((button) => button.textContent)).toEqual(["보내기", "직접 할게요"]);
  press(host, "[data-desk-ask-choice='0']");
  expect(onAnswer).toHaveBeenLastCalledWith("보내기", "choice");
  // The agent's own question keeps its paragraphs where they are.
  const own = await render(<DeskBotAskCard item={{ ...ask, question: "하나\n\n둘" }} onAnswer={onAnswer} />);
  expect(own.querySelector("[data-desk-ask-question]")?.textContent).toBe("하나\n\n둘");
  expect(own.querySelector("[data-ask-words]")).toBeNull();
  // Answered, it folds to what was asked, without the words.
  const folded = await render(<DeskBotAskCard item={{ ...step, answer: { choice: 0, text: "보내기", at_ms: 1, message: 10 } }} onAnswer={onAnswer} />);
  expect(folded.textContent).not.toContain("둘째 줄");
});
