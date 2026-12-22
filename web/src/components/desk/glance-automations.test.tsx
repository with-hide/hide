// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Automation } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import type { AutoChange } from "./auto-card";
import { AutomationThreadBand, AutomationThreadLine } from "./auto-card";
import { AutomationsTab, NextAutomationPart, type AutomationPresses } from "./glance-automations";

// round-3 (mission-169 S1-S4, S16, S17; operator 2026-12-20, option A): the 자동화 tab lists a bot's automations as rows in
// 할 말 있음, 켜짐 (the soonest first), 꺼짐 (with 켜기) and 끝남 (folded), a row opening into its card in place; an empty tab
// offers three examples a press puts into the bot's box; the card's 알림 menu holds the three values alone and its 끝 menu
// 계속, a day and 될 때까지; 개요's 다가오는 자동화 is the next three as the same rows.

const HOUR = 3_600_000;
const automation = (extra: Partial<Automation> = {}): Automation => ({
  id: "a1", name: "아침 정리", task: "어제 머지된 PR과 새 이슈 정리", schedule: { kind: "weekdays", time: "09:00" }, reads_as: { kind: "weekdays", time: "09:00" },
  next_run_at_unix_ms: null, agent: { kind: "claude" }, running: false, done: false, unseen: 0, records: [],
  bot: { id: "b1" }, ...extra,
}) as Automation;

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
async function render(node: React.ReactNode) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
}
const press = (target: Element) => act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
const click = (target: Element) => act(async () => { (target as HTMLElement).click(); });
/** A row's press: the button behind its content. */
const rowPress = (id: string) => document.querySelector<HTMLElement>(`[data-auto-row='${id}'] [data-auto-row-press]`)!;
const items = () => [...document.querySelectorAll<HTMLElement>("[role='menuitem'], [role='menuitemradio']")];

type Acted = (string | AutoChange)[][];
const presses = (acted: Acted = []): AutomationPresses => ({
  onAction: (id, action) => acted.push([id, action]),
  onChange: (id, change) => acted.push([id, change]),
  onEditTask: (id) => acted.push([id, "editTask"]),
  onCompose: (text) => acted.push(["compose", text]),
});

it("offers three examples on an empty tab, a press putting its words into the bot's box and sending nothing (S4)", async () => {
  const acted: Acted = [];
  await render(<AutomationsTab automations={[]} bot="Creator" zone="UTC" presses={presses(acted)} />);
  expect(document.querySelector("[data-auto-examples] h2")?.textContent).toBe("Nothing handed to Creator yet");
  const examples = [...document.querySelectorAll<HTMLElement>("[data-auto-example]")];
  expect(examples).toHaveLength(3);
  expect(document.querySelector("[data-desk-glance-automation-new]"), "the tab has no button of its own to make one").toBeNull();
  await click(examples[0]!);
  expect(acted).toEqual([["compose", "Every morning at 9, tell me if any questions are still unanswered"]]);
});

it("opens the thread of a row whose thread asks, where its question waits, and a row with nothing asked into its card (operator 2026-12-22)", async () => {
  const now = Date.now();
  const acted: Acted = [];
  const opened: number[] = [];
  const thread = (number: number, ask?: object) => ({ number, bot: "b1", state: "done", ...(ask ? { ask } : {}) }) as Automation["thread"];
  await render(
    <AutomationsTab bot="Creator" zone="UTC" presses={presses(acted)} onThread={(number) => opened.push(number)} automations={[
      automation({ id: "asks", name: "지표 모니터링", thread: thread(42, { item: 9, question: "남은 네 가지를 추천대로 처리할까요?", choices: [], at_ms: now }) }),
      automation({ id: "found", name: "인프런 질문 확인", thread: thread(170), outcomes: { last: { at_unix_ms: now - HOUR, outcome: "found", note: "답 안 한 4개" } } }),
    ]} />,
  );
  expect(document.querySelector("[data-auto-row='asks'] [data-auto-row-go]")?.textContent).toBe("#42 thread");
  expect(rowPress("asks").getAttribute("aria-expanded")).toBeNull();
  await click(rowPress("asks"));
  expect(opened).toEqual([42]);
  expect(document.querySelector("[data-auto-card='asks']")).toBeNull();
  // A row with something to read but no question still opens into its card.
  expect(document.querySelector("[data-auto-row='found'] [data-auto-row-go]")).toBeNull();
  await click(rowPress("found"));
  expect(opened).toEqual([42]);
  expect(rowPress("found").getAttribute("aria-expanded")).toBe("true");
});

