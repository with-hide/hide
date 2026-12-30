// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { emptyScope } from "../../test/legacyAgentScope";
import { createActions } from "../actions";
import { ProfileStateCell } from "../components/agent-profiles";
import { TooltipProvider } from "../components/ui/tooltip";
import type { AccountSignIn, AgentProfileAnswer, Device, KitAgent, KitPiece, MachineAgentProfiles } from "../snapshot";
import { useStartPanel } from "../startDraft";
import { useShellStore } from "../store";
import type { DispatchFn } from "../ws";
import { AgentsTab } from "./AgentsTab";
import { blankDevice } from "../blankRows";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  Element.prototype.scrollIntoView = () => {};
});

const ok: KitPiece = { state: "installed", why: null, location: null, repairs: false };
const agent = (id: string, label: string, over: Partial<KitAgent> = {}): KitAgent => ({ id, label, availability: "available", enabled: true, chosen: true, skill: ok, hook: ok, doc_url: "", partial: false, features: [], sessions: null, update: null, ...over });
const AGENTS = [agent("claude-code", "Claude Code"), agent("codex", "Codex"), agent("antigravity", "Antigravity"), agent("omp", "omp", { availability: "not_installed", enabled: false, chosen: false })];

const listed = (profiles: MachineAgentProfiles["profiles"] = [], defaults: Record<string, string> = {}, who?: MachineAgentProfiles["who"]): MachineAgentProfiles => ({ state: "listed", version: 3, profiles, defaults, ...(who ? { who } : {}) });
const work = { id: "p-work", kind: "claude-code", name: "work", account: "/home/me/accounts/work", program: null, env_keys: ["A"], version: 1, install: "own" as const, folder: "/home/me/accounts/work", hook: ok, skill: ok, startable: true, login: null };

function device(profiles: MachineAgentProfiles | undefined): Device {
  return { ...blankDevice(), agent_scope: emptyScope(), id: "local", label: "mini", kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, kit: { unavailable: null, busy: false, components: [], agents: AGENTS, offers_reinstall: false, problems: [], shares_account_with: null, profiles, codex_daemon: null, codex_daemon_on: null, codex_daemon_off: null, checking: false, check_failed: null, refused: null, store: null, store_new_session: [] } } as Device;
}

afterEach(() => {
  document.body.innerHTML = "";
});

async function mount(profiles: MachineAgentProfiles | undefined, workspaces: unknown[] = [], ui_state: Record<string, unknown> = {}, others: Device[] = []) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  let slot: AccountSignIn | null = null;
  let answered: AgentProfileAnswer | undefined;
  const rest = (answer = answered) => { answered = answer; return { navigator: { focused_device_id: "local", devices: [device(profiles), ...others], workspaces }, status: { agent_profile_answer: answer, account_sign_in: slot }, ui_state }; };
  await act(async () => {
    useShellStore.setState({ connection: "live", rest: rest() } as never);
    root.render(<TooltipProvider><AgentsTab actions={actions} /></TooltipProvider>);
  });
  // Dialogs draw into the body, outside the tab.
  const q = (selector: string) => document.body.querySelector(selector) as HTMLElement | null;
  const all = (selector: string) => [...document.body.querySelectorAll(selector)] as HTMLElement[];
  const click = async (element: HTMLElement | null) => { await act(async () => { element!.click(); }); };
  const type = async (field: HTMLElement | null, value: string) => {
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, value);
      field!.dispatchEvent(new Event("input", { bubbles: true }));
    });
  };
  const changes = () => events.filter((event) => event.kind === "agent_profile_change").map((event) => event.payload as { device_id: string; request_id: string; change: Record<string, unknown> });
  /** The core's answer to the last change sent. */
  const answer = async (over: Partial<AgentProfileAnswer>) => {
    const last = changes().at(-1)!;
    await act(async () => { useShellStore.setState({ rest: rest({ request_id: last.request_id, device_id: "local", state: "done", ...over }) } as never); });
  };
  const signIns = () => events.filter((event) => event.kind === "agent_account_sign_in").map((event) => event.payload as { op: string; request_id: string; device_id?: string; agent?: string; away?: boolean });
  /** Where the core's slot of the last sign-in stands; none once it is gone. */
  const signedIn = async (over: Partial<AccountSignIn> | null) => {
    const last = signIns().filter((event) => event.op === "start").at(-1)!;
    slot = over && { request_id: last.request_id, device_id: last.device_id!, agent: last.agent!, state: "waiting", ...over };
    await act(async () => { useShellStore.setState({ rest: rest() } as never); });
  };
  return { q, all, click, type, changes, answer, signIns, signedIn, events, unmount: async () => { await act(async () => root.unmount()); useShellStore.setState(saved, true); } };
}

