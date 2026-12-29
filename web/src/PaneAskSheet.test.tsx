// @vitest-environment jsdom
// The sheet a pane's questions are answered on (docs/ui-behavior/pane-asks.md): each test is a line of its button and
// focus table, read from what the operator sees, where the keyboard is and the event the core receives.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { configureAttachments } from "./attachments";
import { TooltipProvider } from "./components/ui/tooltip";
import { sessionAnswers } from "./deskQuote";
import { initializeInterfaceI18n } from "./i18n/instance";
import { PaneAskMark } from "./PaneAskRow";
import { PaneHeaderBand } from "./PaneHeaderBand";
import { loseThreadInputConnection, receiveThreadInputResult } from "./sessionDraftSends";
import type { AgentRow, PaneBand, PaneHeader, SnapshotRest } from "./snapshot";
import { localDeviceId } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import type { DispatchFn } from "./ws";
import { legacyAgentRow } from "../test/legacyAgentRow";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
let unmount: (() => Promise<void>) | null = null;
afterEach(async () => {
  await unmount?.();
  unmount = null;
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

type Ask = NonNullable<AgentRow["open_asks"]>["items"][number];
const PAY: Ask = { id: "pay", text: "Toss or KakaoPay first?", at_unix_ms: 1_000, quote: "Which one first?" };
const PICTURE: Ask = { id: "picture", text: "Fill in placeholder pictures?", at_unix_ms: 1_000 };
const PUBLISH: Ask = { id: "publish", text: "Publish the first screen?", at_unix_ms: 2_000, operator_only: true };
const QUESTION: PaneBand = { kind: "answer", reason: PAY.text, since_unix_ms: 1_000, action: null, more: 0, subject: { cause: "open_ask", id: "pay", line: PAY.text } } as PaneBand;
const LOGIN = { kind: "answer", reason: "Toss shop admin", since_unix_ms: 1_000, action: null, more: 0, subject: { cause: "human_turn", id: "login", kind: "auth", place: "Toss shop admin", line: "Toss shop admin" } } as unknown as PaneBand;
/** An agent whose pane can turn to its conversation. */
const TALKS = { thread_capability: "ready", thread_identity: "s1" } as Partial<AgentRow>;
const APPROVAL = { kind: "approval", reason: "Run npm install", since_unix_ms: 1_000, action: null, more: 0 } as PaneBand;

type Waits = NonNullable<NonNullable<AgentRow["open_asks"]>["waiting"]>[number];
/** `Toss first` for the first question, waiting in the pane's line as the sheet left it. */
const waits = (more: Partial<Waits>): Waits => ({ line: 7, session_id: "s1", text: sessionAnswers([{ question: PAY.text, words: "Toss first" }], "Answered"), paused: false, ...more });

/** The pane `solo` over a terminal that holds the keyboard, and what the core receives. */
async function pane(asks: Ask[], { band = QUESTION, mode = "one_line", row = {}, progress = "Wiring the payment screen" }: { band?: PaneBand | null; mode?: string; row?: Partial<AgentRow>; /** What a working turn says beyond its request. */ progress?: string | null } = {}) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = () => {};
  initializeInterfaceI18n("en");
  const events: Parameters<DispatchFn>[0][] = [];
  const dispatch: DispatchFn = (event) => { events.push(event); return true; };
  configureAttachments({ dispatch, sendBinary: () => true } as unknown as Parameters<typeof configureAttachments>[0]);
  const actions = createActions(dispatch);
  const terminal = document.createElement("textarea");
  const container = document.createElement("div");
  document.body.append(terminal, container);
  const root = createRoot(container);
  let session: string | null = "s1";
  const draw = async (next: { /** The session the pane runs now, null once it closed. */ session?: string | null; asks?: Ask[]; band?: PaneBand | null; waiting?: NonNullable<AgentRow["open_asks"]>["waiting"]; answer?: { ask: string; text: string | null; quote?: string; phase?: "failed" | "ready" } }) => {
    if (next.asks) asks = next.asks;
    if (next.band !== undefined) band = next.band;
    if (next.session !== undefined) session = next.session;
    const header = { working: band === null, notice: null, band, request: { text: "Build the shop", images: 0 }, progress: band ? null : progress } as PaneHeader;
    const read = next.answer ? { pane_id: "solo", offset: null, ask: next.answer.ask, phase: next.answer.phase ?? "ready", text: next.answer.text, quote: next.answer.quote } : useShellStore.getState().rest?.turn_answer;
    const rest = { status: { pane_focus_request: null }, terminal: { headers: { solo: header } }, ui_state: { pane_turn_row_mode: mode }, turn_answer: read } as unknown as SnapshotRest;
    const agent = legacyAgentRow({ id: "solo", pane_id: "solo", identity_label: "Shop", agent_kind: "claude", device_id: localDeviceId(rest), session_id: session ?? undefined, ...row });
    agent.open_asks = session !== null && (asks.length || next.waiting) ? { session: { device_id: "local", agent: "claude", session_id: session }, items: asks, ...(next.waiting ? { waiting: next.waiting } : {}) } : undefined;
    await act(async () => {
      useShellStore.setState({ agents: [agent], rest, connection: "live" });
      root.render(<TooltipProvider><header><PaneAskMark paneId="solo" header={header} actions={actions} /></header><PaneHeaderBand paneId="solo" header={header} actions={actions} /></TooltipProvider>);
    });
  };
  unmount = () => act(async () => root.unmount());
  await draw({});
  terminal.focus();

  const sheet = () => document.querySelector<HTMLElement>("[data-pane-ask-sheet=solo]");
  const find = <E extends HTMLElement = HTMLButtonElement>(selector: string) => sheet()?.querySelector<E>(selector) ?? null;
  const line = (id: string) => find<HTMLElement>(`[data-pane-ask-line=${id}]`);
  const field = () => find<HTMLInputElement>("[data-pane-answer-field]")!;
  const click = (target: HTMLElement | null) => act(async () => { if (!target) throw new Error("nothing to press"); target.click(); });
  const type = (words: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field(), words);
    field().dispatchEvent(new Event("input", { bubbles: true }));
  });
  /** A key where the keyboard is; Enter presses a button as a browser does. */
  const key = (name: string, init: KeyboardEventInit = {}) => act(async () => {
    const at = document.activeElement as HTMLElement;
    const went = at.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...init }));
    if (went && name === "Enter" && at instanceof HTMLButtonElement) at.click();
  });
  const payloads = (kind: string) => events.filter((event) => event.kind === kind).map((event) => event.payload as Record<string, unknown>);
  const sent = () => payloads("session_asks_answer");
  const settle = (state: "sent" | "queued" | "refused", reason: string | null = null) => act(async () => receiveThreadInputResult({ request_id: sent().at(-1)!.request_id as string, state, reason } as Parameters<typeof receiveThreadInputResult>[0]));
  /** The core's answer to the newest `취소`. */
  const takenBack = (state: "taken_back" | "refused" = "taken_back") => act(async () => receiveThreadInputResult({ request_id: payloads("session_asks_take_back").at(-1)!.request_id as string, state, reason: state === "refused" ? "in_flight" : null } as Parameters<typeof receiveThreadInputResult>[0]));
  return {
    takenBack, actions, container, terminal, draw, sheet, find, line, field, click, type, key, payloads, sent, settle,
    open: () => click(container.querySelector("[data-pane-ask-open=solo]")),
    current: () => find<HTMLElement>("[data-pane-ask-current]")?.dataset.paneAskLine ?? null,
    words: (id: string) => line(id)?.querySelector("[data-pane-answer-words]")?.textContent ?? null,
    send: () => find("[data-pane-answer-send]")!,
    note: () => find<HTMLElement>("[data-pane-answer-note]")?.dataset.paneAnswerNote ?? null,
  };
}

