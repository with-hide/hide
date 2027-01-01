// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import type { AutomationCall } from "./automationCall";
import { AutomationForm } from "./AutomationForm";
import { AutomationDialog, NextAutomationPart } from "./components/desk/glance-automations";
import { TooltipProvider } from "./components/ui/tooltip";
import type { Automation, AutomationsSection } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// PRD automations B6, B7: the form keeps the core's reading of the schedule while only the name is typed.

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

const calls = vi.hoisted(() => [] as AutomationCall[]);
/** The answers the stand-in core gives the next adds, oldest first; an add past them is taken. */
const adds = vi.hoisted(() => [] as { ok: false; code: string }[]);
vi.mock("./automationCall", async (original) => ({
  ...(await original<typeof import("./automationCall")>()),
  // A stand-in core: a cron closer than five minutes is refused whatever the name, and so is a once date before 2026-11-25.
  callAutomations: async (call: AutomationCall) => {
    calls.push(call);
    if (call.call === "add" && adds.length > 0) return adds.shift();
    if (call.call === "add") return { ok: true, value: { id: "made" } };
    if (call.call === "preview" && call.schedule.kind === "once" && call.schedule.date < "2026-11-25") return { ok: false, code: "schedule_once_past" };
    return call.call === "preview" && call.schedule.kind === "cron"
      ? { ok: false, code: "schedule_too_often" }
      : { ok: true, value: { reads_as: call.call === "preview" ? call.schedule : null, next_run_at_unix_ms: null, zone: null, own_folder: null } };
  },
}));

const automation = {
  id: "a1", name: "점검", task: "의존성 점검", schedule: { kind: "cron", expr: "*/4 * * * *" }, reads_as: { kind: "cron", expr: "*/4 * * * *" }, next_run_at_unix_ms: null,
  agent: { kind: "claude" }, folder: { path: "/srv/hide/automations/a1", default: true, worktree: false }, running: false, done: false, unseen: 0, records: [],
} as Automation;
const section: AutomationsSection = { items: [automation], unseen: 0 };

afterEach(() => {
  document.body.innerHTML = "";
  calls.length = 0;
  adds.length = 0;
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Lets the preview's wait run out and its answer land. */
async function answer() {
  await act(async () => {
    vi.advanceTimersByTime(250);
    await Promise.resolve();
  });
  await act(async () => {
    await Promise.resolve();
  });
}

it("keeps the schedule's refusal, and [저장] off, while only the name is typed", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const actions = createActions(() => true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: {} } as never);
      root.render(<TooltipProvider><AutomationForm section={section} automation={automation} actions={actions} /></TooltipProvider>);
    });
    await answer();
    const refusal = () => container.querySelector('[data-automation-refusal="schedule_too_often"]');
    expect(refusal()).not.toBeNull();

    const name = container.querySelector<HTMLInputElement>('[data-automation-field="name"]')!;
    const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
      setValue.call(name, "점검 2");
      name.dispatchEvent(new Event("input", { bubbles: true }));
    });
    // Before the core reads the new name, the schedule's line still stands.
    expect(refusal()).not.toBeNull();
    expect(container.querySelector<HTMLButtonElement>("[data-automation-save]")?.disabled).toBe(true);

    await answer();
    expect(calls.filter((call) => call.call === "preview").at(-1)).toMatchObject({ name: "점검 2" });
    expect(refusal()).not.toBeNull();
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// mission-104 S-3: a done once automation's date has passed; an edit that keeps it is no refusal, so its name or task can be
// fixed, while a date the operator moves to the past is refused as any schedule is.
it("follows an automation changed elsewhere while its edit stands, and saves only what was changed here", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const actions = createActions(() => true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  const daily = { ...automation, schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" } } as Automation;
  const draw = (one: Automation) => act(async () => root.render(<TooltipProvider><AutomationForm section={{ items: [one], unseen: 0 }} automation={one} actions={actions} /></TooltipProvider>));
  const field = <E extends HTMLElement>(name: string) => container.querySelector<E>(`[data-automation-field='${name}']`)!;
  try {
    await act(async () => useShellStore.setState({ connection: "live", rest: {} } as never));
    await draw(daily);
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field("name"), "아침 점검");
      field("name").dispatchEvent(new Event("input", { bubbles: true }));
    });
    // An agent's `hide automation edit` changes its task meanwhile.
    await draw({ ...daily, task: "의존성과 라이선스 점검" });
    expect(field<HTMLTextAreaElement>("task").value).toBe("의존성과 라이선스 점검");
    expect(field<HTMLInputElement>("name").value, "what was typed stays").toBe("아침 점검");
    await answer();
    await act(async () => container.querySelector<HTMLButtonElement>("[data-automation-save]")!.click());
    expect(calls.filter((call) => call.call === "edit")).toEqual([{ call: "edit", id: "a1", name: "아침 점검" }]);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

it("takes an edit of a done once automation that keeps its passed date, and refuses one moved to another past date", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const done = { ...automation, id: "o1", schedule: { kind: "once", date: "2026-11-20", time: "09:00" }, reads_as: { kind: "once", date: "2026-11-20", time: "09:00" }, done: true } as Automation;
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: {} } as never);
      root.render(<TooltipProvider><AutomationForm section={{ items: [done], unseen: 0 }} automation={done} actions={createActions(() => true)} /></TooltipProvider>);
    });
    await answer();
    const save = () => container.querySelector<HTMLButtonElement>("[data-automation-save]")!;
    expect(container.querySelector("[data-automation-refusal]")).toBeNull();
    expect(container.querySelector('[data-automation-preview="done"]')?.textContent).toBe("Fri 11-20 09:00 · once · Done");
    expect(save().disabled).toBe(false);

    const date = container.querySelector<HTMLInputElement>('[data-automation-field="date"]')!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(date, "2026-11-21");
      date.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await answer();
    expect(container.querySelector('[data-automation-refusal="schedule_once_past"]')).not.toBeNull();
    expect(save().disabled).toBe(true);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// PRD bot-automation B1: with Hide Bot on the form offers 실행할 것, and 봇 swaps the agent and folder for the bot's fields.