it("adds nothing to the tab on a machine whose profiles were never read, and only an add button per agent with no profile (B1)", async () => {
  const unread = await mount(undefined);
  expect(unread.all("[data-inline-profiles], [data-profile-add]")).toEqual([]);
  await unread.unmount();

  const empty = await mount(listed());
  // One account needs no list: the add is in the agent's own row.
  expect(empty.all("[data-inline-profiles]")).toEqual([]);
  expect(empty.all("[data-agent-row] [data-profile-add]").map((add) => add.dataset.profileAdd)).toEqual(["claude-code", "codex", "antigravity"]);
  await empty.unmount();
});

it("adds a profile through the core, shows the machine's refusal under its field, and closes once it is added (B3, B4)", async () => {
  const tab = await mount(listed());
  await tab.click(tab.q('[data-profile-add="claude-code"]'));
  // The two ways come first, and nothing opens before one is picked.
  expect(tab.q("[data-account-sign-in='choose']")).not.toBeNull();
  await tab.click(tab.q('[data-account-add-way="form"]'));
  await tab.click(tab.q("[data-profile-back]"));
  await tab.click(tab.q('[data-account-add-way="form"]'));
  expect(tab.signIns()).toEqual([]);
  expect(tab.q("[data-profile-dialog='add']")).not.toBeNull();
  await tab.type(tab.q("#profile-add-name"), " work ");
  await tab.type(tab.q("#profile-add-account"), "~/.claude");
  await tab.click(tab.q("[data-profile-submit]"));
  expect(tab.changes().at(-1)).toMatchObject({ device_id: "local", change: { op: "add", kind: "claude-code", name: "work", account: "~/.claude", program: null, env: [] } });

  // The node's reason is worded by the screen, not in the node's English.
  await tab.answer({ state: "refused", code: "profile_refused", field: "account", reason: "account_is_default", text: "the folder is where the default profile reads" });
  expect(tab.q("[data-profile-dialog='add']")?.textContent).toContain("This is the agent's own folder. Its account is the first one in the list.");
  expect(tab.q("[data-profile-dialog='add']")?.textContent).not.toContain("where the default profile reads");
  expect(tab.q("#profile-add-account")?.getAttribute("aria-invalid")).toBe("true");
  // A bound names its number; a node that sends no reason reads generically.
  await tab.click(tab.q("[data-profile-submit]"));
  await tab.answer({ state: "refused", code: "profile_refused", field: "name", reason: "name_long", limit: 64, text: "x" });
  expect(tab.q("[data-profile-dialog='add']")?.textContent).toContain("A name is at most 64 bytes.");
  await tab.click(tab.q("[data-profile-submit]"));
  await tab.answer({ state: "refused", code: "profile_refused", field: "name", text: "A profile needs a name" });
  expect(tab.q("[data-profile-dialog='add']")?.textContent).toContain("The machine refused this value.");

  await tab.type(tab.q("#profile-add-account"), "~/accounts/work");
  await tab.click(tab.q("[data-profile-submit]"));
  await tab.answer({ added: "p-work" });
  expect(tab.q("[data-profile-dialog]")).toBeNull();
  await tab.unmount();
});

it("edits only after the variables' values are read, and deletes after naming the projects that go back to the default (B26, B27)", async () => {
  const tab = await mount(listed([work], { "claude-code": "p-work" }));
  expect(tab.all('[data-inline-profiles="claude-code"] [data-profile-row]').map((row) => row.dataset.profileRow)).toEqual(["default", "p-work"]);
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  expect(tab.changes().at(-1)?.change).toEqual({ op: "values", id: "p-work" });
  // Until the values arrive the variables wait, and leaving a field saves nothing.
  expect(tab.q("[data-profile-env]")?.dataset.profileEnv).toBe("loading");
  await tab.answer({ values: [["A", "1"]] });
  expect(tab.q("[data-profile-env]")?.dataset.profileEnv).toBe("true");

  await tab.type(tab.q("#profile-edit-program"), "claude-gateway");
  await act(async () => { tab.q("#profile-edit-program")!.dispatchEvent(new FocusEvent("focusout", { bubbles: true })); });
  expect(tab.changes().at(-1)?.change).toEqual({ op: "edit", id: "p-work", name: "work", program: "claude-gateway", env: [["A", "1"]] });
  await tab.answer({});

  await tab.click(tab.q("[data-profile-delete]"));
  expect(tab.changes().at(-1)?.change).toEqual({ op: "remove_check", id: "p-work" });
  await tab.answer({ in_use: [], projects: ["blog"], candidates: 2, hide_ai: true });
  // What uses it, each with what the delete does: the project goes back to the default, the agent list's rows stay as a missing profile (agent-profiles-phase2 B22).
  expect(tab.all("[data-profile-use]").map((row) => [row.dataset.profileUse, row.textContent])).toEqual([
    ["project", "blog · goes back to the agent default"],
    ["candidates", "2 rows in Models by purpose · stays as Missing profile"],
    ["hide_ai", "Hide AI · stays as Missing profile and is passed over"],
  ]);
  await tab.click(tab.q("[data-profile-delete-confirm]"));
  expect(tab.changes().at(-1)?.change).toEqual({ op: "remove", id: "p-work" });
  await tab.unmount();
});