it("opens from the row's Reply with the keyboard in the first question's field (1)", async () => {
  const at = await pane([PAY, PICTURE, PUBLISH]);
  expect(at.container.querySelector("[data-pane-ask-answer]")?.textContent).toBe("Reply");
  await at.open();
  expect(at.current()).toBe("pay");
  expect(document.activeElement).toBe(at.field());
  expect([at.send().textContent, at.send().disabled]).toEqual(["Send", true]);
});

it("takes an Enter as the answer and goes to the next, sending nothing (2, 4)", async () => {
  const at = await pane([PAY, PICTURE, PUBLISH]);
  await at.open();
  await at.key("Enter");
  expect(at.current(), "an empty field answers nothing").toBe("pay");
  await at.type("Toss first");
  await at.key("Enter");
  expect([at.words("pay"), at.current()]).toEqual(["Toss first", "picture"]);
  expect(document.activeElement).toBe(at.field());
  expect(at.field().value).toBe("");
  expect([at.send().textContent, at.find("[data-pane-answer-left]")?.textContent]).toEqual(["Send 1", "2 left"]);
  expect(at.sent()).toEqual([]);
});

it("sends the one question's answer on Enter, once, and never on the Enter that ends a composition (3)", async () => {
  const at = await pane([PAY]);
  await at.open();
  await at.key("Enter");
  await at.type("토스");
  await at.key("Enter", { isComposing: true });
  await at.key("Enter", { keyCode: 229 });
  await at.key("Enter", { repeat: true });
  expect([document.activeElement, at.sent()]).toEqual([at.field(), []]);
  await at.key("Enter");
  expect(at.sent()).toHaveLength(1);
  await at.key("Enter", { repeat: true });
  await at.key("Enter");
  expect(at.sent(), "on its way, it goes once").toHaveLength(1);
});

