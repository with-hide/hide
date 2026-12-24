// @vitest-environment jsdom
import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, it, onTestFinished, vi } from "vitest";
import type { DeskDraft } from "../../deskBoxes";
import type { DeskItem, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import type { ThreadLine } from "../../desk";
import { TooltipProvider } from "../ui/tooltip";
import { DeskComposer } from "./desk-composer";
import { roomSent, sessionSent, threadSent, type Recalled } from "./recall";

// Mission-135 (operator decision 2026-12-06): with the caret on the box's first line ↑ calls back the operator's
// newest message in that conversation, ↑ again the one before, ↓ the next, and past the newest ↓ brings back what they
// had written before the first ↑, unchanged; on a later line ↑ moves the caret, and an open `@` or `/` menu keeps the
// arrows. Every box that uses `DeskComposer` does it: a bot's room, a bot thread and a session's conversation.
// A line is one the box draws, wrapped ones too (with-hide/hide issue 3782). jsdom lays nothing out, so the boxes here are
// drawn by `drawnRects`, `WIDTH` characters to a line; web/e2e/composer-arrows.spec.ts holds the browser's own layout.

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

const noop = () => undefined;

const WIDTH = 20;
const LINE = 20;

/** The rects a range draws in a box that wraps every `WIDTH` characters, one per line it touches. */
function drawnRects(this: Range): DOMRect[] {
  const from = this.startContainer instanceof Element ? this.startContainer : this.startContainer.parentElement!;
  const root = from.closest("[data-caret-copy], [role=textbox]")!;
  const words = root.textContent ?? "";
  const lines: number[] = [];
  for (let at = 0, line = 0, column = 0; at <= words.length; at += 1) {
    if (column === WIDTH && at < words.length && words[at] !== "\n") [line, column] = [line + 1, 0];
    lines[at] = line;
    [line, column] = words[at] === "\n" ? [line + 1, 0] : [line, column + 1];
  }
  const offset = (node: Node, at: number) => {
    const before = document.createRange();
    before.setStart(root, 0);
    before.setEnd(node, at);
    return before.toString().length;
  };
  const start = offset(this.startContainer, this.startOffset);
  const end = offset(this.endContainer, this.endOffset);
  if (this.collapsed && words === "") return [];
  const first = lines[start]!;
  const last = end > start ? lines[end - 1]! : first;
  return Array.from({ length: last - first + 1 }, (_, at) => new DOMRect(0, (first + at) * LINE, 1, LINE));
}

beforeEach(() => {
  vi.stubGlobal("DOMRect", class { constructor(public x: number, public top: number, public width: number, public height: number) {} get bottom() { return this.top + this.height; } });
  Range.prototype.getClientRects = drawnRects as unknown as Range["getClientRects"];
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
const words = (...texts: string[]): Recalled[] => texts.map((text) => ({ text, mentions: [] }));

async function mount(sent: readonly Recalled[], start: string, { menuOpen = false, chips = false } = {}) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  const shown: DeskDraft[] = [];
  let set: (draft: DeskDraft) => void = noop;
  function Box() {
    const [draft, setDraft] = useState<DeskDraft>({ text: start, mentions: [] });
    set = setDraft;
    shown.push(draft);
    return (
      <TooltipProvider>
        <DeskComposer
          value={draft.text}
          draft={chips ? draft : undefined}
          label="box"
          placeholder=""
          sent={sent}
          menuOpen={menuOpen}
          menu={menuOpen ? <ul role="listbox" /> : null}
          onChange={(text) => setDraft({ text, mentions: [] })}
          onRecall={chips ? (words) => setDraft({ text: words.text, mentions: [...words.mentions] }) : undefined}
          onSend={noop}
        />
      </TooltipProvider>
    );
  }
  await act(async () => root.render(<Box />));
  const field = () => container.querySelector<HTMLElement>("[data-desk-composer-input]")!;
  return {
    text: () => shown.at(-1)!.text,
    draft: () => shown.at(-1)!,
    type: (text: string) => act(async () => set({ text, mentions: [] })),
    /** Puts the caret at `at` in the box's words and presses `key`; true when the box took the key for itself. */
    press: async (key: "ArrowUp" | "ArrowDown", at?: number, { composing = false } = {}) => {
      const box = field();
      const caret = at ?? shown.at(-1)!.text.length;
      if (box instanceof HTMLTextAreaElement) box.setSelectionRange(caret, caret);
      else {
        // The chip box's words here are one text node, or none when the box is empty.
        const range = document.createRange();
        const words = box.firstChild;
        if (words instanceof Text && caret <= words.length) range.setStart(words, caret);
        else range.setStart(box, caret === 0 ? 0 : box.childNodes.length);
        range.collapse(true);
        document.getSelection()!.removeAllRanges();
        document.getSelection()!.addRange(range);
      }
      const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, isComposing: composing });
      await act(async () => {
        box.dispatchEvent(event);
      });
      return event.defaultPrevented;
    },
  };
}