it("offers 봇 while Hide Bot is on and swaps the agent's fields for the bot's", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  const events: unknown[] = [];
  const desk = {
    settings: { enabled: true },
    selection: { agent: "claude", model: null, effort: null },
    agents: [{ id: "claude", label: "Claude", state: "ready", model_list: "idle", models: [], efforts: [] }],
    bots: [{ id: "b1", name: "아침 정리", agent: null, model: null, effort: null, project: null }],
  };
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: {}, desk } as never);
      root.render(<TooltipProvider><AutomationForm section={{ items: [], unseen: 0 }} automation={null} actions={createActions((event) => { events.push(event); return true; })} /></TooltipProvider>);
    });
    await answer();
    expect(container.querySelector('[data-automation-field="agent"]')).not.toBeNull();
    await act(async () => container.querySelector<HTMLButtonElement>('[data-automation-runner="bot"]')!.click());
    expect(container.querySelector('[data-automation-runner="bot"]')?.getAttribute("aria-checked")).toBe("true");
    expect(container.querySelector('[data-automation-field="bot"]')?.textContent).toContain("아침 정리");
    expect(container.querySelector('[data-automation-field="agent"]')).toBeNull();
    const model = container.querySelector<HTMLElement>("[data-desk-bar=model]")!;
    await act(async () => { model.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })); });
    const loads = () => events.filter((event) => (event as { kind: string }).kind === "desk_models");
    expect(loads()).toEqual([]);
    await act(async () => document.querySelector<HTMLElement>("[data-desk-model-list] [role=menuitem]")!.click());
    expect(loads()).toEqual([{ schema_version: 2, kind: "desk_models", payload: { bot: "b1", agent: "claude", profile: null } }]);
    const work = { id: "work", name: "Work", refused: null, models: [{ id: "opus", label: "Work model" }] };
    const updated = {
      ...desk,
      bots: [{ ...desk.bots[0], agent: "claude", profile: "work", model: "opus" }],
      agents: [{ ...desk.agents[0], models: [{ id: "opus", label: "Personal model" }], profiles: [work] }],
    };
    await act(async () => { useShellStore.setState({ desk: updated } as never); });
    const own = container.querySelector("[data-automation-bot-note]")?.textContent;
    expect(own).toContain("Work model");
    expect(own).not.toContain("Personal model");
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