it("puts the keyboard on Send with the last of several answers, and the same press held down sends nothing", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  await at.type("Toss first");
  await at.key("Enter");
  await at.type("Yes");
  await at.key("Enter");
  expect(document.activeElement).toBe(at.send());
  await at.key("Enter", { repeat: true });
  expect(at.sent()).toEqual([]);
  await at.key("Enter");
  expect(at.sent()).toHaveLength(1);
});

it("leaves a question to the agent in words, except one only a person can settle (5)", async () => {
  const at = await pane([PAY, PUBLISH]);
  await at.open();
  await at.click(at.find("[data-pane-answer-leave]"));
  expect([at.words("pay"), at.current()]).toEqual(["Please decide this yourself", "publish"]);
  expect(at.find("[data-pane-answer-leave]")).toBeNull();
});

it("opens an answered question again with its words (6)", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  await at.type("Toss first");
  await at.key("Enter");
  await at.type("Yes");
  await at.click(at.line("pay")!.querySelector<HTMLButtonElement>("[data-pane-answer-mend]"));
  expect([at.current(), at.field().value]).toEqual(["pay", "Toss first"]);
  expect(document.activeElement).toBe(at.field());
  expect(at.words("picture"), "what was being written stands as that question's answer").toBe("Yes");
});

it("says why it was asked, whole on a press, and keeps the words being written (7)", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  expect(at.payloads("ask_context_read")).toEqual([{ pane_id: "solo", id: "pay" }]);
  await at.draw({ answer: { ask: "pay", text: "I read both documents.\n\nToss takes a day. **Which one first?**\n\nI would pick Toss." } });
  const why = () => at.find<HTMLElement>("[data-pane-ask-why]")!;
  expect(at.find("[data-pane-ask-why-words]")?.textContent).toBe("Toss takes a day. Which one first?");
  expect(why().querySelector("mark")?.textContent).toBe("Which one first?");
  expect(why().textContent).not.toContain("I would pick Toss");
  await at.type("Toss");
  await at.click(at.find("[data-pane-ask-whole]"));
  expect(why().textContent).toContain("I read both documents.");
  expect(why().textContent).toContain("I would pick Toss.");
  expect(at.field().value).toBe("Toss");
  // Another window's read takes the shared place; what this sheet read stays.
  await at.draw({ answer: { ask: "picture", text: "Nine of 24 have pictures." } });
  expect(at.find("[data-pane-ask-why-words]")?.textContent).toBe("Toss takes a day. Which one first?");
});

it("takes an answer without the why when it cannot be read (8)", async () => {
  const at = await pane([PAY]);
  await at.open();
  await at.draw({ answer: { ask: "pay", text: null, phase: "failed" } });
  expect(at.find("[data-pane-ask-why]")).toBeNull();
  await at.type("Toss");
  await at.click(at.send());
  expect(at.sent()).toHaveLength(1);
});

it("goes to where it was asked in the conversation, and the words are there on the way back (9)", async () => {
  const at = await pane([PAY, PICTURE], { row: TALKS });
  await at.open();
  await at.type("Toss");
  await at.click(at.find("[data-pane-ask-talk]"));
  expect(at.sheet()).toBeNull();
  expect([useUiStore.getState().paneConversation?.paneId, useUiStore.getState().askSought]).toEqual(["solo", { paneId: "solo", id: "pay" }]);
  await at.open();
  expect([at.current(), at.field().value]).toEqual(["pay", "Toss"]);
});