it("keeps what was typed while the values are read, and closes only once the last edit is saved (B26)", async () => {
  const tab = await mount(listed([work]));
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  // Typed before the values arrive: kept when they do, and saved after.
  await tab.type(tab.q("#profile-edit-name"), "work-2");
  await tab.answer({ values: [["A", "1"]] });
  expect((tab.q("#profile-edit-name") as HTMLInputElement).value).toBe("work-2");
  expect(tab.changes().at(-1)?.change).toEqual({ op: "edit", id: "p-work", name: "work-2", program: null, env: [["A", "1"]] });

  // A second change while the first is on its way, then a close.
  await tab.type(tab.q("#profile-edit-program"), "claude-gateway");
  await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
  expect(tab.q("[data-profile-dialog='edit']")).not.toBeNull();
  await tab.answer({});
  expect(tab.changes().at(-1)?.change).toEqual({ op: "edit", id: "p-work", name: "work-2", program: "claude-gateway", env: [["A", "1"]] });
  expect(tab.q("[data-profile-dialog='edit']")).not.toBeNull();
  await tab.answer({});
  expect(tab.q("[data-profile-dialog]")).toBeNull();
  await tab.unmount();
});

it("keeps the dialog open with its values and the reason when the last edit is refused on close", async () => {
  const tab = await mount(listed([work]));
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  await tab.answer({ values: [["A", "1"]] });
  await tab.type(tab.q("#profile-edit-program"), "nope");
  await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
  expect(tab.changes().at(-1)?.change).toMatchObject({ op: "edit", program: "nope" });
  await tab.answer({ state: "refused", code: "profile_refused", field: "program", reason: "program_long", limit: 4096, text: "too long" });
  expect(tab.q("[data-profile-dialog='edit']")?.textContent).toContain("A program is at most 4,096 bytes.");
  expect((tab.q("#profile-edit-program") as HTMLInputElement).value).toBe("nope");
  await tab.unmount();
});

it("saves nothing on close when the values could not be read", async () => {
  const tab = await mount(listed([work]));
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  await tab.type(tab.q("#profile-edit-name"), "work-2");
  await tab.answer({ state: "refused", code: "profile_gone" });
  const sent = tab.changes().length;
  await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
  expect(tab.changes()).toHaveLength(sent);
  expect(tab.q("[data-profile-dialog]")).toBeNull();
  await tab.unmount();
});

it("keeps the delete dialog while the delete runs, and lists an agent that started with the profile since the check (B27)", async () => {
  const tab = await mount(listed([work]));
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  await tab.answer({ values: [["A", "1"]] });
  await tab.click(tab.q("[data-profile-delete]"));
  await tab.answer({ in_use: [], projects: [] });
  await tab.click(tab.q("[data-profile-delete-confirm]"));
  expect(tab.changes().at(-1)?.change).toEqual({ op: "remove", id: "p-work" });
  // Waiting on the core, the dialog stays and does not delete twice.
  expect(tab.q("[data-profile-delete-dialog]")).not.toBeNull();
  expect(tab.q("[data-profile-delete-confirm]")?.hasAttribute("disabled")).toBe(true);
  await tab.answer({ state: "refused", code: "profile_in_use", in_use: [{ pane_id: "w2:p1", title: "late-start", place: "blog", asleep: false }] });
  expect(tab.q("[data-profile-delete-dialog]")?.dataset.profileDeleteDialog).toBe("refused");
  expect(tab.q("[data-profile-in-use]")?.textContent).toContain("late-start");
  expect(tab.q('[data-profile-in-use-open="w2:p1"]')).not.toBeNull();
  expect(tab.q("[data-profiles-error]")).toBeNull();
  await tab.unmount();
});