it("↑ calls back the newest message, then each before it, and ↓ goes back down to the words written before", async () => {
  const box = await mount(words("첫 말", "둘째 말"), "쓰던 글");
  expect(await box.press("ArrowUp", 0)).toBe(true);
  expect(box.text()).toBe("둘째 말");
  await box.press("ArrowUp");
  expect(box.text()).toBe("첫 말");
  // Nothing is older: the key moves the caret as it always does.
  expect(await box.press("ArrowUp")).toBe(false);
  expect(box.text()).toBe("첫 말");
  await box.press("ArrowDown");
  expect(box.text()).toBe("둘째 말");
  await box.press("ArrowDown");
  expect(box.text()).toBe("쓰던 글");
  // Back at the words written, ↓ is the caret's again.
  expect(await box.press("ArrowDown")).toBe(false);
});

it("↑ on a later line moves the caret, and ↓ before any ↑ calls nothing back", async () => {
  const box = await mount(words("보낸 말"), "첫 줄\n둘째 줄");
  expect(await box.press("ArrowUp")).toBe(false);
  expect(await box.press("ArrowDown", 0)).toBe(false);
  expect(box.text()).toBe("첫 줄\n둘째 줄");
  // From the first line it calls back.
  expect(await box.press("ArrowUp", 2)).toBe(true);
  expect(box.text()).toBe("보낸 말");
});

for (const [name, chips] of [["a plain box", false], ["a bot box", true]] as const) {
  it(`in ${name}, a wrapped line is as many lines as it draws: ↑ calls back from the first and ↓ moves on from the last`, async () => {
    const long = "한 줄로 길게 쓴 말이라 상자에서 두 줄로 접힌다 그리고 끝";
    const older = "예전에 보낸 말";
    const box = await mount(words(older, long), long, { chips });
    // The second line it draws is the caret's own.
    expect(await box.press("ArrowUp", WIDTH + 5)).toBe(false);
    // Where it wraps, the caret may be drawn on either line, so both arrows stay the caret's.
    expect(await box.press("ArrowUp", WIDTH)).toBe(false);
    expect(await box.press("ArrowUp", 5)).toBe(true);
    expect(box.text()).toBe(long);
    // The recalled message wraps too: from its end ↑ moves the caret up rather than going older, and ↓ moves it down
    // from its first line.
    expect(await box.press("ArrowUp")).toBe(false);
    expect(await box.press("ArrowDown", 5)).toBe(false);
    expect(await box.press("ArrowDown", WIDTH)).toBe(false);
    expect(await box.press("ArrowDown")).toBe(true);
    expect(box.text()).toBe(long);
    await box.press("ArrowUp", 0);
    await box.press("ArrowUp", 0);
    expect(box.text()).toBe(older);
  });
}

it("no arrow calls anything back while an input method composes", async () => {
  const box = await mount(words("보낸 말"), "한");
  expect(await box.press("ArrowUp", 0, { composing: true })).toBe(false);
  expect(box.text()).toBe("한");
  await box.press("ArrowUp", 0);
  expect(await box.press("ArrowDown", undefined, { composing: true })).toBe(false);
  expect(box.text()).toBe("보낸 말");
});

it("↑ on an empty first line calls back, and ↓ brings the lines written back whole", async () => {
  const box = await mount(words("보낸 말"), "\n둘째 줄");
  expect(await box.press("ArrowUp", 0)).toBe(true);
  expect(box.text()).toBe("보낸 말");
  await box.press("ArrowDown");
  expect(box.text()).toBe("\n둘째 줄");
});

