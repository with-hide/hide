// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { deskCatalogs } from "../../i18n/resources/desk";
import { createActions } from "../../actions";
import { ESCAPE_PLACE } from "../../escapeStops";
import { installKeyboard } from "../../keyboard";
import { useUiStore } from "../../ui";
import { TooltipProvider } from "../ui/tooltip";
import { DeskAgentBar, DeskComposer } from "./desk-composer";
import type { DeskAgent } from "../../desk";

// Mission-132 (focus option 나): in Hide Bot's room Escape stops only the turn of the place the keyboard is in. The
// operator clicked the bot's own box, pressed Escape and the thread at the right stopped; the box the keyboard is in
// shows it calmly, one grey step brighter, and `esc` stands beside the ■ it would press.

const noop = () => undefined;

type Room = { bot?: () => void; thread?: () => void; other?: () => void };

async function mountRoom(room: Room) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const remove = installKeyboard(createActions(() => true));
  onTestFinished(async () => {
    remove();
    await act(async () => root.unmount());
    container.remove();
  });
  const box = (label: string, stop: (() => void) | undefined) => (
    <DeskComposer value="" label={label} placeholder="" answering={stop !== undefined} onStop={stop} onChange={noop} onSend={noop} />
  );
  const draw = (next: Room) => root.render(
    <TooltipProvider>
      <main>{box("bot", next.bot)}</main>
      <aside tabIndex={-1} {...{ [ESCAPE_PLACE]: "true" }} data-place="thread">
        <button type="button" data-thread-word="true">words</button>
        {box("thread", next.thread)}
      </aside>
      {"other" in next ? <aside tabIndex={-1} {...{ [ESCAPE_PLACE]: "true" }}>{box("other", next.other)}</aside> : null}
    </TooltipProvider>,
  );
  await act(async () => draw(room));
  const field = (label: string) => container.querySelector<HTMLTextAreaElement>(`textarea[aria-label="${label}"]`)!;
  const composer = (label: string) => field(label).closest<HTMLElement>("[data-desk-composer]")!;
  return {
    container,
    field,
    redraw: (next: Room) => act(async () => draw(next)),
    frame: (label: string) => composer(label).querySelector("[data-desk-composer-frame]")!.getAttribute("data-desk-composer-frame"),
    esc: (label: string) => composer(label).querySelector("[data-desk-composer-esc]"),
    press: async (from: HTMLElement) => {
      await act(async () => from.focus());
      await act(async () => {
        from.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      });
    },
  };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  useUiStore.setState({ screen: { kind: "desk" }, escapeLayers: [], escapeStops: [], overlay: "none", pendingClose: null });
  onTestFinished(() => {
    vi.unstubAllGlobals();
  });
});

it("leaves a working thread alone on Escape in the bot's box, and stops only it on Escape in its own box", async () => {
  const thread = vi.fn();
  const room = await mountRoom({ thread });
  await room.press(room.field("bot"));
  expect(thread).not.toHaveBeenCalled();
  expect(room.frame("bot")).toBe("focus");
  expect(room.frame("thread")).toBe("rest");
  expect(room.esc("thread")).toBeNull();

  await room.press(room.field("thread"));
  expect(thread).toHaveBeenCalledTimes(1);
  expect(room.frame("thread")).toBe("focus");
  expect(room.frame("bot")).toBe("rest");
  expect(room.esc("thread")?.textContent).toBe("esc");
});

it("stops the thread on Escape anywhere in its panel, with `esc` drawn only while its box has the keyboard", async () => {
  const thread = vi.fn();
  const room = await mountRoom({ thread });
  await room.press(room.container.querySelector<HTMLElement>("[data-thread-word]")!);
  expect(thread).toHaveBeenCalledTimes(1);
  expect(room.esc("thread")).toBeNull();
  expect(room.frame("thread")).toBe("rest");
});

it("stops the bot's own turn from its box and leaves the thread's running", async () => {
  const bot = vi.fn();
  const thread = vi.fn();
  const room = await mountRoom({ bot, thread });
  await room.press(room.field("bot"));
  expect(bot).toHaveBeenCalledTimes(1);
  expect(thread).not.toHaveBeenCalled();
  expect(room.esc("bot")).not.toBeNull();
  expect(room.esc("thread")).toBeNull();
});