it("closes the delete dialog once the profile is deleted", async () => {
  const tab = await mount(listed([work]));
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  await tab.answer({ values: [["A", "1"]] });
  await tab.click(tab.q("[data-profile-delete]"));
  await tab.answer({ in_use: [], projects: [] });
  await tab.click(tab.q("[data-profile-delete-confirm]"));
  await tab.answer({});
  expect(tab.q("[data-profile-delete-dialog]")).toBeNull();
  await tab.unmount();
});

it("refuses a delete while an agent runs or starts with the profile and lists it (B27)", async () => {
  const tab = await mount(listed([work]));
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  await tab.answer({ values: [["A", "1"]] });
  await tab.click(tab.q("[data-profile-delete]"));
  await tab.answer({ in_use: [{ pane_id: "w1:p1", title: "fix-bell", place: "blog", asleep: true }, { pane_id: "", title: "Claude Code", place: "", asleep: false, starting: true }], projects: [] });
  expect(tab.q("[data-profile-delete-dialog]")?.dataset.profileDeleteDialog).toBe("refused");
  expect(tab.q("[data-profile-in-use]")?.textContent).toContain("fix-bell");
  expect(tab.q("[data-profile-delete-confirm]")).toBeNull();
  // A start holding the profile has no pane yet: it says so and links nowhere.
  const starting = tab.q("[data-profile-in-use-starting]");
  expect(starting?.textContent).toContain("Starting");
  expect(starting?.querySelector("[data-profile-in-use-open]")).toBeNull();
  await tab.unmount();
});

it("starts the profile's agent in a new tab to sign in, with the start the start panel sends, and opens the start panel where there is no checkout (B10)", async () => {
  const signedOut = { ...work, id: "p-new", name: "new", login: "signed_out" as const };
  const blog = { agent_scope: emptyScope(), id: "w-blog", label: "blog", path: "/home/me/blog", device_id: "local", temporary: false, registered: true, checkouts: [{ id: "c-blog", workspace_id: "w-blog", label: "main", path: "/home/me/blog", exists: true, is_primary: true }] };
  const tab = await mount(listed([signedOut]), [blog]);
  await tab.click(tab.q('[data-profile-row="p-new"] [data-profile-action="open"]'));
  const starts = tab.events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload as Record<string, unknown>);
  expect(starts).toEqual([expect.objectContaining({ checkout_path: "/home/me/blog", provider: "claude", profile: "p-new" })]);
  expect(useStartPanel.getState().isOpen).toBe(false);
  await tab.unmount();

  const none = await mount(listed([signedOut]));
  await none.click(none.q('[data-profile-row="p-new"] [data-profile-action="open"]'));
  expect(none.events.filter((event) => event.kind === "agent_start_in_checkout")).toEqual([]);
  // On that agent and profile: a start of the default account there would sign another account in over it.
  expect(useStartPanel.getState()).toMatchObject({ isOpen: true, preset: { agent: { kind: "claude", profile: "p-new", deviceId: "local" } } });
  useStartPanel.getState().close();
  await none.unmount();
});

it("keeps the last device profiles dimmed without add or edit when its connection goes away (B30)", async () => {
  const tab = await mount(listed([work], { "claude-code": "p-work" }));
  const before = tab.all('[data-inline-profiles="claude-code"] [data-profile-row]').map((row) => row.dataset.profileRow);
  expect(before).toEqual(["default", "p-work"]);
  await act(async () => {
    const rest = useShellStore.getState().rest!;
    useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator, devices: rest.navigator!.devices!.map((row) => ({ ...row, kind: "remote", state: "unavailable" })) } } } as never);
  });
  expect(tab.all('[data-inline-profiles="claude-code"] [data-profile-row]').map((row) => row.dataset.profileRow)).toEqual(before);
  expect(tab.q('[data-inline-profiles="claude-code"]')?.className).toContain("opacity-(--opacity-dimmed)");
  expect(tab.all("[data-profile-add], [data-profile-row] button, [data-agent-switch], [data-agent-permission-select]")).toHaveLength(0);
  expect(tab.q("[data-agents-retry]")).not.toBeNull();
  expect(tab.changes()).toEqual([]);
  await tab.unmount();
});