it("lists the rows in 할 말 있음, 켜짐 the soonest first, 꺼짐 and folded 끝남, and a row opens into its card in place (S16 나)", async () => {
  const now = Date.now();
  const acted: Acted = [];
  const thread = (ask?: object) => ({ number: 170, bot: "b1", state: "done", ...(ask ? { ask } : {}) }) as Automation["thread"];
  await render(
    <AutomationsTab
      bot="Creator"
      zone="UTC"
      presses={presses(acted)}
      automations={[
        automation({ id: "found", name: "인프런 질문 확인", thread: thread(), outcomes: { last: { at_unix_ms: now - HOUR, outcome: "found", note: "답 안 한 4개" } }, next_run_at_unix_ms: now + HOUR }),
        automation({ id: "asks", name: "광고 예산 점검", thread: thread({ item: 9, question: "메타 광고 관리자 로그인이 풀렸어요", choices: ["다시 로그인했어"], at_ms: now }) }),
        automation({ id: "quiet", name: "유튜브 댓글", thread: thread(), outcomes: { last: { at_unix_ms: now, outcome: "nothing" }, quiet: 18, found_at_unix_ms: now - 48 * HOUR }, next_run_at_unix_ms: now + 3 * HOUR }),
        automation({ id: "off", name: "강의 새소식 초안", thread: thread(), paused: { reason: "operator", at_unix_ms: now } }),
        automation({ id: "new", name: "아침 정리", next_run_at_unix_ms: now + 30 * 60_000 }),
        automation({ id: "ended", name: "PR 4139 챙기기", thread: thread(), ended_at_unix_ms: now }),
      ]}
    />,
  );
  const group = (name: string) => [...document.querySelectorAll<HTMLElement>(`[data-auto-group='${name}'] [data-auto-row]`)].map((row) => row.dataset.autoRow);
  expect(group("say")).toEqual(["found", "asks"]);
  expect(group("on"), "the soonest first, whether it ran yet or not").toEqual(["new", "quiet"]);
  expect(group("off")).toEqual(["off"]);
  expect(group("ended"), "끝남 is folded").toEqual([]);
  const row = (id: string) => document.querySelector<HTMLElement>(`[data-auto-row='${id}']`)!;
  expect(row("asks").dataset.autoRowMark).toBe("ask");
  expect(row("found").dataset.autoRowMark, "a found last run is green, no unread count").toBe("read");
  expect(row("off").dataset.autoRowMark).toBe("off");
  expect(row("quiet").querySelector("[data-auto-row-line]")?.textContent).toMatch(/^Weekdays 09:00 · Quiet 18 times/);
  expect(row("new").querySelector("[data-auto-row-next]")?.textContent).toMatch(/^In (30|31) minutes · \d\d:\d\d$/);
  expect(row("off").querySelector("[data-auto-row-next]"), "one that is off says no next time").toBeNull();
  expect(row("quiet").querySelector("[data-auto-row-on]"), "only one that is off offers 켜기").toBeNull();
  await click(row("off").querySelector("[data-auto-row-on]")!);
  expect(acted).toEqual([["off", "resume"]]);
  expect(document.querySelector("[data-auto-card='off']"), "켜기 does not open the card").toBeNull();
  await click(document.querySelector("[data-auto-group-more='ended']")!);
  expect(group("ended")).toEqual(["ended"]);
  await click(rowPress("new"));
  expect(document.querySelector("[data-auto-card='new']")?.getAttribute("data-auto-card-look")).toBe("full");
  await click(rowPress("quiet"));
  expect(document.querySelector("[data-auto-card='new']"), "one card is open at a time").toBeNull();
  expect(document.querySelector("[data-auto-card='quiet']")).not.toBeNull();
});