it("with the keyboard in no box, stops the one turn running and nothing while two run", async () => {
  const thread = vi.fn();
  const other = vi.fn();
  const room = await mountRoom({ thread, other });
  await room.press(document.body);
  expect(thread).not.toHaveBeenCalled();
  expect(other).not.toHaveBeenCalled();

  await room.redraw({ thread, other: undefined });
  await room.press(document.body);
  expect(thread).toHaveBeenCalledTimes(1);
  expect(other).not.toHaveBeenCalled();
});

it("draws no `esc` in a box with the keyboard while no turn runs", async () => {
  const room = await mountRoom({});
  await room.press(room.field("thread"));
  expect(room.frame("thread")).toBe("focus");
  expect(room.esc("thread")).toBeNull();
});

// mission-132 seats: while the agent the next message goes to opens ahead, the box says so beside send, and keeps
// saying it to a screen reader and on hover when the row has room for its spinner alone (operator 2026-12-06).
it("names 준비 중 beside send while the agent opens ahead, whether its words show or not", async () => {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  const draw = (preparing: boolean) => root.render(
    <TooltipProvider>
      <DeskComposer value="다음 주" label="box" placeholder="" preparing={preparing} onChange={noop} onSend={noop} />
    </TooltipProvider>,
  );
  await act(async () => draw(true));
  const mark = container.querySelector<HTMLElement>("[data-desk-composer-preparing]")!;
  expect(mark.getAttribute("role")).toBe("status");
  expect(mark.getAttribute("aria-label")).toBe(mark.textContent);
  expect(mark.textContent).not.toBe("");
  await act(async () => draw(false));
  expect(container.querySelector("[data-desk-composer-preparing]")).toBeNull();
});

// mission-132, operator 2026-12-06: a bot's box lists each agent with its profiles on this machine in the new-agent
// menu's rows and shape, one line each with its account's usage left and the chosen one checked at its end, no head,
// sign-in word or foot; a profile a bot cannot take is dim with its reason on a rest and cannot be picked.

const AGENTS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [], efforts: [], profiles: [{ id: "p-work", name: "work", refused: null }, { id: "p-out", name: "out", refused: "signed_out" }] },
  { id: "codex", label: "Codex", state: "ready", detail: null, signed_in: true, login_command: "codex login", models: [], efforts: [], profiles: [{ id: "p-wrap", name: "wrap", refused: "program" }] },
  { id: "pi", label: "Pi", state: "ready", detail: null, signed_in: true, login_command: "pi /login", models: [], efforts: [] },
];

const NOW = Date.now();
const week = (used: number) => ({ state: "reading", value: { windows: [{ kind: "weekly", scope: { kind: "all" }, outcome: { state: "open", used_percent: used, resets_at_s: Math.floor(NOW / 1000) + 86_400 } }] } });
const USAGE = { nodes: [{ node: "local", agents: [{ agent: "claude", limits: week(40), profiles: [{ id: "p-work", shared: false, limits: week(90) }] }] }] };

async function mountBar(props: Partial<Parameters<typeof DeskAgentBar>[0]>) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  const onAgent = vi.fn();
  await act(async () => root.render(
    <TooltipProvider>
      <DeskAgentBar agents={AGENTS} selection={{ agent: "claude", model: null, effort: null, profile: "p-work" }} usage={USAGE as never} open="agent" onAgent={onAgent} onModel={noop} onEffort={noop} {...props} />
    </TooltipProvider>,
  ));
  return onAgent;
}

const line = (key: string) => document.body.querySelector<HTMLElement>(`[data-desk-agent-line='${key}']`);

it("lists each agent's built-in line and its profiles with their usage left, and a pick names the agent and the profile", async () => {
  const onAgent = await mountBar({});
  const keys = [...document.body.querySelectorAll("[data-desk-agent-line]")].map((row) => row.getAttribute("data-desk-agent-line"));
  expect(keys).toEqual(["claude/default", "claude/p-work", "claude/p-out", "codex/default", "codex/p-wrap", "pi/default"]);
  expect(line("claude/p-work")?.textContent).toContain("Claude Code · work");
  const left = (key: string) => [line(key)?.getAttribute("data-desk-agent-line-left"), line(key)?.querySelector("[data-slot=dropdown-menu-item-trailing]")?.textContent];
  expect(left("claude/default")).toEqual(["60", "60% left"]);
  expect(left("claude/p-work")).toEqual(["10", "10% left"]);
  // Codex's usage was not read: its line says it is not known.
  expect(left("codex/default")).toEqual(["", "—"]);
  // The new-agent menu's shape: the chosen line ends in a check, no head or foot, no sign-in word on a line.
  expect(line("claude/p-work")?.getAttribute("data-state")).toBe("checked");
  expect(line("claude/p-work")?.querySelector(".lucide-check")).not.toBeNull();
  expect(document.body.querySelector("[data-slot=dropdown-menu-label], [data-slot=dropdown-menu-separator], [data-desk-agent-settings]")).toBeNull();
  expect(line("claude/default")?.textContent).not.toMatch(/Signed in/);
  expect(document.body.querySelector("[data-desk-bar='agent']")?.getAttribute("data-desk-bar-item")).toBe("claude/p-work");
  await act(async () => line("claude/default")!.click());
  expect(onAgent).toHaveBeenCalledWith("claude", "default");
});