it("keeps only profile names and the default mark when the device disconnects", async () => {
  const tab = await mount(listed([{ ...work, login: "signed_out" }], { "claude-code": "p-work" }));
  expect(tab.q('[data-profile-row="p-work"] [data-profile-state="signedOut"]')).not.toBeNull();
  await act(async () => {
    const rest = useShellStore.getState().rest!;
    useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator, devices: rest.navigator!.devices!.map((row) => ({ ...row, kind: "remote", state: "unavailable" })) } } } as never);
  });
  expect(tab.q('[data-profile-row="p-work"]')?.textContent).toContain("work");
  expect(tab.q('[data-profile-row="p-work"] [data-profile-default]')).not.toBeNull();
  expect(tab.all("[data-profile-state], [data-profile-usage]")).toHaveLength(0);
  expect(tab.changes()).toEqual([]);
  await tab.unmount();
});

it("names the account an agent came with by whose it is, marks one default, and says which row is the same account again", async () => {
  const again = { ...work, id: "p-again", name: "again" };
  const kept = listed([work, again], {}, { "claude-code": { default: { name: "me@example.com" }, "p-work": { name: "work" }, "p-again": { name: "me@example.com", same_as: "default" } } });
  const tab = await mount(kept);
  const row = (id: string) => tab.q(`[data-inline-profiles="claude-code"] [data-profile-row="${id}"]`)!;
  expect(row("default").textContent).toContain("me@example.com");
  expect(row("default").textContent).not.toContain("Original sign-in");
  expect(tab.all('[data-inline-profiles="claude-code"] [data-profile-default]').map((mark) => [mark.closest<HTMLElement>("[data-profile-row]")!.dataset.profileRow, mark.textContent])).toEqual([["default", "Default"]]);
  // A name that is the email already says whose it is once; any other says both.
  expect(row("p-work").querySelector("[data-profile-who]")).toBeNull();
  expect(row("p-again").querySelector("[data-profile-who]")?.textContent).toBe("me@example.com");
  expect(row("p-again").querySelector("[data-profile-same-as]")?.textContent).toBe("Same account as above");
  await tab.unmount();
});

it("shows what an account has left as a bar, in the warning colour once it is about to run out", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const root = createRoot(document.body.appendChild(document.createElement("div")));
  const row = (usageLeft: number) => ({ id: "p", who: null, sameAs: null, builtIn: false, name: "work", isDefault: false, account: null, program: null, envKeys: [], install: null, login: null, usageLeft, wrapperFolder: false, shares: false });
  for (const [left, low] of [[3, true], [10, true], [11, false]] as const) {
    await act(async () => root.render(<ProfileStateCell profile={row(left)} />));
    const usage = document.querySelector<HTMLElement>(`[data-profile-usage="${left}"]`)!;
    expect(usage.textContent).toBe(`${left}% left`);
    expect(usage.querySelector<HTMLElement>("[style]")?.style.width).toBe(`${left}%`);
    expect(usage.dataset.profileLow === "true").toBe(low);
    expect(usage.querySelector(".text-warning") !== null && usage.querySelector(".bg-warning") !== null).toBe(low);
  }
  await act(async () => root.unmount());
});

it("gives the keyboard to the add at the box's foot once the first account took the add out of the agent's row", async () => {
  const tab = await mount(listed());
  tab.q('[data-profile-add="claude-code"]')!.focus();
  await tab.click(tab.q('[data-profile-add="claude-code"]'));
  await tab.click(tab.q('[data-account-add-way="form"]'));
  await tab.type(tab.q("#profile-add-name"), "work");
  await tab.type(tab.q("#profile-add-account"), "~/accounts/work");
  await tab.click(tab.q("[data-profile-submit]"));
  const sent = tab.changes().at(-1)!;
  await act(async () => {
    const rest = useShellStore.getState().rest!;
    useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator, devices: [device(listed([work]))] }, status: { ...rest.status, agent_profile_answer: { request_id: sent.request_id, device_id: "local", state: "done" } } } } as never);
  });
  expect(tab.q("[data-profile-dialog='add']")).toBeNull();
  await vi.waitFor(() => expect(document.activeElement).toBe(tab.q('[data-profiles-foot="claude-code"] [data-profile-add]')));
  await tab.unmount();
});