it("draws an empty name's red line when the name is left, after the press that left it has landed on 봇", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  const desk = {
    settings: { enabled: true },
    selection: { agent: "claude", model: null, effort: null },
    agents: [{ id: "claude", label: "Claude", models: [], efforts: [] }],
    bots: [{ id: "b1", name: "아침 정리", agent: null, model: null, effort: null, project: null }],
  };
  const line = () => container.querySelector('[data-automation-refusal-field="name"]');
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: {}, desk } as never);
      root.render(<TooltipProvider><AutomationForm section={{ items: [], unseen: 0 }} automation={null} actions={createActions(() => true)} /></TooltipProvider>);
    });
    await answer();
    const name = container.querySelector<HTMLInputElement>('[data-automation-field="name"]')!;
    const bot = container.querySelector<HTMLButtonElement>('[data-automation-runner="bot"]')!;
    // A press on 봇 takes the focus from the empty name: no line yet, so nothing under the pointer moves.
    await act(async () => {
      name.focus();
      window.dispatchEvent(new Event("pointerdown"));
      name.blur();
    });
    expect(line()).toBeNull();
    await act(async () => {
      window.dispatchEvent(new Event("pointerup"));
      bot.click();
    });
    expect(bot.getAttribute("aria-checked")).toBe("true");
    expect(line()?.getAttribute("data-automation-refusal")).toBe("automation_name_missing");
    // Left by the keyboard, the line comes at once.
    const task = container.querySelector<HTMLTextAreaElement>('[data-automation-field="task"]')!;
    await act(async () => {
      task.focus();
      task.blur();
    });
    expect(container.querySelector('[data-automation-refusal-field="task"]')).not.toBeNull();
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// mission-132 three-asks 3: a bot's 개요 `＋ 새 자동화` opens this form in a dialog over the bot, 실행할 것 that bot, fixed.
it("opens over a bot with that bot fixed, keeps a refused make open with its line, closes on a make and on 취소", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  const desk = {
    settings: { enabled: true },
    selection: { agent: "claude", model: null, effort: null },
    agents: [{ id: "claude", label: "Claude", models: [], efforts: [] }],
    bots: [{ id: "b0", name: "다른 봇", agent: null, model: null, effort: null, project: null }, { id: "b1", name: "아침 정리", agent: null, model: null, effort: null, project: null }],
  };
  const actions = createActions(() => true);
  const dialog = () => document.querySelector("[data-automation-dialog]");
  const add = () => document.querySelector<HTMLButtonElement>("[data-desk-glance-automation-new]")!;
  const type = async (selector: string, value: string) => {
    const field = document.querySelector<HTMLInputElement | HTMLTextAreaElement>(selector)!;
    const proto = field instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    await act(async () => {
      Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(field, value);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
  };
  const settle = () => act(async () => {
    vi.advanceTimersByTime(50);
    await Promise.resolve();
  });
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: {}, desk } as never);
      root.render(
        <TooltipProvider>
          <NextAutomationPart automations={[]} zone={undefined} onAll={vi.fn()} presses={{ onAction: vi.fn(), onChange: vi.fn(), onEditTask: vi.fn(), onCompose: vi.fn() }} newForm={(close) => <AutomationForm section={{ items: [], unseen: 0 }} automation={null} dialog={{ bot: "b1", close }} actions={actions} />} />
        </TooltipProvider>,
      );
    });
    await act(async () => {
      add().focus();
      add().click();
    });
    await answer();
    expect(dialog()?.getAttribute("data-automation-dialog")).toBe("b1");
    expect(document.querySelector("[data-slot='dialog-title']")?.textContent).toBe("New automation · 아침 정리");
    // The bot is shown, not picked: no 에이전트 | 봇 choice and no bot list.
    expect(document.querySelector("[data-automation-runner-fixed]")?.textContent).toBe("아침 정리");
    expect(document.querySelector("[data-automation-runner]")).toBeNull();
    expect(document.querySelector('[data-automation-field="bot"]')).toBeNull();
    expect(document.activeElement?.getAttribute("data-automation-field")).toBe("name");

    await type('[data-automation-field="name"]', "아침 요약");
    await type('[data-automation-field="task"]', "어제 스레드를 정리해 줘");
    adds.push({ ok: false, code: "automation_name_taken" });
    await act(async () => document.querySelector<HTMLButtonElement>("[data-automation-create]")!.click());
    await settle();
    expect(dialog()).not.toBeNull();
    expect(document.querySelector('[data-automation-refusal-field="name"]')?.getAttribute("data-automation-refusal")).toBe("automation_name_taken");

    await act(async () => document.querySelector<HTMLButtonElement>("[data-automation-create]")!.click());
    await settle();
    expect(dialog()).toBeNull();
    const made = calls.filter((call) => call.call === "add");
    expect(made).toHaveLength(2);
    expect(made[1]).toMatchObject({ name: "아침 요약", bot: { id: "b1" } });
    await settle();
    expect(document.activeElement).toBe(add());

    // 취소 makes nothing.
    await act(async () => add().click());
    await answer();
    await act(async () => document.querySelector<HTMLButtonElement>("[data-automation-cancel]")!.click());
    await settle();
    expect(dialog()).toBeNull();
    expect(calls.filter((call) => call.call === "add")).toHaveLength(2);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// mission-135 bot-side-automation: `편집` pressed inside a bot's room opens the same form in the dialog over the bot, its