it("leaves a question put away out of the send and brings its answer back with it (10)", async () => {
  const at = await pane([PAY, PICTURE, PUBLISH]);
  await at.open();
  await at.type("Toss first");
  await at.key("Enter");
  await at.click(at.line("pay")!.querySelector<HTMLButtonElement>("[data-pane-answer-mend]"));
  await at.click(at.line("pay")!.querySelector<HTMLButtonElement>("[data-pane-ask-away]"));
  expect([at.line("pay")!.dataset.away, at.current(), at.send().disabled]).toEqual(["true", "picture", true]);
  expect(document.activeElement).toBe(at.field());
  await at.click(at.line("pay")!.querySelector<HTMLButtonElement>("[data-pane-ask-undo]"));
  expect([at.words("pay"), at.send().textContent]).toEqual(["Toss first", "Send 1"]);
});

it.each([
  ["Collapse", (at: Awaited<ReturnType<typeof pane>>) => at.click(at.find("[data-pane-ask-fold]"))],
  ["Escape", (at: Awaited<ReturnType<typeof pane>>) => at.key("Escape")],
  ["a press outside", (at: Awaited<ReturnType<typeof pane>>) => act(async () => {
    at.terminal.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true }));
    at.terminal.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    at.terminal.click();
  })],
])("folds on %s, gives the keyboard back to the terminal and keeps what was written (11)", async (_, fold) => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  // A press outside is listened for a task after the sheet opened.
  await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
  await at.type("Toss first");
  await at.key("Enter");
  await at.type("Yes, but");
  await fold(at);
  expect(at.sheet()).toBeNull();
  expect(document.activeElement).toBe(at.terminal);
  await at.open();
  expect([at.words("pay"), at.current(), at.field().value]).toEqual(["Toss first", "picture", "Yes, but"]);
});

it("sends every answer as one message, once, and closes when the pane took it (12, 17, 19)", async () => {
  const at = await pane([PAY, PICTURE, PUBLISH]);
  await at.open();
  await at.type("Toss first");
  await at.key("Enter");
  await at.click(at.find("[data-pane-answer-leave]"));
  await at.click(at.send());
  await at.click(at.send());
  expect(at.sent()).toEqual([{
    pane_id: "solo", session_id: "s1", request_id: expect.any(String),
    text: "> [Replied to a question] Toss or KakaoPay first?\n\nToss first\n\n> [Replied to a question] Fill in placeholder pictures?\n\nPlease decide this yourself",
  }]);
  expect(at.sheet(), "it stands until the pane answers").not.toBeNull();
  await at.settle("sent");
  await at.draw({ asks: [PUBLISH], band: null });
  expect(at.sheet()).toBeNull();
  expect(document.activeElement).toBe(at.terminal);
  expect(at.container.querySelector("[data-pane-open-asks]")?.textContent).toBe("· To check 1");
  await at.click(at.container.querySelector("[data-pane-open-asks]"));
  expect([at.current(), at.field().value], "answered from the working turn's row too").toEqual(["publish", ""]);
});

it("shows answers sent at work as waiting, and gives them back on Cancel (13, 14)", async () => {
  const at = await pane([PAY, PICTURE], { band: null });
  await at.click(at.container.querySelector("[data-pane-open-asks]"));
  expect(document.activeElement).toBe(at.field());
  await at.type("Toss first");
  await at.key("Enter");
  await at.type("Yes");
  await at.key("Enter");
  await at.key("Enter");
  const text = at.sent()[0]!.text as string;
  await at.settle("queued");
  await at.draw({ waiting: [{ line: 7, session_id: "s1", text, paused: false }] });
  const chip = () => at.container.querySelector<HTMLElement>("[data-pane-answers-waiting]");
  expect([at.sheet(), chip()?.textContent, at.container.querySelector("[data-pane-open-asks]")]).toEqual([null, "Answers waiting: 2Cancel", null]);
  await at.click(chip()!.querySelector("[data-pane-answers-cancel]"));
  expect(at.payloads("session_asks_take_back")).toEqual([{ pane_id: "solo", request_id: expect.any(String), ids: [7] }]);
  await at.draw({});
  await at.takenBack();
  expect(chip()).toBeNull();
  expect([at.words("pay"), at.words("picture")], "the sheet is open again with them").toEqual(["Toss first", "Yes"]);
});

it("ends a turn that says nothing but its request with the questions left and the answers waiting, after no arrow (13)", async () => {
  const at = await pane([PAY, PICTURE], { band: null, progress: null });
  await at.draw({ waiting: [waits({})] });
  expect(at.container.querySelector("[data-pane-header-band]")?.textContent).toBe("Build the shop· To check 1Answers waiting: 1Cancel");
});