it("draws a profile a bot cannot take with its reason, and a press on it picks nothing", async () => {
  const onAgent = await mountBar({});
  expect(line("claude/p-out")?.getAttribute("data-desk-agent-line-refused")).toBe("signed_out");
  expect(line("codex/p-wrap")?.getAttribute("data-desk-agent-line-refused")).toBe("program");
  expect(line("codex/p-wrap")?.hasAttribute("data-disabled")).toBe(true);
  await act(async () => line("claude/p-out")!.click());
  expect(onAgent).not.toHaveBeenCalled();
});

it("lists an added agent that cannot talk after the others, dimmed with why, takes it out of its own line, and a press picks nothing (mission-164)", async () => {
  const added = { ...AGENTS[0]!, id: "pickle", label: "Pickle", profiles: [] };
  const onAgent = await mountBar({
    agents: [...AGENTS, added],
    unable: [{ id: "muser", label: "Muser", reason: "Can't talk" }, { id: "pickle", label: "Pickle", reason: "pickle-cli is not on this machine" }],
  });
  const keys = [...document.body.querySelectorAll("[data-desk-agent]")].map((row) => row.getAttribute("data-desk-agent-line") ?? `unable:${row.getAttribute("data-desk-agent-unable")}`);
  expect(keys.slice(-2)).toEqual(["unable:muser", "unable:pickle"]);
  const muser = document.body.querySelector<HTMLElement>("[data-desk-agent-unable='muser']")!;
  expect(muser.hasAttribute("data-disabled")).toBe(true);
  expect(muser.textContent).toContain("Muser");
  // Neither has a picture: the neutral mark stands where a logo would.
  expect(muser.querySelector("[data-agent-mark=neutral]")?.textContent).toBe(">_");
  await act(async () => muser.click());
  expect(onAgent).not.toHaveBeenCalled();
});

it("lists a thread's own agent's lines alone, and stays a fixed value for an agent with no profile", async () => {
  const onAgent = await mountBar({ fixed: true });
  const keys = [...document.body.querySelectorAll("[data-desk-agent-line]")].map((row) => row.getAttribute("data-desk-agent-line"));
  expect(keys).toEqual(["claude/default", "claude/p-work", "claude/p-out"]);
  await act(async () => line("claude/default")!.click());
  expect(onAgent).toHaveBeenCalledWith("claude", "default");
});

// mission-164: an agent's kind is the id of any definition file that names `[acp]`, so a bar lists one the start panel has no row
// for under the name its file gives it, beside the neutral mark, and picks it as it picks any other.
it("lists an agent a definition file adds by its file's name and picks it", async () => {
  const echo: DeskAgent = { id: "echo", label: "Echo Agent", state: "ready", detail: null, signed_in: null, login_command: "echo", models: [], efforts: [], profiles: [] };
  const plain = AGENTS.map((agent) => ({ ...agent, profiles: [] }));
  const onAgent = await mountBar({ agents: [...plain, echo], usage: null, selection: { agent: "echo", model: null, effort: null } });
  // With no usage shown the catalog's agents take the start panel's short names; the added one has none there.
  expect(line("claude/default")?.textContent).toBe("Claude");
  // The neutral mark (`>_`) stands where Hide has no logo for the kind.
  expect(line("echo/default")?.textContent).toBe(">_Echo Agent");
  expect(document.body.querySelector<HTMLElement>("[data-desk-bar='agent']")!.textContent).toBe(">_Echo Agent");
  await act(async () => line("echo/default")!.click());
  expect(onAgent).toHaveBeenCalledWith("echo", "default");
});