it("offers one add for each agent that is on, and none for one that is off, whose accounts stay to open", async () => {
  const other = { ...work, id: "p-codex", kind: "codex", name: "other" };
  const on = await mount(listed([work, other]));
  // At the box's foot where there is a box, in the row where there is none.
  expect(on.all("[data-profiles-foot] [data-profile-add]").map((add) => add.dataset.profileAdd)).toEqual(["claude-code", "codex"]);
  expect(on.all("[data-agent-row] [data-profile-add]").map((add) => add.dataset.profileAdd)).toEqual(["antigravity"]);
  await on.unmount();
  document.body.innerHTML = "";

  AGENTS[1]!.enabled = false;
  const off = await mount(listed([work, other]));
  expect(off.all("[data-profile-add]").map((add) => add.dataset.profileAdd)).toEqual(["claude-code", "antigravity"]);
  expect(off.all('[data-auto-switch="codex"]')).toEqual([]);
  expect(off.q('[data-inline-profiles="codex"]')?.className).toContain("opacity-(--opacity-dimmed)");
  await off.click(off.q('[data-inline-profiles="codex"] [data-profile-row="p-codex"] button'));
  expect(off.q("[data-profile-dialog='edit']")).not.toBeNull();
  AGENTS[1]!.enabled = true;
  await off.unmount();
});

it("offers to switch accounts by itself only where a conversation can go to another account, and keeps one out of it from its dialog", async () => {
  const other = { ...work, id: "p-agy", kind: "antigravity", name: "agy" };
  const off = await mount(listed([work, other]));
  // Codex has one account, and Hide cannot carry an Antigravity conversation.
  expect(off.all("[data-auto-switch]").map((row) => row.dataset.autoSwitch)).toEqual(["claude-code"]);
  const at = (tab: typeof off) => tab.q('[data-auto-switch="claude-code"] [role="switch"]');
  expect(at(off)?.getAttribute("aria-checked")).toBe("false");
  await off.click(at(off));
  expect(off.events.at(-1)).toMatchObject({ kind: "auto_switch_set", payload: { op: "enable", agent: "claude-code", enabled: true } });
  await off.unmount();
  document.body.innerHTML = "";

  const on = await mount(listed([work]), [], { auto_switch: { agents: ["claude-code"], skipped: ["claude-code/p-work"] } });
  expect(at(on)?.getAttribute("aria-checked")).toBe("true");
  expect(on.all("[data-profile-skipped]").map((row) => row.dataset.profileSkipped)).toEqual(["p-work"]);
  await on.click(on.q('[data-profile-row="default"] button'));
  const switchedTo = on.q("[data-profile-switched-to='default'] [role='switch']");
  expect(switchedTo?.getAttribute("aria-checked")).toBe("true");
  await on.click(switchedTo);
  expect(on.events.at(-1)).toMatchObject({ kind: "auto_switch_set", payload: { op: "skip", agent: "claude-code", profile: "default", skipped: true } });
  await on.unmount();
});

it("names a new account of an agent that signs in on its own screen, adds it in a place its machine makes, and opens the agent there", async () => {
  AGENTS.push(agent("opencode", "OpenCode"));
  const blog = { agent_scope: emptyScope(), id: "w-blog", label: "blog", path: "/home/me/blog", device_id: "local", temporary: false, registered: true, checkouts: [{ id: "c-blog", workspace_id: "w-blog", label: "main", path: "/home/me/blog", exists: true, is_primary: true }] };
  const tab = await mount(listed(), [blog]);
  const starts = () => tab.events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload as Record<string, unknown>);
  await tab.click(tab.q('[data-profile-add="opencode"]'));
  expect(tab.q('[data-account-add-way="browser"]')).toBeNull();
  await tab.click(tab.q('[data-account-add-way="open"]'));
  expect(tab.q("[data-account-open-types]")?.textContent).toBe("/connect");
  expect((tab.q("[data-profile-submit]") as HTMLButtonElement).disabled).toBe(true);
  await tab.type(tab.q("#account-open-name"), "Work");
  await tab.click(tab.q("[data-profile-submit]"));
  expect(tab.changes().at(-1)?.change).toEqual({ op: "add", kind: "opencode", name: "Work", account: null, program: null, env: [], new_account: true });
  // A name in use is refused under its field, and nothing opens.
  await tab.answer({ state: "refused", code: "profile_refused", field: "name", reason: "name_taken" });
  expect(tab.q("[data-account-sign-in='open']")?.textContent).toContain("This agent already has a profile with this name.");
  expect(starts()).toEqual([]);
  await tab.type(tab.q("#account-open-name"), "Work 2");
  await tab.click(tab.q("[data-profile-submit]"));
  await tab.answer({ added: "p-new" });
  expect(tab.q("[data-account-sign-in]")).toBeNull();
  expect(starts()).toEqual([expect.objectContaining({ checkout_path: "/home/me/blog", provider: "opencode", profile: "p-new" })]);
  expect(tab.signIns()).toEqual([]);
  await tab.unmount();
  AGENTS.pop();
});