it.each([
  ["an approval", APPROVAL],
  ["another question", { ...QUESTION, reason: PICTURE.text, subject: { cause: "open_ask", id: "picture", line: PICTURE.text } } as PaneBand],
])("keeps the waiting answers and their Cancel in sight over %s, on the row and on the sheet (13, 14)", async (_, band) => {
  const at = await pane([PAY, PICTURE], { band });
  await at.draw({ waiting: [waits({})] });
  const chip = () => at.container.querySelector("[data-pane-header-band] [data-pane-answers-waiting]");
  expect(chip()?.textContent).toBe("Answers waiting: 1Cancel");
  if (band !== APPROVAL) {
    await at.open();
    expect(at.line("waiting")?.textContent).toBe("Toss or KakaoPay first?Toss firstAnswers waiting: 1Cancel");
    await at.key("Escape");
  }
  await at.click(chip()!.querySelector("[data-pane-answers-cancel]"));
  await at.draw({});
  await at.takenBack();
  expect(at.words("pay") ?? at.field().value).toBe("Toss first");
});

it.each([
  ["on its way", { typing: true }, "Sending answers: 1"],
  ["maybe sent", { paused: true, failure: "uncertain" }, "Answers that may have been sent: 1Go to terminalCancel"],
  ["settled elsewhere", { paused: true, failure: "asks_settled" }, "Not sent: one of these was already answeredCancel"],
  ["stopped", { paused: true, resumes: true }, "Answers on hold: 1Resume sendingCancel"],
  ["stopped with a message beside it", { paused: true }, "Answers on hold: 1See in conversationCancel"],
  ["stopped at words", { paused: true, resumes: true, over_words: true }, "Not sent: the terminal holds words you were writingResume sendingGo to terminalCancel"],
  ["stopped at words with a message beside it", { paused: true, over_words: true }, "Not sent: the terminal holds words you were writingGo to terminalCancel"],
  ["written in the conversation", { session_id: undefined }, "Answers waiting: 1"],
] as [string, Partial<Waits>, string][])("offers for a waiting line %s only what can still be done with it (14)", async (_, how, words) => {
  const at = await pane([PAY, PICTURE], { band: null, row: TALKS });
  await at.draw({ waiting: [waits(how)] });
  expect(at.container.querySelector("[data-pane-answers-waiting]")?.textContent).toBe(words);
});

it("leads from a stopped line that holds more than answers to where all of it stands, and never sends it on (14)", async () => {
  const at = await pane([PAY, PICTURE], { band: null, row: TALKS });
  await at.draw({ waiting: [waits({ paused: true })] });
  await at.click(at.container.querySelector("[data-pane-answers-talk]"));
  expect([useUiStore.getState().paneConversation?.paneId, at.payloads("input_queue_resume")]).toEqual(["solo", []]);
  await unmount?.();
  useUiStore.setState({ paneConversation: null });
  const mute = await pane([PAY, PICTURE], { band: null });
  await mute.draw({ waiting: [waits({ paused: true })] });
  expect(mute.container.querySelector("[data-pane-answers-waiting]")?.textContent, "an agent with no conversation here").toBe("Answers on hold: 1Go to terminalCancel");
});

it.each([
  ["the core refused", async (at: Awaited<ReturnType<typeof pane>>) => { await at.click(at.container.querySelector("[data-pane-answers-cancel]")); await at.takenBack("refused"); }],
  ["never left this window", async (at: Awaited<ReturnType<typeof pane>>) => { await act(async () => useShellStore.setState({ connection: "reconnecting" })); await at.click(at.container.querySelector("[data-pane-answers-cancel]")); await act(async () => useShellStore.setState({ connection: "live" })); }],
])("opens no sheet for a Cancel %s when another pane's is granted (14)", async (_, press) => {
  const at = await pane([PAY, PICTURE], { band: null });
  await at.draw({ waiting: [waits({})] });
  await press(at);
  await act(async () => { at.actions.takeBackPaneAnswers("other", [{ line: 9, own: true, session: "s2", paused: false, answers: [{ question: "Which name?", words: "Shop" }] }]); });
  await at.takenBack();
  expect([useUiStore.getState().answersTakenBack.pending, at.sheet()]).toEqual([[], null]);
});