it("keeps a thread on an agent with no profile as a fixed value", async () => {
  await mountBar({ fixed: true, selection: { agent: "pi", model: null, effort: null } });
  expect(document.body.querySelector("[data-desk-bar-fixed]")?.textContent).toContain("Pi");
  expect(document.body.querySelector("[data-desk-agent-line]")).toBeNull();
});

it("marks the chosen profile a bot cannot take beside the bar with its reason, and names no profile before the machine's list is read", async () => {
  await mountBar({ open: undefined, selection: { agent: "claude", model: null, effort: null, profile: "p-out" } });
  expect(document.body.querySelector("[data-desk-agent-bar-refused]")?.getAttribute("data-desk-agent-bar-refused")).toBe("signed_out");
  await act(async () => document.body.replaceChildren());
  const unread = AGENTS.map((agent) => ({ ...agent, profiles: undefined }));
  await mountBar({ open: undefined, agents: unread, selection: { agent: "claude", model: null, effort: null, profile: "p-work" } });
  expect(document.body.querySelector("[data-desk-agent-bar-refused]")).toBeNull();
  expect(document.body.querySelector("[data-desk-bar='agent']")?.textContent).toContain("Claude Code · …");
});

// A Hide Bot thread's bar shows its model and effort by a session bar's rule. Records name
// `claude-opus-5-5`, which the box's `opus` runs as: once a reply ran with it, the bar says `Opus 5.5` and
// marks that row as the default; a name no reply has run with yet is not said; a pick reads alone.
const CLAUDE: DeskAgent = {
  id: "claude",
  label: "Claude Code",
  state: "ready",
  detail: null,
  signed_in: true,
  login_command: "claude /login",
  models: [{ id: "default", label: "Default (recommended)" }, { id: "opus", label: "Opus 5.5", runs: "claude-opus-5-5" }, { id: "sonnet", label: "Sonnet 5.5", runs: "claude-sonnet-5-5" }],
  efforts: [{ id: "high", label: "High" }, { id: "xhigh", label: "Xhigh" }],
};
/** Draws the bar of a thread of Claude Code alone, and answers its unmount, which a next case calls first. */
async function threadBar(props: Partial<Parameters<typeof DeskAgentBar>[0]>) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(
    <TooltipProvider>
      <DeskAgentBar agents={[CLAUDE]} fixed selection={{ agent: "claude", model: null, effort: null }} onAgent={noop} onModel={noop} onEffort={noop} {...props} />
    </TooltipProvider>,
  ));
  return async () => {
    await act(async () => root.unmount());
    container.remove();
  };
}
const bar = (slot: "model" | "effort") => document.body.querySelector(`[data-desk-bar='${slot}']`)?.textContent;
const row = (id: string) => document.body.querySelector<HTMLElement>(`[data-bar-choice='${id}']`);

it("shows a thread's model and effort by a session bar's rule: a reply's as the default's, a recorded one unnamed, a pick alone", async () => {
  const onModel = vi.fn();
  let unmount = await threadBar({ open: "model", onModel, choice: { model: { value: "claude-opus-5-5", from: "replied" }, effort: { value: "xhigh", from: "recorded" } } });
  expect(bar("model")).toBe("Opus 5.5");
  expect(bar("effort")).toBe("Effort");
  expect(row("opus")?.getAttribute("data-state")).toBe("checked");
  expect(row("opus")?.querySelector("[data-default-mark]")?.getAttribute("aria-label")).toBe("Default");
  // The agent's own entry for its default is that row now, not one beside it.
  expect(row("default")).toBeNull();
  expect(row("sonnet")?.querySelector("[data-default-mark]")).toBeNull();
  expect(row("claude-opus-5-5")).toBeNull();
  // The row it already runs with changes nothing; another is the thread's pick.
  await act(async () => row("opus")!.click());
  expect(onModel).not.toHaveBeenCalled();
  await unmount();
  unmount = await threadBar({ open: "model", onModel, choice: { model: { value: "claude-opus-5-5", from: "replied" } } });
  await act(async () => row("sonnet")!.click());
  expect(onModel).toHaveBeenCalledWith("sonnet");
  await unmount();

  unmount = await threadBar({ open: "model", selection: { agent: "claude", model: "sonnet", effort: null }, choice: { model: { value: "sonnet", from: "picked" } } });
  expect(bar("model")).toContain("Sonnet 5.5");
  expect(bar("model")).not.toContain("Default");
  expect(document.body.querySelector("[data-default-mark]")).toBeNull();
  await unmount();

  // A model no entry runs as reads as written; a box with no choice (a room's, an older computer's) reads its pick.
  unmount = await threadBar({ choice: { model: { value: "claude-fable-9", from: "replied" } } });
  expect(bar("model")).toBe("claude-fable-9");
  await unmount();
  unmount = await threadBar({ fixed: false, selection: { agent: "claude", model: "opus", effort: null } });
  expect(bar("model")).toContain("Opus 5.5");
  expect(bar("model")).not.toContain("Default");
  await unmount();
});