it("changes 알림 among its three values and 끝 to 계속, a day or a condition in place (S3)", async () => {
  const acted: Acted = [];
  await render(<AutomationsTab automations={[automation({ next_run_at_unix_ms: Date.now() + HOUR })]} bot="Creator" zone="UTC" presses={presses(acted)} />);
  await click(rowPress("a1"));
  const card = document.querySelector<HTMLElement>("[data-auto-card='a1']")!;
  expect(card.querySelector("[data-auto-card-notify]")?.textContent).toBe("Tell me when there is something");
  expect(card.querySelector("[data-auto-card-end]")?.textContent).toBe("Until turned off");
  // An automation that names no way of checking (a call, or one an older Mac made) has no 확인 line at all.
  expect(card.querySelector("[data-auto-card-check]")).toBeNull();
  await press(card.querySelector("[data-auto-card-notify-menu]")!);
  expect(items().map((item) => item.dataset.autoCardNotifyItem)).toEqual(["found", "collect", "call"]);
  expect(items().find((item) => item.getAttribute("aria-checked") === "true")?.dataset.autoCardNotifyItem).toBe("found");
  await click(items().find((item) => item.dataset.autoCardNotifyItem === "collect")!);
  await press(card.querySelector("[data-auto-card-end-menu]")!);
  expect(items().map((item) => item.dataset.autoCardEndItem)).toEqual(["keep", "date", "done"]);
  // 조건이면… asks for the condition in the line itself (operator 2026-12-20): Enter while an input method composes saves nothing.
  await click(items().find((item) => item.dataset.autoCardEndItem === "done")!);
  const words = document.querySelector<HTMLInputElement>("[data-auto-card-end-words]")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(words, "  200 students  ");
    words.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => { words.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, isComposing: true })); });
  expect(acted, "an Enter that ends a composition is not a save").toEqual([["a1", { notify: "collect" }]]);
  await act(async () => { words.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  expect(document.querySelector("[data-auto-card-end-condition]"), "a save closes the field").toBeNull();
  await press(card.querySelector("[data-auto-card-end-menu]")!);
  await click(items().find((item) => item.dataset.autoCardEndItem === "date")!);
  const day = document.querySelector<HTMLInputElement>("[data-auto-card-end-day]")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(day, "2026-12-31");
    day.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await click(document.querySelector("[data-auto-card-end-save]")!);
  expect(acted).toEqual([
    ["a1", { notify: "collect" }],
    ["a1", { until: { done: "200 students" } }],
    ["a1", { until: { date: "2026-12-31" } }],
  ]);
});

// Decision 26: a registered card's 고치기 opens the edit window with its task focused; where the screen has no form (the
// phone) it puts the change into the conversation's box as before.
it("opens the edit window from 할 일's 고치기, and words in the box where the screen has no form", async () => {
  const acted: Acted = [];
  await render(<AutomationsTab automations={[automation({ next_run_at_unix_ms: Date.now() + HOUR })]} bot="Creator" zone="UTC" presses={presses(acted)} />);
  await click(rowPress("a1"));
  await click(document.querySelector("[data-auto-card-edit-task]")!);
  expect(acted).toEqual([["a1", "editTask"]]);
  document.body.innerHTML = "";
  const phone: Acted = [];
  await render(<AutomationsTab automations={[automation({ next_run_at_unix_ms: Date.now() + HOUR })]} bot="Creator" zone="UTC" presses={{ ...presses(phone), onEditTask: null }} />);
  await click(rowPress("a1"));
  await click(document.querySelector("[data-auto-card-edit-task]")!);
  expect(phone).toEqual([["compose", "Change the task of 아침 정리: 어제 머지된 PR과 새 이슈 정리"]]);
});