it("says the last question was answered elsewhere before the sheet goes, and not over the next one (18, 23)", async () => {
  const at = await pane([PAY]);
  await at.open();
  await at.type("Toss first");
  await at.click(at.send());
  await at.draw({ asks: [], band: null });
  await at.settle("refused", "asks_settled");
  expect(at.note()).toBe("asks_settled");
  await at.click(at.find("[data-pane-ask-fold]"));
  expect(at.sheet()).toBeNull();
  await at.draw({ asks: [PUBLISH], band: { ...QUESTION, reason: PUBLISH.text, subject: { cause: "open_ask", id: "publish", line: PUBLISH.text } } as PaneBand });
  await at.open();
  expect([at.current(), at.note()]).toEqual(["publish", null]);
});

it("holds answers taken back from a send nobody saw land until the terminal was looked at (14, 18)", async () => {
  const at = await pane([PAY, PICTURE], { band: null });
  await at.draw({ waiting: [waits({ paused: true, failure: "uncertain" })] });
  await at.click(at.container.querySelector("[data-pane-answers-cancel]"));
  await at.draw({});
  await at.takenBack();
  await at.click(at.send());
  expect([at.words("pay"), at.note(), at.sent()]).toEqual(["Toss first", "uncertain", []]);
});

it("sends the words still in the open field with the rest, a letter being composed once (12)", async () => {
  const at = await pane([PAY, PICTURE, PUBLISH]);
  await at.open();
  await at.type("토스 먼저요");
  await at.key("Enter");
  expect(at.send().textContent).toBe("Send 1");
  await at.type("   ");
  expect(at.send().textContent, "a blank field is no answer").toBe("Send 1");
  const field = at.field();
  await act(async () => { field.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true })); });
  await at.type("네 그렇게 해 주세");
  expect([at.send().textContent, at.find("[data-pane-answer-left]")?.textContent]).toEqual(["Send 2", "1 left"]);
  // The input method gives its last letter as the field lets go.
  field.addEventListener("blur", () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "네 그렇게 해 주세요");
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));
  }, { once: true });
  await at.click(at.send());
  expect(at.sent().map((one) => one.text)).toEqual(["> [Replied to a question] Toss or KakaoPay first?\n\n토스 먼저요\n\n> [Replied to a question] Fill in placeholder pictures?\n\n네 그렇게 해 주세요"]);
  await at.settle("refused", "terminal_holds");
  expect([at.words("pay"), at.current(), at.field().value]).toEqual(["토스 먼저요", "picture", "네 그렇게 해 주세요"]);
});

it("takes no words while a send is on its way, which its answer would take along (19)", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  await at.type("Toss first");
  await at.click(at.send());
  await at.type("Toss first, and");
  expect(at.field().value).toBe("Toss first");
  await at.settle("refused", "asleep");
  await at.type("Toss first, and");
  expect(at.field().value).toBe("Toss first, and");
});

it("brings back the words `You decide` took the place of (5, 6)", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  await at.type("Toss, since most pay with it");
  await at.click(at.find("[data-pane-answer-leave]"));
  expect(at.words("pay")).toBe("Please decide this yourself");
  await at.click(at.line("pay")!.querySelector<HTMLButtonElement>("[data-pane-answer-mend]"));
  expect(at.field().value).toBe("Toss, since most pay with it");
  await at.draw({ asks: [PAY] });
  await at.click(at.find("[data-pane-answer-leave]"));
  expect(at.field().value).toBe("Please decide this yourself");
  await at.click(at.find("[data-pane-answer-leave]"));
  expect(at.field().value, "one question alone undoes it in place").toBe("Toss, since most pay with it");
});

it("keeps the words of a question listed again, and starts one answered and asked anew in the same words empty (20, 23)", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  await at.type("Toss first");
  const again = { ...PAY, id: "pay-2", first_id: "pay" };
  await at.draw({ asks: [again, PICTURE], band: { ...QUESTION, subject: { cause: "open_ask", id: "pay-2", line: PAY.text } } as PaneBand });
  if (!at.sheet()) await at.open();
  expect([at.current(), at.field().value]).toEqual(["pay-2", "Toss first"]);
  await at.draw({ asks: [{ ...PAY, id: "pay-3" }, PICTURE] });
  expect(at.line("pay-3")?.textContent).not.toContain("Toss first");
  expect(at.send().disabled).toBe(true);
});

it("gives nothing back for a Cancel the core refused, the words being on their way (14)", async () => {
  const at = await pane([PAY, PICTURE], { band: null });
  await at.draw({ waiting: [waits({})] });
  await at.click(at.container.querySelector("[data-pane-answers-cancel]"));
  await at.takenBack("refused");
  await at.draw({ asks: [PICTURE] });
  expect([at.sheet(), useUiStore.getState().paneAnswers]).toEqual([null, []]);
});