// bot fixed; a save sends the edit and closes the dialog, leaving the automation screen as it was.
it("edits a bot's automation in the dialog over the bot, closing it on a save", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  const desk = {
    settings: { enabled: true },
    selection: { agent: "claude", model: null, effort: null },
    agents: [{ id: "claude", label: "Claude", models: [], efforts: [] }],
    bots: [{ id: "b1", name: "아침 정리", agent: null, model: null, effort: null, project: null }],
  };
  const mine = { ...automation, schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" }, bot: { id: "b1" } } as Automation;
  const close = vi.fn();
  const before = useUiStore.getState().automations;
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: {}, desk } as never);
      root.render(<TooltipProvider><AutomationDialog open onClose={close}><AutomationForm section={{ items: [mine], unseen: 0 }} automation={mine} dialog={{ bot: "b1", close }} actions={createActions(() => true)} /></AutomationDialog></TooltipProvider>);
    });
    await answer();
    expect(document.querySelector("[data-desk-glance-automation-dialog] [data-automation-form='edit'][data-automation-dialog='b1']")).not.toBeNull();
    expect(document.querySelector("[data-automation-runner-fixed]")?.textContent).toBe("아침 정리");
    expect(document.querySelector("[data-automation-create-run]"), "an edit runs nothing now").toBeNull();
    const name = document.querySelector<HTMLInputElement>('[data-automation-field="name"]')!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(name, "아침 정리 2");
      name.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => document.querySelector<HTMLButtonElement>("[data-automation-save]")!.click());
    await act(async () => {
      vi.advanceTimersByTime(50);
      await Promise.resolve();
    });
    expect(calls.filter((call) => call.call === "edit")).toEqual([expect.objectContaining({ id: "a1", name: "아침 정리 2" })]);
    expect(close).toHaveBeenCalledTimes(1);
    expect(useUiStore.getState().automations).toBe(before);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// Round-3 decision 26: a registered card's 고치기 opens the edit with its task focused; a draft's opens the new automation's
// window filled with the draft, whose make registers that draft (the card's own `add` with `card`), its notify, end and
// check method kept.
it("opens a card's 고치기 with the task focused, and registers a draft from the window its 고치기 opened", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  const desk = {
    settings: { enabled: true },
    selection: { agent: "claude", model: null, effort: null },
    agents: [{ id: "claude", label: "Claude", models: [], efforts: [] }],
    bots: [{ id: "b1", name: "크리에이터", agent: null, model: null, effort: null, project: null }],
  };
  const mine = { ...automation, schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" }, bot: { id: "b1" } } as Automation;
  const close = vi.fn();
  const card = { name: "인프런 질문 확인", task: "답 안 한 질문을 찾아 알려 줘요", bot: { id: "b1" }, notify: "collect" as const, method: { line: "질문 게시판을 봐요", steps: ["미답변 탭을 열어요"], miss: "로그인 화면이면 못 봄" } };
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: {}, desk } as never);
      root.render(<TooltipProvider><AutomationDialog open onClose={close}><AutomationForm section={{ items: [mine], unseen: 0 }} automation={mine} dialog={{ bot: "b1", close, task: true }} actions={createActions(() => true)} /></AutomationDialog></TooltipProvider>);
    });
    await answer();
    expect(document.activeElement?.getAttribute("data-automation-field")).toBe("task");
    await act(async () => root.render(
      <TooltipProvider><AutomationDialog open onClose={close}><AutomationForm key="draft" section={{ items: [], unseen: 0 }} automation={null} dialog={{ bot: "b1", close, task: true, draft: { values: { card, schedule: { kind: "weekdays", time: "09:00" }, notify: "collect", until: { date: "2026-12-31" } }, origin: { thread: 5, item: 41, draft: 0 } } }} actions={createActions(() => true)} /></AutomationDialog></TooltipProvider>,
    ));
    await answer();
    expect(document.querySelector<HTMLInputElement>('[data-automation-field="name"]')?.value).toBe("인프런 질문 확인");
    expect(document.activeElement?.getAttribute("data-automation-field"), "고치기 lands in 할 일").toBe("task");
    expect(document.querySelector<HTMLTextAreaElement>('[data-automation-field="task"]')?.value).toBe("답 안 한 질문을 찾아 알려 줘요");
    // Its check method stands beside it, the line, the steps one to a line and the 못 봄 rule.
    expect(["method", "method-steps", "method-miss"].map((name) => document.querySelector<HTMLInputElement>(`[data-automation-field="${name}"]`)?.value)).toEqual(["질문 게시판을 봐요", "미답변 탭을 열어요", "로그인 화면이면 못 봄"]);
    await act(async () => document.querySelector<HTMLButtonElement>("[data-automation-create-run]")!.click());
    await act(async () => {
      vi.advanceTimersByTime(50);
      await Promise.resolve();
    });
    expect(calls.filter((call) => call.call === "add")).toEqual([{
      call: "add", name: "인프런 질문 확인", task: "답 안 한 질문을 찾아 알려 줘요", schedule: { kind: "weekdays", time: "09:00" }, bot: { id: "b1" },
      notify: "collect", until: { date: "2026-12-31" }, method: card.method, run_now: true, card: { thread: 5, item: 41, draft: 0 },
    }]);
    expect(close).toHaveBeenCalledTimes(1);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});