it("runs, pauses and edits from the card, and deletes only once confirmed", async () => {
  const acted: Acted = [];
  await render(<AutomationsTab automations={[automation({ next_run_at_unix_ms: Date.now() + HOUR, thread: { number: 3, bot: "b1", state: "done" } })]} bot="Creator" zone="UTC" presses={presses(acted)} />);
  await click(rowPress("a1"));
  await click(document.querySelector("[data-auto-card-switch]")!);
  await click(document.querySelector("[data-auto-card-try]")!);
  await press(document.querySelector("[data-auto-card-more]")!);
  expect(items().map((item) => item.textContent)).toEqual(["Edit", "Delete"]);
  await click(items().find((item) => item.textContent === "Delete")!);
  expect(acted).toEqual([["a1", "pause"], ["a1", "run"]]);
  await click(document.querySelector("[data-automation-remove-yes]")!);
  expect(acted.at(-1)).toEqual(["a1", "remove"]);
});

it("lists the next three that run on their own in 개요's 다가오는 자동화, each opening its card, else `＋ 새 자동화` and its form (S17)", async () => {
  const now = Date.now();
  const onAll = vi.fn();
  const made = vi.fn((close: () => void) => <button type="button" onClick={close} data-test-form="true">form</button>);
  await render(<NextAutomationPart automations={[automation({ id: "later", next_run_at_unix_ms: now + 5 * HOUR }), automation({ id: "paused", next_run_at_unix_ms: now + 1, paused: { reason: "operator", at_unix_ms: 0 } }), automation({ id: "soon", next_run_at_unix_ms: now + HOUR }), automation({ id: "next", next_run_at_unix_ms: now + 2 * HOUR }), automation({ id: "last", next_run_at_unix_ms: now + 9 * HOUR })]} zone="UTC" presses={presses()} onAll={onAll} newForm={made} />);
  expect([...document.querySelectorAll<HTMLElement>("[data-desk-glance-upcoming] [data-auto-row]")].map((one) => one.dataset.autoRow), "the soonest three, none that is off").toEqual(["soon", "next", "later"]);
  expect(document.querySelector("[data-auto-card]"), "rows, not a card, until one is pressed").toBeNull();
  await click(rowPress("next"));
  expect(document.querySelector("[data-auto-card='next']")?.getAttribute("data-auto-card-look")).toBe("full");
  await click(document.querySelector("[data-desk-glance-automations-all]")!);
  expect(onAll).toHaveBeenCalledTimes(1);
  document.body.innerHTML = "";
  await render(<NextAutomationPart automations={[automation({ paused: { reason: "operator", at_unix_ms: 0 } })]} zone="UTC" presses={presses()} onAll={onAll} newForm={made} />);
  await click(document.querySelector("[data-desk-glance-automation-new]")!);
  expect(document.querySelector("[data-desk-glance-automation-dialog] [data-test-form]")).not.toBeNull();
});

// The operator's 자동화 ⇄ 스레드 mockup (9, 10): one automation is one thread, so each opens the other in one press.
it("draws the automation's line to its thread and its thread's band to it, each opening the other", async () => {
  const opened: string[] = [];
  await render(<AutomationThreadLine kind="repeat" thread={12} row={{ replies: 5, last_at_unix_ms: Date.now() - 60_000 }} zone="UTC" onOpen={() => opened.push("thread")} />);
  const line = document.querySelector<HTMLElement>("[data-auto-thread-line='12']")!;
  expect(line.textContent).toMatch(/^This automation's thread #12 · 5 replies · .+Open thread$/);
  await click(line);
  document.body.innerHTML = "";
  await render(<AutomationThreadLine kind="repeat" thread={12} row={null} zone="UTC" onOpen={() => undefined} />);
  expect(document.querySelector("[data-auto-thread-line='12']")?.textContent, "no replies or time the window does not hold").toBe("This automation's thread #12Open thread");
  document.body.innerHTML = "";
  await render(<AutomationThreadBand automation={automation({ schedule: { kind: "every_hours", hours: 1, time: "09:00" }, reads_as: { kind: "every_hours", hours: 1, time: "09:00" }, paused: { reason: "operator", at_unix_ms: 0 }, thread: { number: 12, bot: "b1", state: "done" } })} zone="UTC" onOpen={() => opened.push("automation")} />);
  const band = document.querySelector<HTMLElement>("[data-auto-thread-band='a1']")!;
  expect(band.textContent).toMatch(/^Automation · .+ · Tell me when there is something · PausedOpen automation$/);
  await click(band);
  expect(opened).toEqual(["thread", "automation"]);
});