it("holds the words of a Cancel whose answer the connection took until the terminal was looked at (14, 18)", async () => {
  const at = await pane([PAY, PICTURE], { band: null });
  await at.draw({ waiting: [waits({})] });
  await at.click(at.container.querySelector("[data-pane-answers-cancel]"));
  await act(async () => loseThreadInputConnection());
  await at.draw({});
  expect([at.words("pay"), at.note()]).toEqual(["Toss first", "uncertain"]);
});

it("keeps an answer taken back whose question was settled meanwhile to be read, until it is put away (14, 23)", async () => {
  const at = await pane([], { band: null });
  await at.draw({ waiting: [waits({ paused: true, failure: "asks_settled" })] });
  await at.click(at.container.querySelector("[data-pane-answers-cancel]"));
  await at.draw({});
  await at.takenBack();
  expect(at.line("returned")?.textContent).toBe("Toss or KakaoPay first?Toss firstNot sent: this question waits for no answer any more");
  expect(at.find("[data-pane-answer-send]")).toBeNull();
  await at.click(at.line("returned")!.querySelector<HTMLButtonElement>("[data-pane-ask-away]"));
  expect(at.sheet()).toBeNull();
});

it("reads a turn that only asks its questions again as those questions, and one on the agent's screen as its own (24)", async () => {
  const said = { ...QUESTION, reason: "Which one, and what about the pictures?", subject: undefined } as PaneBand;
  const at = await pane([PAY, PICTURE], { band: said, row: { turn: { phase: "resting" } } as Partial<AgentRow> });
  const row = () => [at.container.querySelector("[data-pane-ask-lead]")?.textContent, at.container.querySelector("[data-pane-ask-text]")?.textContent];
  expect(row()).toEqual(["To check 2", PAY.text]);
  await at.open();
  expect(at.line("band")).toBeNull();
  await unmount?.();
  const screen = await pane([PAY, PICTURE], { band: said, row: { turn: { phase: "asking", asks: "question" } } as Partial<AgentRow> });
  expect(screen.container.querySelector("[data-pane-ask-lead]")?.textContent).toBe("To check 3");
});

it("says the session closed over the answers not sent, and has them again once it is opened again (18)", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  await at.type("Toss first");
  await at.draw({ session: null, band: null });
  expect(at.line("closed")?.textContent).toBe("Toss or KakaoPay first?Toss first");
  expect(at.find("[data-pane-answer-closed]")?.textContent).toContain("was closed, so nothing was sent");
  expect(at.find("[data-pane-answer-send]")).toBeNull();
  await at.key("Escape");
  await at.draw({ session: "s1", band: QUESTION });
  if (!at.sheet()) await at.open();
  expect(at.field().value).toBe("Toss first");
});

it("counts on the sheet what the row counts, the pane's own thing to do among them", async () => {
  const at = await pane([PAY, PICTURE], { band: LOGIN });
  const row = at.container.querySelector("[data-pane-ask-lead]")?.textContent;
  await at.open();
  expect([row, at.find("h3")?.textContent]).toEqual(["To check 3", "To check 3"]);
});

it.each([
  ["agent_asking", "Answer the approval in the terminal first", APPROVAL],
  ["terminal_holds", "Not sent: the terminal holds words you were writing", QUESTION],
  ["asleep", "The session is asleep: wake it to send", QUESTION],
  ["device_unreachable", "The device does not answer: nothing was sent", QUESTION],
])("says why nothing was sent for %s and keeps the answers (15, 16, 18)", async (reason, words, band) => {
  const at = await pane([PAY, PICTURE], { band });
  await at.open();
  await at.type("Toss first");
  await at.key("Enter");
  await at.click(at.send());
  await at.settle("refused", reason);
  expect(at.find("[data-pane-answer-note]")?.textContent).toContain(words);
  expect([at.words("pay"), at.send().textContent]).toEqual(["Toss first", "Send 1"]);
  const leads = at.find("[data-pane-answer-terminal]");
  expect(leads !== null).toBe(reason === "agent_asking" || reason === "terminal_holds");
  await at.type("Yes");
  expect(at.note(), "an edit takes the note away").toBeNull();
});

