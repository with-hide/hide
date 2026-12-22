// @vitest-environment jsdom
import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import answerStyle from "../../../../contracts/bot-answer-style.json";
import { botDraft, type BotDraft } from "../../deskBots";
import { INTERFACE_LANGUAGES } from "../../i18n/locale";
import { TooltipProvider } from "../ui/tooltip";
import { BotSettings } from "./bot-settings";

// mission-181 decisions 1, 25 (final.html 3): 답변 스타일 under 역할 holds the operator's own words alone, and the default
// they are added to reads over the box.

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function open(answer: string | null) {
  let draft: BotDraft = { ...botDraft(null, { agent: null, model: null, effort: null, answerStyle: answer }), name: "Reviewer" };
  function Settings() {
    const [now, set] = useState(draft);
    draft = now;
    return <BotSettings bot={null} draft={now} agents={[]} projects={[]} busy={false} error={null} onDraft={(part) => set((before) => ({ ...before, ...part }))} onPhoto={() => {}} onSave={() => {}} onDelete={() => {}} />;
  }
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><Settings /></TooltipProvider>));
  return () => draft;
}
const at = <E extends HTMLElement>(mark: string) => document.querySelector<E>(`[data-bot-settings-${mark}]`);

it("keeps the default out of the answer style box and reads it over the box when asked", async () => {
  const draft = await open("");
  const box = at<HTMLTextAreaElement>("style-words")!;
  expect([box.value, box.placeholder]).toEqual(["", "e.g. Talk to me casually"]);
  expect(at("style")!.textContent).toContain("Added to the default style. Where they differ, what you write here wins.");
  expect(at("words")!.compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING, "under the role").toBeTruthy();
  const toggle = at<HTMLButtonElement>("style-toggle")!;
  expect([at("style-default"), toggle.getAttribute("aria-expanded"), toggle.textContent]).toEqual([null, "false", "Show the default style"]);
  await act(async () => toggle.click());
  // The very sentences a bot is told.
  expect(at("style-default")!.textContent).toBe(answerStyle.en.join("\n"));
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  expect([box.value, draft().answerStyle], "reading it fills nothing in").toEqual(["", ""]);
  await act(async () => toggle.click());
  expect(at("style-default")).toBeNull();
});

it("changes the answer style alone as it is written", async () => {
  const draft = await open("");
  const box = at<HTMLTextAreaElement>("style-words")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(box, "반말로 편하게 해줘");
    box.dispatchEvent(new Event("input", { bubbles: true }));
  });
  expect([draft().answerStyle, draft().words]).toEqual(["반말로 편하게 해줘", ""]);
});

it("shows no answer style on a core that keeps none", async () => {
  await open(null);
  expect(at("words")).not.toBeNull();
  expect(at("style")).toBeNull();
});

it("holds the default sentence for sentence in every interface language", () => {
  expect(Object.keys(answerStyle).sort()).toEqual([...INTERFACE_LANGUAGES].sort());
  for (const language of INTERFACE_LANGUAGES) {
    expect(answerStyle[language], language).toHaveLength(answerStyle.en.length);
    expect(answerStyle[language].every((line) => line.trim() === line && line !== "" && !line.includes("\n")), language).toBe(true);
  }
});