it("keeps the default its agent's CLI says marked after a pick, sends the agent's own entry to go back, and marks another profile's own default", async () => {
  const says: DeskAgent = { ...CLAUDE, models: CLAUDE.models.map((one) => (one.id === "opus" ? { ...one, cli_default: true, default_effort: "xhigh" } : one.id === "sonnet" ? { ...one, default_effort: "high" } : one)) };
  const onModel = vi.fn();
  const marks = () => [...document.body.querySelectorAll("[data-default-mark]")].map((mark) => mark.closest<HTMLElement>("[data-bar-choice]")!.dataset.barChoice);
  let unmount = await threadBar({ open: "model", agents: [says], onModel, selection: { agent: "claude", model: "sonnet", effort: null } });
  expect([bar("model"), marks()]).toEqual(["Sonnet 5.5", ["opus"]]);
  await act(async () => row("opus")!.click());
  expect(onModel).toHaveBeenCalledWith("default");
  await unmount();
  // Left to the agent, the box names the model that runs; the effort's default follows the model.
  unmount = await threadBar({ open: "effort", agents: [says], selection: { agent: "claude", model: "default", effort: "high" } });
  expect([bar("model"), bar("effort"), marks()]).toEqual(["Opus 5.5", "High", ["xhigh"]]);
  await unmount();
  // A conversation nothing was picked for, as after a restart: neither menu lists the agent's own entry beside its default.
  const nothing = { agent: "claude" as const, model: null, effort: null };
  unmount = await threadBar({ open: "model", agents: [says], selection: nothing });
  expect([row("default"), marks()]).toEqual([null, ["opus"]]);
  await unmount();
  unmount = await threadBar({ open: "effort", agents: [says], selection: nothing });
  expect([row("default"), marks()]).toEqual([null, ["xhigh"]]);
  await unmount();
  // Another profile runs what its own account says, never the built-in one's; one not read yet marks nothing.
  const work = { id: "p-work", name: "work", refused: null };
  const there = { agent: "claude" as const, model: null, effort: null, profile: "p-work" };
  const read = { ...says, profiles: [{ ...work, cli_default_model: "sonnet", default_efforts: { sonnet: "high" } }] };
  unmount = await threadBar({ open: "model", agents: [read], selection: there });
  expect([row("default"), marks()]).toEqual([null, ["sonnet"]]);
  await unmount();
  unmount = await threadBar({ open: "effort", agents: [read], selection: there });
  expect(marks()).toEqual(["high"]);
  await unmount();
  unmount = await threadBar({ open: "model", agents: [{ ...says, profiles: [work] }], selection: there });
  expect(marks()).toEqual([]);
  await unmount();
});

// Every window draws this bar (the bot room, a thread, the small window, the phone): a choice naming an agent Hide does not
// list yet (a page loaded before the agents are read) draws no agent and asks for a pick, and names it once it is listed.
it("asks for a pick while the chosen agent is not listed yet, and names it once it is", async () => {
  await mountBar({ agents: [], selection: { agent: "claude", model: null, effort: null, profile: null }, open: null });
  const bar = () => document.body.querySelector("[data-desk-bar='agent']");
  expect(bar()?.getAttribute("data-desk-bar-pick")).toBe("true");
  expect(bar()?.getAttribute("data-desk-bar-item")).toBe("");
  document.body.innerHTML = "";
  await mountBar({ agents: AGENTS, selection: { agent: "claude", model: null, effort: null, profile: null }, open: null });
  expect(bar()?.getAttribute("data-desk-bar-pick")).toBeNull();
  expect(bar()?.getAttribute("data-desk-bar-item")).toBe("claude/default");
});

