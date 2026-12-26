// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskOutput } from "../../desk";
import { useUiStore } from "../../ui";
import type { AskLine } from "../open-asks";
import { TooltipProvider } from "../ui/tooltip";
import { SessionViews, outputTrayViews } from "./output-shelf";
import type { RunningWork } from "./running-work";
import { ROW_FACE, ThreadAsks, type TrayRunning } from "./thread-asks";

// The tray's rows reach the terminal's modules, whose colours read a canvas a test window has none of.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

// Expected answers are the Doop page `볼 것 더 잘 보이게 (12-07)`, candidate B, frames ⑤ and ⑥, and the mockup
// one-regular.html of mission-135 tray-hierarchy (operator 2026-12-07): one item is its own row that acts at once,
// several fold under a head, rows under a head start at its words, and a hairline stands only between kinds.

const output = (id: string, seen: boolean): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/tax/2026/${id}.md`, url: null });
const ASK: AskLine = { id: "missed-1-0", text: "이 브랜치를 지금 머지할지", at_unix_ms: 1_000 };
const WORK: RunningWork = { sessions: 1, subagents: 0, background: 0, since: 500, items: [] };
const RUNNING: TrayRunning = { work: WORK, onGo: () => undefined, onOpen: () => undefined, canGo: () => false, face: ROW_FACE };
// Where a head's words start, which the rows it unfolds start at: the row's edge, the mark column and the gap after it.
const WORDS_START = "pl-[calc(var(--spacing-md)+var(--size-agent-mark)+var(--spacing-xs))]";
const background = (id: string, task: string) => ({ id, kind: "background" as const, since: 600, subagent: { id, task, started_unix_ms: 600 } });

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

function host() {
  const element = document.createElement("div");
  document.body.append(element);
  const root = createRoot(element);
  mounted.push(root);
  return { element, root };
}

/** The tray over a session's box, its Views being `outputs`, as `ThreadView` mounts it. */
async function tray(outputs: DeskOutput[], opened: string[] = []) {
  const { element, root } = host();
  const draw = (next: DeskOutput[]) => root.render(<TooltipProvider><ThreadAsks asks={[ASK]} onGo={vi.fn()} onSet={vi.fn()} views={outputTrayViews(next, (one) => opened.push(one.id))} running={RUNNING} /></TooltipProvider>);
  await act(async () => draw(outputs));
  return { element, redraw: (next: DeskOutput[]) => act(async () => draw(next)) };
}

it("stands 볼 것 between 확인할 것 and 도는 중, one head row of its count and the newest name, only while a View is not looked at", async () => {
  const { element, redraw } = await tray([output("01-hometax", false), output("02-vat", false), output("notes", true)]);
  const order = Array.from(element.querySelectorAll("[data-desk-thread-ask-row], [data-tray-views-head], [data-running-head]"), (one) => (one.hasAttribute("data-desk-thread-ask-row") ? "ask" : one.hasAttribute("data-tray-views-head") ? "views" : "running"));
  expect(order).toEqual(["ask", "views", "running"]);
  const head = element.querySelector<HTMLElement>("[data-tray-views-head]")!;
  expect(head.textContent).toBe("To look at 2·01-hometax.md +1 more");
  expect(head.querySelector('[data-mark="look"]'), "the foreground dot").not.toBeNull();
  // One View left: its own row, its name alone and no count, nothing to fold.
  await redraw([output("01-hometax", true), output("02-vat", false)]);
  expect(element.querySelector("[data-tray-views-head]")?.textContent).toBe("To look at·02-vat.md");
  expect(element.querySelector("[data-tray-views-head]")?.getAttribute("data-tray-head")).toBe("fixed");
  // All looked at: the line goes, and the rest of the tray stays.
  await redraw([output("01-hometax", true), output("02-vat", true)]);
  expect(element.querySelector("[data-tray-views]")).toBeNull();
  expect(element.querySelector("[data-running-head]")).not.toBeNull();
});

it("unfolds under the same head row the 뷰 N chip's own rows of the Views not looked at, opens one as that chip's row does, and lets it leave once looked at", async () => {
  const views = [output("01-hometax", false), output("02-vat", false), output("notes", true)];
  const opened: string[] = [];
  const { element, redraw } = await tray(views, opened);
  const head = () => element.querySelector<HTMLElement>("[data-tray-views-head]")!;
  const folded = { text: head().textContent, look: head().className };
  await act(async () => head().click());
  expect({ text: head().textContent, look: head().className }).toEqual(folded);
  expect(head().getAttribute("aria-expanded")).toBe("true");
  const rows = () => Array.from(element.querySelectorAll<HTMLElement>("[data-tray-views-list] [data-desk-view-row]"));
  expect(rows().map((row) => row.dataset.deskViewRow)).toEqual(["01-hometax", "02-vat"]);
  // The rows are the chip's: the same row, drawn from the same View, reads the same in the chip's menu.
  const chip = host();
  await act(async () => chip.root.render(<TooltipProvider><SessionViews outputs={views} onOpen={vi.fn()} /></TooltipProvider>));
  await act(async () => chip.element.querySelector<HTMLElement>("[data-desk-views]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
  const menuRow = document.body.querySelector<HTMLElement>('[data-desk-views-list] [data-desk-view-row="01-hometax"]')!;
  expect(rows()[0]!.textContent).toBe(menuRow.textContent);
  await act(async () => rows()[0]!.click());
  expect(opened).toEqual(["01-hometax"]);
  // The last one left is its own row, no list under a head: a press on it opens it at once.
  await redraw([{ ...views[0]!, seen: true }, views[1]!, views[2]!]);
  expect(element.querySelector("[data-tray-views-list]")).toBeNull();
  expect(head().getAttribute("aria-expanded")).toBeNull();
  await act(async () => head().click());
  expect(opened).toEqual(["01-hometax", "02-vat"]);
});

it("folds two Views again on a press of their head", async () => {
  const { element } = await tray([output("01-hometax", false), output("02-vat", false)]);
  const head = () => element.querySelector<HTMLElement>("[data-tray-views-head]")!;
  await act(async () => head().click());
  expect(element.querySelector("[data-tray-views-list]")).not.toBeNull();
  await act(async () => head().click());
  expect(element.querySelector("[data-tray-views-list]")).toBeNull();
});

it("draws each kind with one item as that item's own row, a press acting on it at once (one-regular.html ①)", async () => {
  const onGo = vi.fn();
  const going = vi.fn();
  const opened: string[] = [];
  const { element, root } = host();
  const work: RunningWork = { sessions: 0, subagents: 0, background: 1, since: 600, items: [background("w1", "pnpm test --watch")] };
  await act(async () => root.render(<TooltipProvider><ThreadAsks asks={[ASK]} onGo={onGo} onSet={vi.fn()} views={outputTrayViews([output("draft", false)], (one) => opened.push(one.id))} running={{ ...RUNNING, work, onGo: going, canGo: () => true }} /></TooltipProvider>));
  // No head row with a count and no chevron anywhere: each line is its item.
  expect(element.querySelector("[data-desk-thread-asks-head]")).toBeNull();
  expect(element.querySelectorAll('[data-tray-head="folded"], [data-tray-head="open"]')).toHaveLength(0);
  expect(element.querySelector("[data-desk-thread-ask-row]")?.textContent).toContain("To check·이 브랜치를 지금 머지할지");
  await act(async () => element.querySelector<HTMLElement>("[data-desk-thread-ask]")!.click());
  expect(onGo).toHaveBeenCalledWith(ASK);
  await act(async () => element.querySelector<HTMLElement>("[data-tray-views-head]")!.click());
  expect(opened).toEqual(["draft"]);
  const one = element.querySelector<HTMLElement>('[data-running-tray="one"]')!;
  expect(one.textContent).toContain("Running·pnpm test --watch");
  expect(one.querySelector("[data-running-counts]"), "no count for one").toBeNull();
  await act(async () => one.click());
  expect(going).toHaveBeenCalledWith(work.items[0]);
});

it("folds two or more of a kind under a head, unfolds them from its words' start, and draws a hairline only between kinds (one-regular.html ③ ④)", async () => {
  const { element, root } = host();
  const asks: AskLine[] = [ASK, { id: "missed-1-1", text: "다크 모드도 찍을지", at_unix_ms: 2_000 }];
  const work: RunningWork = { sessions: 0, subagents: 0, background: 2, since: 600, items: [background("w1", "pnpm test --watch"), background("w2", "cargo watch")] };
  await act(async () => root.render(<TooltipProvider><ThreadAsks asks={asks} onGo={vi.fn()} onSet={vi.fn()} views={outputTrayViews([output("a", false), output("b", false)], vi.fn())} running={{ ...RUNNING, work }} /></TooltipProvider>));
  const heads = () => Array.from(element.querySelectorAll<HTMLElement>("[data-tray-head]"));
  expect(heads().map((head) => head.dataset.trayHead)).toEqual(["folded", "folded", "folded"]);
  // The heads' words are the body's regular weight; their colour alone tells the kinds apart.
  expect(element.querySelector("[data-desk-thread-asks]")!.innerHTML).not.toContain("font-semibold");
  for (const head of heads()) await act(async () => head.click());
  expect(heads().map((head) => head.dataset.trayHead)).toEqual(["open", "open", "open"]);
  const rows = [
    ...element.querySelectorAll<HTMLElement>("[data-desk-thread-ask-row]"),
    ...element.querySelectorAll<HTMLElement>("[data-tray-views-list] [data-desk-view-row]"),
    ...element.querySelectorAll<HTMLElement>("[data-running-row]"),
  ];
  expect(rows).toHaveLength(6);
  for (const row of rows) expect(row.className, row.outerHTML.slice(0, 80)).toContain(WORDS_START);
  // Two hairlines, between the three kinds, and none between a head and its rows.
  expect(element.querySelectorAll('[aria-hidden="true"].bg-hairline')).toHaveLength(2);
});

it("folds the unfolded 볼 것 line on Esc before Esc reaches what is under it", async () => {
  const under = vi.fn();
  const pop = useUiStore.getState().pushEscape(under);
  try {
    const { element } = await tray([output("01-hometax", false), output("02-vat", false)]);
    await act(async () => element.querySelector<HTMLElement>("[data-tray-views-head]")!.click());
    expect(element.querySelector("[data-tray-views]")?.getAttribute("data-tray-views-open")).toBe("true");
    await act(async () => useUiStore.getState().escapeLayers.at(-1)!());
    expect(element.querySelector("[data-tray-views]")?.getAttribute("data-tray-views-open")).toBe("false");
    expect(under).not.toHaveBeenCalled();
  } finally {
    pop();
  }
});

// Operator 2026-12-07: `×`, `⌄` and `↗` stand in one end column, the same box at the same right edge on every line, so
// the times just left of it line up too.
it("stands every line's ×, chevron or ↗ in one end column at one right edge, a line with none holding it empty", async () => {
  const { element, root } = host();
  const work: RunningWork = { sessions: 0, subagents: 0, background: 1, since: 600, items: [background("w1", "pnpm test --watch")] };
  const draw = (views: DeskOutput[]) => root.render(<TooltipProvider><ThreadAsks asks={[ASK]} onGo={vi.fn()} onSet={vi.fn()} views={outputTrayViews(views, vi.fn())} running={{ ...RUNNING, work }} /></TooltipProvider>);
  const ends = () => Array.from(element.querySelectorAll<HTMLElement>("[data-tray-end]"), (end) => ({ kind: end.dataset.trayEnd, look: end.className.split(" ").filter((one) => ["flex", "shrink-0", "p-xxs"].includes(one)).sort().join(" "), row: end.closest("[data-desk-thread-ask-row], [data-tray-head]")!.className.split(" ").filter((one) => /^pr-/.test(one)).join(" ") }));
  await act(async () => draw([output("a", false), output("b", false)]));
  expect(ends()).toEqual([
    { kind: "dismiss", look: "flex p-xxs shrink-0", row: "pr-xs" },
    { kind: "chevron", look: "flex p-xxs shrink-0", row: "pr-xs" },
    { kind: "empty", look: "flex p-xxs shrink-0", row: "pr-xs" },
  ]);
  await act(async () => draw([output("a", false)]));
  expect(ends().map((end) => end.kind)).toEqual(["dismiss", "end", "empty"]);
});

// Review round 1, S1: a kind unfolded that drops to one item reads as that item's row and holds no Esc layer, so the
// next Esc reaches what is under the tray (in a Hide Bot thread, ■'s stop); 도는 중, 볼 것 and 확인할 것 alike.
it("lets Esc through once an unfolded kind drops to one item", async () => {
  const under = vi.fn();
  const pop = useUiStore.getState().pushEscape(under);
  try {
    const { element, root } = host();
    const two: RunningWork = { sessions: 0, subagents: 0, background: 2, since: 600, items: [background("w1", "pnpm test --watch"), background("w2", "cargo watch")] };
    const asks: AskLine[] = [ASK, { id: "missed-1-1", text: "다크 모드도 찍을지", at_unix_ms: 2_000 }];
    const draw = (one: boolean) => root.render(<TooltipProvider><ThreadAsks asks={one ? [ASK] : asks} onGo={vi.fn()} onSet={vi.fn()} views={outputTrayViews(one ? [output("a", false)] : [output("a", false), output("b", false)], vi.fn())} running={{ ...RUNNING, work: one ? { ...two, background: 1, items: [two.items[0]!] } : two }} /></TooltipProvider>);
    await act(async () => draw(false));
    for (const head of Array.from(element.querySelectorAll<HTMLElement>('[data-tray-head="folded"]'))) await act(async () => head.click());
    expect(useUiStore.getState().escapeLayers).toHaveLength(4);
    await act(async () => draw(true));
    expect(element.querySelectorAll('[data-tray-head="open"], [data-tray-head="folded"]')).toHaveLength(0);
    expect(useUiStore.getState().escapeLayers).toHaveLength(1);
    await act(async () => useUiStore.getState().escapeLayers.at(-1)!());
    expect(under).toHaveBeenCalledTimes(1);
  } finally {
    pop();
  }
});

// Review round 1, M3: one piece of work the core counts but does not name is its count alone, with nothing to unfold.
it("draws one counted and unnamed piece of work as its count with nothing to unfold", async () => {
  const { element, root } = host();
  await act(async () => root.render(<TooltipProvider><ThreadAsks asks={[]} onGo={vi.fn()} onSet={vi.fn()} views={null} running={{ ...RUNNING, work: { sessions: 0, subagents: 1, background: 0, since: 600, items: [] } }} /></TooltipProvider>));
  const one = element.querySelector<HTMLElement>('[data-running-tray="one"]')!;
  expect(one.querySelector("[data-running-counts]")?.textContent).toBe("Subagents 1");
  expect(one.tagName).not.toBe("BUTTON");
  expect(one.querySelector("[data-tray-end]")?.getAttribute("data-tray-end")).toBe("empty");
});

// Operator 2026-12-26: a lone subagent's words alone read as a session's.
it("says that a lone running subagent is one, before what it was asked", async () => {
  const { element, root } = host();
  const asked = { id: "s1", kind: "subagent" as const, since: 600, subagent: { id: "s1", kind: "web-fetch", task: "Fetch Mac prices", started_unix_ms: 600 } };
  await act(async () => root.render(<TooltipProvider><ThreadAsks asks={[]} onGo={vi.fn()} onSet={vi.fn()} views={null} running={{ ...RUNNING, work: { sessions: 0, subagents: 1, background: 0, since: 600, items: [asked] } }} /></TooltipProvider>));
  expect(element.querySelector('[data-running-tray="one"] [data-tray-head-words]')?.textContent).toBe("Subagent · Fetch Mac prices");
});

it("offers 답하기 on a question the box answers, and none on one answered where it stands", async () => {
  const onAnswer = vi.fn();
  const { element, root } = host();
  const there: AskLine = { id: "missed-2-0", text: "세션이 물은 것", at_unix_ms: 2_000, answeredThere: true };
  const card: AskLine = { id: "missed-3-0", text: "승인 카드", at_unix_ms: 3_000, untilAnswered: true };
  await act(async () => root.render(<TooltipProvider><ThreadAsks asks={[ASK, there, card]} onGo={vi.fn()} onSet={vi.fn()} onAnswer={onAnswer} answering={ASK.id} views={null} running={null} /></TooltipProvider>));
  await act(async () => element.querySelector<HTMLElement>("[data-desk-thread-asks-head]")!.click());
  const buttons = Array.from(element.querySelectorAll<HTMLElement>("[data-desk-thread-ask-answer]"));
  expect(buttons.map((one) => one.dataset.deskThreadAskAnswer)).toEqual([ASK.id]);
  expect(element.querySelector(`[data-desk-thread-ask-row="${ASK.id}"]`)?.getAttribute("data-lit")).toBe("true");
  await act(async () => buttons[0]!.click());
  expect(onAnswer).toHaveBeenCalledWith(ASK);
});

// Operator, 2026-12-24, on a phone: beside its words, its time and its presses a question had a third of the width and was cut.
it("gives a question the phone's whole width under its presses, alone and unfolded, put away and gone alike, and leaves the desktop's one line", async () => {
  const [onAnswer, onSet, onGo] = [vi.fn(), vi.fn(), vi.fn()];
  const { element, root } = host();
  const next: AskLine = { id: "missed-2-0", text: "다음 버전으로 넘겨도 될까요?", at_unix_ms: 2_000 };
  const draw = (asks: AskLine[], tucked = false) => act(async () => root.render(<TooltipProvider><ThreadAsks tucked={tucked} asks={asks} onGo={onGo} onSet={onSet} onAnswer={onAnswer} gone={new Set([next.id])} views={null} running={null} /></TooltipProvider>));
  const q = (place: string) => element.querySelector<HTMLElement>(place)!;
  /** Whether the question stands on a floor of its own, under every press of its row. */
  const floors = (id: string) => {
    const row = q(`[data-desk-thread-ask-row="${id}"]`);
    const words = row.querySelector<HTMLElement>("[data-desk-thread-ask-words]")!;
    return [...row.querySelectorAll("button")].every((press) => !!(press.compareDocumentPosition(words) & Node.DOCUMENT_POSITION_FOLLOWING));
  };
  await draw([ASK]);
  expect([floors(ASK.id), q("[data-desk-thread-ask-words]").className.includes("line-clamp-3")]).toEqual([true, true]);
  await act(async () => q("[data-desk-thread-ask]").click());
  await act(async () => q("[data-desk-thread-ask-answer]").click());
  expect([onGo.mock.calls.length, onAnswer.mock.calls.length]).toEqual([1, 1]);

  await draw([ASK, next]);
  await act(async () => q("[data-desk-thread-asks-head]").click());
  // Unfolded, the head does not say the first question a second time.
  expect([floors(ASK.id), floors(next.id), q("[data-desk-thread-asks-head]").textContent]).toEqual([true, true, expect.not.stringContaining(ASK.text)]);
  expect([q(`[data-desk-thread-ask="${next.id}"]`), q(`[data-desk-thread-ask-gone="${next.id}"]`)]).toEqual([null, expect.any(HTMLElement)]);
  await act(async () => q(`[data-desk-thread-ask-dismiss="${ASK.id}"]`).click());
  expect(onSet).toHaveBeenCalledWith(ASK.id, "dismissed");
  expect([floors(ASK.id), q(`[data-desk-thread-ask-undo="${ASK.id}"]`)]).toEqual([true, expect.any(HTMLElement)]);

  await draw([next], true);
  expect(floors(next.id)).toBe(false);
});

// The tray while the phone's keyboard is up (mission-186 D2): one line of it stays, the question's words and `답하기` or, with nothing
// asked, the first of what there is, and a press on that line opens the tray and takes the cursor from no field.
it("is one line while it is folded on the phone, whatever it holds, and a press on that opens it", async () => {
  const [onUnfold, onGo, onAnswer, opened] = [vi.fn(), vi.fn(), vi.fn(), vi.fn()];
  const { element, root } = host();
  const fold = (folded: boolean) => ({ folded, onUnfold });
  const later: AskLine = { id: "missed-2-0", text: "다음 버전으로 넘겨도 될까요?", at_unix_ms: 2_000 };
  const draw = (asks: AskLine[], outputs: DeskOutput[], running: TrayRunning | null, folded = true) => act(async () => root.render(<TooltipProvider><ThreadAsks tucked={false} fold={fold(folded)} asks={asks} onGo={onGo} onAnswer={onAnswer} views={outputTrayViews(outputs, (one) => opened(one.id))} running={running} /></TooltipProvider>));
  /** The words a person reads: what is folded away is out of reach. */
  const reads = () => {
    const shown = element.cloneNode(true) as HTMLElement;
    for (const away of shown.querySelectorAll("[inert]")) away.remove();
    return shown.textContent;
  };
  const press = (place: string) => act(async () => [...element.querySelectorAll<HTMLElement>(place)].find((one) => !one.closest("[inert]"))!.click());
  const views = [output("a", false), output("b", false)];

  await draw([ASK], views, RUNNING);
  expect(reads()).toBe(`${ASK.text}Reply`);
  await press("[data-desk-thread-ask-answer]");
  expect([onAnswer.mock.calls.length, onUnfold.mock.calls.length]).toEqual([1, 0]);
  await press("[data-tray-unfold]");
  expect([onUnfold.mock.calls.length, onGo.mock.calls.length]).toEqual([1, 0]);
  await draw([ASK], views, RUNNING, false);
  for (const said of [ASK.text, "To look at 2", "Running"]) expect(reads()).toContain(said);

  // Several: the first of them and how many more, and the press opens their list with the tray.
  await draw([ASK, later], views, RUNNING);
  expect(reads()).toBe(`${ASK.text}+1 moreReply`);
  await press("[data-tray-unfold]");
  await draw([ASK, later], views, RUNNING, false);
  expect(reads()).toContain(later.text);

  // Nothing asked: the Views, then what runs; a line that is all there is acts as it does unfolded.
  await draw([], views, RUNNING);
  expect(reads()).toBe("To look at 2·a.md +1 more");
  await draw([], [output("a", false)], RUNNING);
  onUnfold.mockClear();
  await press("[data-tray-views-head]");
  expect([onUnfold.mock.calls.length, opened.mock.calls.length]).toEqual([1, 0]);
  await draw([], [output("a", false)], null);
  await press("[data-tray-views-head]");
  expect([onUnfold.mock.calls.length, opened.mock.calls]).toEqual([1, [["a"]]]);

  // The question the box answers stands over its words, so the line is the next thing there is, or none.
  const answers = (asks: AskLine[], outputs: DeskOutput[]) => act(async () => root.render(<TooltipProvider><ThreadAsks tucked={false} fold={fold(true)} asks={asks} answering={ASK.id} onGo={onGo} onAnswer={onAnswer} views={outputTrayViews(outputs, () => undefined)} running={null} /></TooltipProvider>));
  await answers([ASK, later], views);
  expect(reads()).toBe(`${later.text}Reply`);
  await answers([ASK], views);
  expect(reads()).toBe("To look at 2·a.md +1 more");
  await answers([ASK], []);
  expect(element.querySelector("[data-desk-thread-asks]")).toBeNull();
  await draw([], [output("a", false)], null);

  // A press leaves the cursor in the field under it, so the keyboard stays until what was pressed has opened.
  const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
  element.querySelector("[data-tray-views-head]")!.dispatchEvent(down);
  expect(down.defaultPrevented).toBe(true);
});