it("signs a new account in in the browser, offers its email as the name, and adds it", async () => {
  const tab = await mount(listed(), [], { auto_switch: { agents: ["claude-code"], skipped: [] } });
  await tab.click(tab.q('[data-profile-add="claude-code"]'));
  await tab.click(tab.q('[data-account-add-way="browser"]'));
  expect(tab.signIns()).toMatchObject([{ op: "start", device_id: "local", agent: "claude-code", away: false }]);
  expect(tab.q("[data-account-sign-in='waiting']")).not.toBeNull();
  expect(tab.q("[data-account-sign-in-copy]")).toBeNull();
  await tab.signedIn({ address: "https://sign.in/here" });
  expect(tab.q("[data-account-sign-in-copy]")).not.toBeNull();

  await tab.signedIn({ state: "signed_in", folder: "/accounts/new", who: "me@example.invalid" });
  expect(tab.q("[data-account-sign-in-who]")?.textContent).toContain("Signed in as me@example.invalid");
  expect((tab.q("#account-sign-in-name") as HTMLInputElement).value).toBe("me@example.invalid");
  expect(document.activeElement?.id).toBe("account-sign-in-name");
  await tab.click(tab.q('[data-profile-switched-to="new"] [role="switch"]'));
  await tab.click(tab.q("[data-profile-submit]"));
  const add = { op: "add", kind: "claude-code", name: "me@example.invalid", account: "/accounts/new", program: null, env: [], shares: true };
  expect(tab.changes().at(-1)?.change).toEqual(add);
  // The name is refused under its field, and typed anew.
  await tab.answer({ state: "refused", code: "profile_refused", field: "name", reason: "name_taken" });
  expect(tab.q("[data-account-sign-in='named']")?.textContent).toContain("This agent already has a profile with this name.");
  await tab.type(tab.q("#account-sign-in-name"), "Personal 2");
  await tab.click(tab.q('[data-profile-shares="new"] [role="switch"]'));
  await tab.click(tab.q("[data-profile-submit]"));
  expect(tab.changes().at(-1)?.change).toEqual({ ...add, name: "Personal 2", shares: false });
  await tab.answer({ added: "p-new" });
  expect(tab.q("[data-account-sign-in]")).toBeNull();
  expect(tab.events.at(-1)).toMatchObject({ kind: "auto_switch_set", payload: { op: "skip", agent: "claude-code", profile: "p-new", skipped: true } });
  expect(tab.signIns()).toHaveLength(1);
  await tab.unmount();
});

it("shares the default account's rules and skills from an account's dialog, and only where an account can", async () => {
  const agy = { ...work, id: "p-agy", kind: "antigravity", name: "agy", account: null };
  const tab = await mount(listed([{ ...work, shares: true }, agy]));
  await tab.click(tab.q('[data-profile-row="p-work"] button'));
  await tab.answer({ values: [["A", "1"]] });
  const at = tab.q('[data-profile-shares="p-work"] [role="switch"]');
  expect(at?.getAttribute("aria-checked")).toBe("true");
  await tab.click(at);
  expect(tab.changes().at(-1)?.change).toEqual({ op: "share", id: "p-work", on: false });
  await tab.unmount();

  const other = await mount(listed([agy]));
  await other.click(other.q('[data-profile-row="p-agy"] button'));
  expect(other.q("[data-profile-dialog]")).not.toBeNull();
  expect(other.q("[data-profile-shares]")).toBeNull();
  await other.unmount();
});