it("a message called back and then edited is the operator's words, which ↓ leaves and the next ↑ comes back to", async () => {
  const box = await mount(words("첫 말", "둘째 말"), "");
  await box.press("ArrowUp");
  await box.type("둘째 말 고침");
  expect(await box.press("ArrowDown")).toBe(false);
  await box.press("ArrowUp", 0);
  expect(box.text()).toBe("둘째 말");
  await box.press("ArrowDown");
  expect(box.text()).toBe("둘째 말 고침");
});

it("an open @ or / menu keeps the arrows", async () => {
  const box = await mount(words("보낸 말"), "@", { menuOpen: true });
  expect(await box.press("ArrowUp", 0)).toBe(false);
  expect(box.text()).toBe("@");
});

it("a box with no message sent leaves ↑ to the caret", async () => {
  const box = await mount([], "쓰던 글");
  expect(await box.press("ArrowUp", 0)).toBe(false);
});

it("a bot box calls a message back with its chips", async () => {
  const mention = { kind: "project" as const, id: "/work/app", name: "app" };
  const sent: Recalled[] = [{ text: "@project(/work/app app) 고쳐 줘", mentions: [mention] }];
  const box = await mount(sent, "", { chips: true });
  expect(await box.press("ArrowUp", 0)).toBe(true);
  expect(box.draft()).toEqual({ text: "@project(/work/app app) 고쳐 줘", mentions: [mention] });
  await box.press("ArrowDown");
  expect(box.draft()).toEqual({ text: "", mentions: [] });
});

const operator = { kind: "operator" } as const;
const row = (number: number, text: string, more: Partial<DeskThreadRow> = {}) => ({ number, bot: "b1", opener: operator, text, text_cut: false, ...more }) as DeskThreadRow;

it("a bot room calls back the operator's posts in that bot's room, not an automation's, another bot's or one its row cuts", () => {
  const rows = [
    row(1, "첫 글 @project(/work/app app)"),
    row(2, "다른 봇", { bot: "b2" }),
    row(3, "자동화 글", { opener: { kind: "automation", id: "a", name: "아침", day: "2026-12-06" } }),
    row(4, "긴 글", { text_cut: true }),
    row(5, "같은 글"),
    row(6, "같은 글"),
  ];
  expect(roomSent(rows, "b1")).toEqual([
    { text: "첫 글 @project(/work/app app)", mentions: [{ kind: "project", id: "/work/app", name: "app" }] },
    { text: "같은 글", mentions: [] },
  ]);
});

it("a bot thread calls back the operator's first post and replies, not an outside connection's", () => {
  const page = { row: row(1, "첫 글"), head: { item: 1, text: "첫 글", mentions: [], attachments: [], at_unix_ms: 1, author: { kind: "operator" } } } as Pick<DeskThreadPage, "row" | "head">;
  const items: DeskItem[] = [
    { kind: "reply", id: 2, agent: "claude", text: "답", at_ms: 2, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
    { kind: "user", id: 3, text: "다음 말", at_ms: 3, mentions: [] },
    { kind: "user", id: 4, text: "로컬 글", at_ms: 4, mentions: [], author: { kind: "operator", from: "Muse" } },
    { kind: "user", id: 5, text: "연결 글", at_ms: 5, mentions: [], author: { kind: "connection", id: "c", name: "슬랙" } },
  ];
  expect(threadSent(page, items).map((one) => one.text)).toEqual(["첫 글", "다음 말", "로컬 글"]);
  expect(threadSent({ ...page, row: row(1, "첫 글", { opener: { kind: "connection", id: "c", name: "슬랙" } }) }, items).map((one) => one.text)).toEqual(["다음 말", "로컬 글"]);
});

it("a session's conversation calls back the operator's own lines without their files, never a letter", () => {
  const user = (id: string, text: string, origin: "operator" | "letter") => ({ kind: "user", id, message: null, text, images: [], origin, peer: null, letterKind: null, summary: null, end: null, atMs: null }) as ThreadLine;
  const lines = [user("1", "고쳐 줘", "operator"), user("2", "편지", "letter"), { kind: "agent", id: "3", message: null, text: "네", atMs: null } as ThreadLine, user("4", '"/tmp/a.png" 이거 봐', "operator")];
  expect(sessionSent(lines).map((one) => one.text)).toEqual(["고쳐 줘", "이거 봐"]);
});