it("says a chosen profile needs a sign-in only once the core holds it, the profile still pickable", async () => {
  const agent = (login_blocked?: boolean): DeskAgent => ({ ...CLAUDE, profiles: [{ id: "p-work", name: "work", refused: null, ...(login_blocked ? { login_blocked } : {}) }] });
  const said = () => document.body.querySelector("[data-desk-agent-bar-refused]")?.getAttribute("data-desk-agent-bar-refused") ?? null;
  const chosen = { agent: "claude" as const, model: null, effort: null, profile: "p-work" };
  let unmount = await threadBar({ agents: [agent()], selection: chosen });
  expect(said()).toBeNull();
  await unmount();
  unmount = await threadBar({ agents: [agent(true)], selection: chosen, open: "agent" });
  expect(said()).toBe("signed_out");
  expect(document.body.querySelector('[data-desk-agent-line="claude/p-work"]')?.hasAttribute("data-desk-agent-line-refused")).toBe(false);
  await unmount();
});

it("asks only when pressed and uses the selected account's ACP lists", async () => {
  const onLoadModels = vi.fn();
  const profile = { id: "p-work", name: "Work", refused: null, model_list: "idle" as const };
  const props = { onLoadModels, selection: { agent: "claude" as const, profile: profile.id, model: null, effort: null }, open: "model" as const };
  const draw = (account: NonNullable<DeskAgent["profiles"]>[number]) => threadBar({
    ...props, agents: [{ ...CLAUDE, model_list: "idle", profiles: [account] }],
  });
  let unmount = await draw(profile);
  expect(row("opus")).toBeNull();
  expect(onLoadModels).not.toHaveBeenCalled();
  const load = () => document.querySelector<HTMLElement>("[data-desk-model-list] [role=menuitem]");
  await act(async () => load()!.click());
  expect(onLoadModels.mock.calls).toEqual([["claude", "p-work"]]);
  await unmount();
  unmount = await draw({ ...profile, model_list: "loading" });
  expect(load()).toBeNull();
  expect(document.querySelector("[data-session-bar-list=loading]")).not.toBeNull();
  await unmount();
  unmount = await draw({ ...profile, models: [{ id: "team", label: "Team" }] });
  expect(load()).toBeNull();
  expect(row("team")?.textContent).toBe("Team");
  expect(row("opus")).toBeNull();
  await unmount();
  unmount = await threadBar({ ...props, agents: [{ ...CLAUDE, model_list: "idle", profiles: [] }] });
  expect(row("opus")).toBeNull();
  expect(load()).toBeNull();
  await unmount();
  unmount = await threadBar({ ...props, agents: [{ ...CLAUDE, profiles: [{ id: profile.id, name: profile.name, refused: null }] }] });
  expect(row("opus")).not.toBeNull();
  expect(load()).toBeNull();
  await unmount();
});

it.each(["empty", "failed", "node_missing", "install_failed", "sign_in", "unavailable"] as const)("keeps the %s reason and a retry in the empty model menu", async (model_list) => {
  const onLoadModels = vi.fn();
  const unmount = await threadBar({ open: "model", agents: [{ ...AGENTS[0]!, model_list }], onLoadModels });
  const note = document.querySelector(`[data-desk-model-list='${model_list}'] [role=status]`)!;
  expect(note.textContent).toBeTruthy();
  if (model_list === "failed" || model_list === "empty") {
    const key = model_list === "failed" ? "desk.bar.modelFailed" : "desk.bar.noModels";
    expect(note.classList.contains("whitespace-pre-line")).toBe(true);
    expect(note.textContent).toBe(deskCatalogs.en[key].replace("{{agent}}", "Claude Code"));
    for (const catalog of Object.values(deskCatalogs)) expect(catalog[key].split("\n")).toHaveLength(2);
  }
  await act(async () => document.querySelector<HTMLElement>("[data-desk-model-list] [role=menuitem]")!.click());
  expect(onLoadModels.mock.calls).toEqual([["claude", null]]);
  await unmount();
});

it("leaves a saved list available without a fetch, including a pick beyond the list", async () => {
  const onLoadModels = vi.fn();
  const unmount = await threadBar({ agents: [{ ...CLAUDE, model_list: "idle" }], open: "model", onLoadModels, selection: { agent: "claude", model: "model-65", effort: null } });
  expect(bar("model")).toBe("model-65");
  expect(row("model-65")).toBeNull();
  expect(row("opus")).not.toBeNull();
  expect(document.querySelector("[data-desk-model-list]")).toBeNull();
  expect(onLoadModels).not.toHaveBeenCalled();
  await unmount();
});