it("takes the word about an approval away once the approval is answered (15)", async () => {
  const at = await pane([PAY, PICTURE], { band: APPROVAL });
  await at.open();
  await at.type("Toss first");
  await at.click(at.send());
  await at.settle("refused", "agent_asking");
  expect(at.note()).toBe("agent_asking");
  await at.draw({ band: QUESTION });
  expect([at.note(), at.field().value]).toEqual([null, "Toss first"]);
});

it("holds the next send after a lost connection until the terminal was looked at (18)", async () => {
  const at = await pane([PAY, PICTURE]);
  await at.open();
  await at.type("Toss first");
  await at.key("Enter");
  await act(async () => useShellStore.setState({ connection: "reconnecting" as never }));
  await at.click(at.send());
  expect([at.sent(), at.note()]).toEqual([[], "unavailable"]);
  await act(async () => useShellStore.setState({ connection: "live" }));
  await at.click(at.send());
  await act(async () => loseThreadInputConnection());
  expect(at.note()).toBe("uncertain");
  await at.click(at.send());
  expect(at.sent(), "it may have been typed").toHaveLength(1);
  await at.click(at.find("[data-pane-answer-terminal]"));
  await at.open();
  await at.click(at.send());
  expect(at.sent()).toHaveLength(2);
});

it("puts a new question at the end without moving the keyboard (22)", async () => {
  const at = await pane([PAY]);
  await at.open();
  await at.type("Tos");
  const before = at.field();
  await at.draw({ asks: [PAY, PUBLISH] });
  expect([...at.sheet()!.querySelectorAll<HTMLElement>("[data-pane-ask-line]")].map((one) => one.dataset.paneAskLine)).toEqual(["pay", "publish"]);
  expect([document.activeElement === before, at.field().value]).toEqual([true, "Tos"]);
});

it("lets a question settled elsewhere go with its answer, and the keys go nowhere else (23)", async () => {
  const at = await pane([PAY, PICTURE, PUBLISH]);
  await at.open();
  await at.type("Toss first");
  await at.key("Enter");
  await at.type("Yes, pl");
  await at.draw({ asks: [PAY, PUBLISH] });
  expect([at.line("picture"), at.current()]).toEqual([null, null]);
  expect(at.sheet()!.contains(document.activeElement), "not the terminal's, nor the next question's field").toBe(true);
  await at.click(at.send());
  expect(at.sent()[0]!.text).toBe("> [Replied to a question] Toss or KakaoPay first?\n\nToss first");
});

it("leads to the terminal for what only the terminal settles, with no field (24)", async () => {
  const at = await pane([], { band: APPROVAL });
  expect(at.container.querySelector("[data-pane-ask-answer]")).toBeNull();
  await at.open();
  expect(at.sheet()).toBeNull();
  expect(at.payloads("focus_pane")).toHaveLength(1);
  // With questions kept behind it, the sheet says it first and takes answers to those alone.
  await at.draw({ asks: [PAY] });
  await at.open();
  expect(at.line("band")!.querySelector("input")).toBeNull();
  expect(at.line("band")!.querySelector("[data-pane-ask-terminal]")).not.toBeNull();
  expect(at.current()).toBe("pay");
});

it("is walked by the keyboard alone, and what it closes on is where it was opened (25)", async () => {
  const at = await pane([PAY, PICTURE], { band: null });
  const tail = () => at.container.querySelector<HTMLButtonElement>("[data-pane-open-asks]")!;
  tail().focus();
  await at.key("Enter");
  expect(document.activeElement).toBe(at.field());
  const stops = [...at.sheet()!.querySelectorAll<HTMLElement>("button:not(:disabled), input")];
  expect(stops.map((one) => Object.keys(one.dataset).find((name) => name.startsWith("pane"))), "in the order they are read").toEqual(["paneAskFold", "paneAskAway", "paneAnswerField", "paneAnswerLeave", "paneAnswerPick", "paneAskAway", "paneAskRecord"]);
  await at.key("Escape");
  expect(at.sheet()).toBeNull();
  expect(document.activeElement).toBe(tail());
});

it("opens the same sheet from the head while the row is off, and on the two-line row", async () => {
  const off = await pane([PAY, PICTURE], { mode: "off" });
  await off.click(off.container.querySelector("[data-pane-ask-mark=solo]"));
  expect(document.activeElement).toBe(off.field());
  await unmount!();
  document.body.innerHTML = "";
  const two = await pane([PAY, PICTURE], { mode: "two_lines" });
  await two.open();
  expect(document.activeElement).toBe(two.field());
});