it("signs a device's account in with the page opened here, and a code to paste or to type", async () => {
  const studio = { ...device(listed()), id: "studio", label: "Studio", kind: "remote", state: "ready" } as Device;
  const tab = await mount(listed(), [], {}, [studio]);
  const opened = vi.spyOn(window, "open").mockReturnValue(null);
  await tab.click(tab.q('[data-agents-machine="studio"]'));
  await tab.click(tab.q('[data-profile-add="claude-code"]'));
  await tab.click(tab.q('[data-account-add-way="browser"]'));
  expect(tab.signIns()).toMatchObject([{ op: "start", device_id: "studio", agent: "claude-code" }]);
  expect(tab.q("[data-account-sign-in-machine]")?.textContent).toBe("Studio");
  expect(tab.q("[data-account-sign-in='waiting']")?.textContent).toContain("Getting the sign-in page");

  await tab.signedIn({ address: "https://sign.in/other", elsewhere: "paste_code" });
  await tab.click(tab.q("[data-account-sign-in-open]"));
  expect(opened).toHaveBeenCalledWith("https://sign.in/other", "_blank", "noopener,noreferrer");
  await tab.type(tab.q("[data-account-sign-in-code]"), "code#state");
  await tab.click(tab.q("[data-account-sign-in-check]"));
  expect(tab.signIns().at(-1)).toMatchObject({ op: "code", code: "code#state" });
  await tab.signedIn({ address: "https://sign.in/other", elsewhere: "paste_code", state: "checking" });
  expect(tab.q("[data-account-sign-in-code]")).toBeNull();
  // One that did not arrive is still there to send again.
  await tab.signedIn({ address: "https://sign.in/other", elsewhere: "paste_code", code: "code_unsent" });
  expect(tab.q("[data-account-sign-in='waiting']")?.textContent).toContain("The code did not arrive. Paste it again.");
  expect((tab.q("[data-account-sign-in-code]") as HTMLInputElement).value).toBe("code#state");
  await tab.signedIn({ state: "failed", code: "code_refused" });
  expect(tab.q("[data-account-sign-in-failed='code_refused']")).not.toBeNull();
  await tab.click(tab.q("[data-account-sign-in-back]"));

  await tab.click(tab.q('[data-profile-add="codex"]'));
  await tab.click(tab.q('[data-account-add-way="browser"]'));
  await tab.signedIn({ address: "https://sign.in/device", elsewhere: "type_code", page_code: "ABCD-12345" });
  expect(tab.q("[data-account-sign-in-page-code]")?.textContent).toBe("ABCD-12345");
  expect(tab.q("[data-account-sign-in-code]")).toBeNull();
  // The code's own copy, and the address for a private window.
  expect(document.querySelectorAll("[data-account-sign-in-copy]")).toHaveLength(2);
  await tab.click(tab.q("[data-account-sign-in-open]"));
  expect(opened).toHaveBeenLastCalledWith("https://sign.in/device", "_blank", "noopener,noreferrer");
  opened.mockRestore();
  await tab.unmount();
});

it("signs this machine's account in the same way from a window at another computer", async () => {
  window.location.hash = "#node=laptop";
  const tab = await mount(listed());
  await tab.click(tab.q('[data-profile-add="claude-code"]'));
  await tab.click(tab.q('[data-account-add-way="browser"]'));
  expect(tab.signIns()).toMatchObject([{ op: "start", device_id: "local", away: true }]);
  expect(tab.q("[data-account-sign-in-machine]")).not.toBeNull();
  await tab.signedIn({ state: "failed", code: "not_installed" });
  expect(tab.q("[data-account-sign-in-failed]")?.textContent).toContain(tab.q("[data-account-sign-in-machine]")!.textContent!);
  await tab.unmount();
  window.location.hash = "";
});

it("names the account the machine has already, says why nobody signed in, and ends what it leaves", async () => {
  const tab = await mount(listed([work]));
  await tab.click(tab.q('[data-profile-add="claude-code"]'));
  await tab.click(tab.q('[data-account-add-way="browser"]'));
  await tab.signedIn({ state: "same_account", profile: "p-work", who: "me@example.invalid" });
  expect(tab.q("[data-account-sign-in='same']")?.textContent).toContain("me@example.invalid is already here as work");
  await tab.click(tab.q("[data-account-sign-in-again]"));
  expect(tab.signIns().map((event) => event.op)).toEqual(["start", "start"]);
  expect(tab.q("[data-account-sign-in='waiting']")).not.toBeNull();
  await tab.signedIn({ state: "failed", code: "refused" });
  expect(tab.q("[data-account-sign-in-failed='refused']")?.textContent).toBe("Claude Code did not finish the sign-in. No account was added.");
  // Another window's start takes the slot: this one says it stopped.
  await tab.click(tab.q("[data-account-sign-in-again]"));
  await tab.signedIn({});
  await tab.signedIn(null);
  expect(tab.q("[data-account-sign-in-failed='other']")).not.toBeNull();
  // Back ends it and offers the two ways again.
  await tab.click(tab.q("[data-account-sign-in-back]"));
  expect(tab.q("[data-account-sign-in='choose']")).not.toBeNull();
  expect(tab.signIns().at(-1)?.op).toBe("end");
  // Leaving Settings ends one that waits.
  await tab.click(tab.q('[data-profile-add="claude-code"]'));
  await tab.click(tab.q('[data-account-add-way="browser"]'));
  const waits = tab.signIns().at(-1)!;
  await tab.unmount();
  expect(tab.signIns().at(-1)).toEqual({ op: "end", request_id: waits.request_id });
});
