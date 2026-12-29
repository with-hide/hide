// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { GITLAB } from "./gallery/PrCardScene";
import { HideAiTool } from "./HideAiTool";
import { clientI18n } from "./i18n/translator";
import type { BackgroundAi, DeskSection, ProjectSuggestions, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { ToolRail } from "./Tools";
import { useUiStore } from "./ui";
import { emptyScope } from "../test/legacyAgentScope";
import { suggestionRow, suggestionsProject } from "../test/suggestionsProject";
import type { DispatchFn } from "./ws";

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());
Element.prototype.scrollIntoView = () => {};

// The front checkout `c` belongs to Project `p` (PRD hide-ai-suggestions B1-B19).
const rest = {
  navigator: {
    focused_device_id: "local", focused_checkout_id: "c", focused_workspace_id: "p",
    devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }],
    workspaces: [{ id: "p", label: "herdr-ide", device_id: "local", agent_scope: emptyScope(), checkouts: [{ id: "c", workspace_id: "p", path: "/p", label: "main", tabs: [], active_tab_id: null, strip: [] }] }],
  },
  status: {
    background_ai: { enabled: true, provider: "claude", chosen: true, unavailable_reason: null, providers: [{ id: "claude", label: "Claude Code", agent: "claude-code" }, { id: "codex", label: "Codex", agent: "codex" }], refusal: null },
  },
} as unknown as SnapshotRest;

describe("the Hide AI tool", () => {
  let container: HTMLDivElement;
  let root: Root;
  let saved: ReturnType<typeof useShellStore.getState>;
  let savedUi: ReturnType<typeof useUiStore.getState>;
  let events: Parameters<DispatchFn>[0][];

  beforeEach(async () => {
    saved = useShellStore.getState();
    savedUi = useUiStore.getState();
    // Most of these read the 제안 tab; the tool itself opens on Memory.
    useUiStore.getState().showHideAiTab("suggestions");
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    events = [];
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    await act(async () => { await clientI18n.changeLanguage("en"); });
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(saved, true);
    useUiStore.setState(savedUi, true);
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  async function render(project: ProjectSuggestions | null, backgroundAi = rest.status!.background_ai) {
    const actions = createActions((event) => { events.push(event); return true; });
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: { ...rest, status: { ...rest.status, background_ai: backgroundAi } } as SnapshotRest, memory: { project: null }, suggestions: { project } });
      root.render(<TooltipProvider><ToolRail actions={actions} /><HideAiTool actions={actions} /></TooltipProvider>);
    });
  }
  const sent = (kind: string) => events.filter((event) => event.kind === kind).map((event) => event.payload);
  const q = (selector: string) => document.body.querySelector<HTMLElement>(selector);
  const click = async (selector: string) => {
    const element = q(selector);
    if (!element) throw new Error(`missing ${selector}`);
    await act(async () => element.click());
  };
  /** Radix opens its menus and popovers on a pointer press, not a synthetic click. */
  const press = async (selector: string) => {
    const element = q(selector);
    if (!element) throw new Error(`missing ${selector}`);
    await act(async () => {
      // jsdom has no PointerEvent; Radix reads only the button and the modifier keys.
      element.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      element.click();
    });
  };

  it("reads until the core answers for the front Project, then counts each tab and the rail as the core does (B1)", async () => {
    await render(suggestionsProject({ workspace_id: "another" }));
    expect(q("[data-hide-ai-tool]")?.getAttribute("data-hide-ai")).toBe("loading");
    expect(container.textContent).toContain("Reading");
    await render(suggestionsProject({ rows: [suggestionRow("s1"), suggestionRow("s2")], counts: { suggestions: 2, rail: 3 } }));
    expect(q("[data-hide-ai-tool]")?.textContent).toContain("Hide AI· herdr-ide");
    expect(q('[data-hide-ai-tool-tab="suggestions"] [data-hide-ai-tool-tab-count]')?.textContent).toBe("2");
    expect(q('[data-hide-ai-tool-tab="memory"] [data-hide-ai-tool-tab-count]')?.textContent).toBe("1");
    expect(q('[data-lane-tool="memory"] [data-lane-todo-count]')?.textContent).toBe("3");
    expect(q('[data-lane-tool="memory"] svg.lucide-brain')).not.toBeNull();
    expect(q('[data-lane-tool="memory"]')?.getAttribute("aria-label")).toBe("Hide AI");
    await render(suggestionsProject({ counts: { suggestions: 0, rail: 0 } }));
    expect(q("[data-hide-ai-tool-tab-count]")).toBeNull();
    expect(q('[data-lane-tool="memory"] [data-lane-todo-count]')).toBeNull();
  });

  it("says what Memory does and sends before anything of it, until the operator answers here or in the corner", async () => {
    const untold = { ...rest.status!.background_ai!, memory: true, memory_notice: true } as BackgroundAi;
    await render(suggestionsProject(), untold);
    expect(q("[data-memory-intro]")?.textContent).toContain("your global ones included, go to your own Claude Code login");
    expect(q("[data-hide-ai-tool-tab]")).toBeNull();
    await click('[data-memory-intro-answer="keep"]');
    await click('[data-memory-intro-answer="off"]');
    expect(sent("ai_settings")).toEqual([{ memory: true }, { memory: false }]);

    useUiStore.setState({ hideAiTab: useUiStore.getInitialState().hideAiTab });
    await render(suggestionsProject(), { ...untold, memory_notice: false });
    expect(q("[data-memory-intro]")).toBeNull();
    expect([...document.body.querySelectorAll("[data-hide-ai-tool-tab]")].map((tab) => tab.getAttribute("data-hide-ai-tool-tab"))).toEqual(["memory", "suggestions"]);
    expect(q('[data-hide-ai-tool-tab="memory"]')?.getAttribute("aria-selected")).toBe("true");
  });

  it("holds this project's Memory switch while Memory is off for every project, Memory standing before suggestions", async () => {
    await render(suggestionsProject(), { ...rest.status!.background_ai!, memory: false, memory_notice: false } as BackgroundAi);
    await press("[data-hide-ai-settings-open]");
    const groups = [...document.body.querySelectorAll("[data-hide-ai-settings-group]")].map((group) => group.getAttribute("data-hide-ai-settings-group"));
    expect(groups).toEqual(["memory", "suggestions"]);
    expect(q('[data-hide-ai-group-switch="memory"]')?.hasAttribute("disabled")).toBe(true);
    expect(q('[data-hide-ai-group-switch="memory"]')?.getAttribute("aria-checked")).toBe("false");
  });

  it("turns all of Hide AI off from the head, and with it off shows one line and nothing to count (B3)", async () => {
    await render(suggestionsProject());
    await click("[data-hide-ai-switch]");
    expect(sent("hide_ai_switch")).toEqual([{ workspace_id: "p", on: false }]);
    await render(suggestionsProject({ enabled: false, status: "off", rows: [suggestionRow("s1")] }));
    expect(q("[data-hide-ai-off]")?.textContent).toContain("Hide AI is off");
    // Off, the owl says what each tab gives once it is on.
    expect([...document.querySelectorAll("[data-hide-ai-explainer-group]")].map((group) => group.getAttribute("data-hide-ai-explainer-group"))).toEqual(["Memory", "Suggestions"]);
    expect(q('[data-hide-ai-explainer-group="Memory"]')?.textContent).toContain("Every agent uses the same memories");
    expect(q('[role="tablist"]')).toBeNull();
    expect(q("[data-suggestion]")).toBeNull();
    await click("[data-hide-ai-switch]");
    expect(sent("hide_ai_switch").at(-1)).toEqual({ workspace_id: "p", on: true });
  });

  it("says once, on the first open, that investigating uses the subscription and what is sent (B3)", async () => {
    await render(suggestionsProject({ intro_seen: false }));
    expect(q("[data-hide-ai-intro]")?.textContent).toContain("uses your own subscription");
    expect(sent("suggestions_intro_seen")).toEqual([{}]);
    // The core marks it seen; the open tab keeps the line until it closes.
    await render(suggestionsProject({ intro_seen: true }));
    expect(q("[data-hide-ai-intro]")).not.toBeNull();
    expect(sent("suggestions_intro_seen")).toHaveLength(1);
    await act(async () => root.unmount());
    root = createRoot(container);
    await render(suggestionsProject({ intro_seen: true }));
    expect(q("[data-hide-ai-intro]")).toBeNull();
  });

  it("draws the tab's state in one line, and 조사 중 or 조사 못 함 in the head with the rows as they were (B17, D-35)", async () => {
    await render(suggestionsProject({ status: "first_run_pending" }));
    expect(q("[data-suggestions-status] [data-hide-ai-explainer-title]")?.textContent).toBe("First investigation the next time you open Hide");
    // With nothing open, the owl says what the tab does in three steps.
    expect([...document.querySelectorAll("[data-suggestions-status] li")].map((step) => step.textContent)).toEqual([
      "Finds where agents keep getting stuck in sessions and PR reviews",
      "Suggests how to stop the same mistakes",
      "Pick one and the fix waits on a branch for you to merge, so agents get smarter on their own",
    ]);
    await render(suggestionsProject({ status: "investigating", rows: [suggestionRow("s1")] }));
    expect(q("[data-hide-ai-investigating]")?.textContent).toBe("Investigating");
    expect(q("[data-suggestions-status]")).toBeNull();
    expect(q('[data-suggestion="s1"]')).not.toBeNull();
    // A run that could not investigate says so quietly in the head and keeps the rows (D-35).
    await render(suggestionsProject({ status: "not_investigated", rows: [suggestionRow("s1")] }));
    expect(q("[data-hide-ai-not-investigated]")?.textContent).toBe("Couldn't investigate");
    expect(q("[data-hide-ai-investigating]")).toBeNull();
    expect(q("[data-suggestions-status]")).toBeNull();
    expect(q('[data-suggestion="s1"]')).not.toBeNull();
    await render(suggestionsProject({ status: "none_today" }));
    expect(q("[data-hide-ai-not-investigated]")).toBeNull();
    expect(q('[data-suggestions-status="none_today"]')?.textContent).toBe("No suggestions right nowWhen one comes up, it waits here, one at a time");
    await render(suggestionsProject({ status: "off", rows: [suggestionRow("s1")] }));
    expect(q("[data-suggestion]")).toBeNull();
    // Suggestions off: the owl says what they give, with 켜기 under it.
    expect(q("[data-suggestions-status] [data-hide-ai-explainer-title]")?.textContent).toBe("Suggestions are off");
    expect(q("[data-suggestions-status]")?.textContent).toContain("Suggests how to stop the same mistakes");
    await click("[data-suggestions-turn-on]");
    expect(sent("suggestion_settings")).toEqual([{ workspace_id: "p", suggestions_enabled: true }]);
  });

  it("shows 고칠 것 above a new suggestion's fix or issue, with 넘어가기 beside it and beside GitHub connection needed (B10, B14, B16, B18)", async () => {
    await render(suggestionsProject({ rows: [
      suggestionRow("s1"),
      suggestionRow("s2", { outcome: "issue" }),
      suggestionRow("s3", { outcome: "issue", hold: "github_needed" }),
      suggestionRow("s4", { discomfort: null, basis: { signal: "failed_tool", tag: "cargo test" } }),
      suggestionRow("s5", { outcome: "issue", fix: null }),
      suggestionRow("s6", { returned_after_skip: true }),
    ] }));
    // The first is the card: the problem, why, what is better after, and one press.
    expect([...document.querySelectorAll("[data-suggestion-card]")].map((card) => card.getAttribute("data-suggestion"))).toEqual(["s1"]);
    expect(q('[data-suggestion="s1"] [data-suggestion-cause]')?.textContent).toBe("cause s1");
    expect(q('[data-suggestion="s1"] [data-suggestion-better]')?.textContent).toBe("fix s1");
    expect(q('[data-suggestion="s1"] [data-suggestion-apply]')?.textContent).toBe("Fix it");
    expect(q('[data-suggestion="s1"] [data-suggestion-hint="fix"]')?.textContent).toContain("on its own branch");
    // Any other stays a row under 고를 것.
    expect(q('[data-suggestion="s6"] [data-suggestion-mark]')?.getAttribute("data-suggestion-mark")).toBe("new");
    expect(q('[data-suggestion="s6"]')?.textContent).toContain("Missed · cause s6");
    expect(q('[data-suggestion="s6"] [data-suggestion-apply]')?.textContent).toBe("Fix the docs");
    expect(q('[data-suggestion="s2"] [data-suggestion-apply]')?.textContent).toBe("Leave it as an issue");
    // An issue says why it becomes one: in the core's words, else in Hide's.
    expect(q('[data-suggestion-fix="s2"]')?.textContent).toBe("Fixfix s2");
    expect(q('[data-suggestion-fix="s5"]')?.textContent).toBe("FixThe docs can't fix this. Leaves an issue with the CI record");
    expect(q('[data-suggestion="s3"] [data-suggestion-apply]')).toBeNull();
    expect(q('[data-suggestion="s3"] [data-suggestion-github-needed]')?.textContent).toBe("GitHub connection needed");
    // 넘어가기 is a button on every choice, ⋯ is gone.
    expect([...document.body.querySelectorAll("[data-suggestion-dismiss]")].map((button) => button.textContent)).toEqual(Array(6).fill("Skip"));
    expect(q("[data-suggestion-more]")).toBeNull();
    // A line the grouping wrote alone is named by its signal and tag.
    expect(q('[data-suggestion="s4"]')?.textContent).toContain("The same command keeps failing: cargo test");
    expect(q('[data-suggestion="s6"] [data-suggestion-returned]')?.textContent).toBe("Skipped, but it came back");
    expect(q('[data-suggestion="s6"] [data-suggestion-returned]')?.className).toContain("text-warning");
    expect(q('[data-suggestion="s1"] [data-suggestion-returned]')).toBeNull();
    await click('[data-suggestion="s1"] [data-suggestion-apply]');
    await click('[data-suggestion-dismiss="s3"]');
    expect(sent("suggestion_action")).toEqual([
      { workspace_id: "p", id: "s1", action: "apply" },
      { workspace_id: "p", id: "s3", action: "dismiss" },
    ]);
  });

  it("opens a row in place to its evidence, dimming evidence that is gone, with 고칠 것 once above the buttons (B10)", async () => {
    const at = Date.now();
    await render(suggestionsProject({ rows: [suggestionRow("s1", { evidence: [
      { kind: "session", signal: "correction", improvement: null, agent: "claude", session_id: "abc", pr_number: null, url: null, at_unix_ms: at, gone: false, reference: null, given: null, excerpt: null, unreadable: false },
      { kind: "pr", signal: "check_failed", improvement: null, agent: null, session_id: null, pr_number: 924, url: "https://github.com/acme/one/pull/924", at_unix_ms: at, gone: false, reference: null, given: null, excerpt: null, unreadable: false },
      { kind: "session", signal: "failed_tool", improvement: null, agent: "codex", session_id: "old", pr_number: null, url: null, at_unix_ms: at, gone: true, reference: null, given: null, excerpt: null, unreadable: false },
    ] })] }));
    expect(q("[data-suggestion-detail]")).toBeNull();
    await click('[data-suggestion-toggle="s1"]');
    expect(useUiStore.getState().openSuggestion).toBe("s1");
    expect(q('[data-suggestion-detail="s1"]')?.textContent).not.toContain("fix s1");
    expect(q('[data-suggestion-better]')?.textContent).toBe("fix s1");
    const evidence = [...document.body.querySelectorAll<HTMLButtonElement>("[data-suggestion-evidence]")];
    expect(evidence.map((button) => button.disabled)).toEqual([false, false, true]);
    expect(evidence[2]?.className).toContain("opacity-(--opacity-dimmed)");
    expect(evidence[1]?.textContent).toContain(`PR ${"#"}924 · Same CI failure`);
    // A pull request the catalog does not list opens at its address.
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    await act(async () => evidence[1]!.click());
    expect(open).toHaveBeenCalledWith("https://github.com/acme/one/pull/924", "_blank", "noopener,noreferrer");
    await act(async () => evidence[2]!.click());
    expect(open).toHaveBeenCalledTimes(1);
  });

  // PRD bot-thread-analysis D-10, B15, B17: a Hide Bot thread's evidence names its thread by the chip, the bot's face and
  // `<bot name> #n`, which opens the thread at the item of its words; a thread deleted since dims it and opens nothing.
  it("names a bot thread's evidence by its thread chip, which opens the thread at its item", async () => {
    const at = Date.now();
    useShellStore.setState({ desk: { settings: { enabled: true }, bots: [{ id: "jekyll", default: false, name: "지킬", look: { animal: "fox", color: "teal" }, photo: null }] } as unknown as DeskSection });
    await render(suggestionsProject({ rows: [suggestionRow("s1", { evidence: [
      { kind: "session", signal: "correction", improvement: null, agent: "hide-bot", session_id: "81", pr_number: null, url: null, at_unix_ms: at, gone: false, thread: { bot: "jekyll", bot_name: "지킬", number: 81, item: 12 }, reference: null, given: null, excerpt: null, unreadable: false },
      { kind: "session", signal: "correction", improvement: null, agent: "hide-bot", session_id: "75", pr_number: null, url: null, at_unix_ms: at, gone: false, thread: { bot: "jekyll", bot_name: "지킬", number: 75, item: 3, gone: true }, reference: null, given: null, excerpt: null, unreadable: false },
      { kind: "session", signal: "failed_tool", improvement: null, agent: "codex", session_id: "c", pr_number: null, url: null, at_unix_ms: at, gone: false, reference: null, given: null, excerpt: null, unreadable: false },
    ] })] }));
    await click('[data-suggestion-toggle="s1"]');
    const rows = [...document.body.querySelectorAll<HTMLElement>("[data-suggestion-evidence]")];
    expect(rows.map((row) => row.getAttribute("data-suggestion-evidence"))).toEqual(["thread", "thread", "session"]);
    const chips = rows.slice(0, 2).map((row) => row.querySelector<HTMLButtonElement>("[data-pane-thread]")!);
    expect(chips.map((chip) => chip.textContent)).toEqual(["지킬#81", "지킬#75"]);
    expect(rows[0]?.textContent).toContain("My corrections");
    expect(rows[1]?.getAttribute("data-suggestion-evidence-gone")).toBe("true");
    expect(chips[1]!.className).toContain("opacity-(--opacity-dimmed)");
    await act(async () => chips[1]!.click());
    expect(useUiStore.getState().deskRoom.thread).not.toBe(75);
    await act(async () => chips[0]!.click());
    expect(useUiStore.getState().deskRoom).toMatchObject({ bot: "jekyll", thread: 81, seek: { thread: 81, item: 12 } });
  });

  it("names each improvement's kind on its evidence row in place of the signal (B25)", async () => {
    const at = Date.now();
    await render(suggestionsProject({ rows: [suggestionRow("s1", { basis: { signal: "improvement", tag: "the port rule is written nowhere" }, discomfort: null, evidence: [
      { kind: "session", signal: "improvement", improvement: "no_doc", agent: "claude", session_id: "a", pr_number: null, url: null, at_unix_ms: at, gone: false, reference: null, given: null, excerpt: null, unreadable: false },
      { kind: "session", signal: "improvement", improvement: "searched_again", agent: "codex", session_id: "b", pr_number: null, url: null, at_unix_ms: at, gone: false, reference: null, given: null, excerpt: null, unreadable: false },
      { kind: "session", signal: "failed_tool", improvement: null, agent: "codex", session_id: "c", pr_number: null, url: null, at_unix_ms: at, gone: false, reference: null, given: null, excerpt: null, unreadable: false },
    ] })] }));
    expect(q('[data-suggestion="s1"]')?.textContent).toContain("Agents keep losing time the same way: the port rule is written nowhere");
    await click('[data-suggestion-toggle="s1"]');
    const evidence = [...document.body.querySelectorAll<HTMLButtonElement>("[data-suggestion-evidence]")];
    expect(evidence.map((button) => button.querySelector("[data-suggestion-evidence-improvement]")?.textContent ?? null)).toEqual(["No doc", "Searched again", null]);
    expect(evidence[0]?.textContent).not.toContain("Things to improve");
    expect(evidence[2]?.textContent).toContain("Session · Failed commands and tools");
  });

  it("marks a row being applied by whose turn it is, and offers 다시 시도 and 넘어가기 when it failed (B11, B12, B13)", async () => {
    const started = Date.now() - 120_000;
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", { group: "applying", state: "hide_ai_working", auto: true, attempt: { phase: "working", started_at_unix_ms: started, pr_number: null, url: null, agent_pane: null, failure: null, reference: null, branch: null, purpose: "pr" } }),
      suggestionRow("s2", { group: "applying", state: "my_turn", attempt: { phase: "pr_open", started_at_unix_ms: started, pr_number: 1711, url: "https://github.com/acme/one/pull/1711", agent_pane: null, failure: null, reference: null, branch: null, purpose: "pr" } }),
      suggestionRow("s3", { group: "applying", state: "my_turn", attempt: { phase: "ci_failed", started_at_unix_ms: started, pr_number: 1712, url: "https://github.com/acme/one/pull/1712", agent_pane: null, failure: null, reference: null, branch: null, purpose: "pr" } }),
      suggestionRow("s4", { group: "applying", state: "my_turn", attempt: { phase: "failed", started_at_unix_ms: started, pr_number: null, url: null, agent_pane: null, failure: "agent_not_started", reference: null, branch: null, purpose: "pr" } }),
    ] }));
    const working = q('[data-suggestion="s1"]');
    expect(working?.querySelector("[data-suggestion-mark]")?.getAttribute("data-suggestion-mark")).toBe("working");
    expect(working?.querySelector("[data-suggestion-attempt]")?.textContent).toContain("Making PR");
    expect(working?.querySelector("[data-suggestion-auto]")?.textContent).toBe("Auto");
    expect(working?.querySelector(".opacity-\\(--opacity-dimmed\\)")).not.toBeNull();
    expect(q('[data-suggestion="s2"] [data-suggestion-mark]')?.getAttribute("data-suggestion-mark")).toBe("my_turn");
    expect(q('[data-suggestion="s2"] [data-suggestion-attempt]')?.textContent).toContain(`PR ${"#"}1711 review`);
    expect(q('[data-suggestion="s2"] [data-suggestion-retry]')).toBeNull();
    expect(q('[data-suggestion="s3"] [data-suggestion-attempt]')?.textContent).toContain("CI failed");
    expect(q('[data-suggestion="s4"] [data-suggestion-attempt]')?.textContent).toContain("The agent didn't start");
    await click('[data-suggestion-retry="s3"]');
    await click('[data-suggestion="s4"] [data-suggestion-dismiss="s4"]');
    expect(sent("suggestion_action")).toEqual([
      { workspace_id: "p", id: "s3", action: "retry" },
      { workspace_id: "p", id: "s4", action: "dismiss" },
    ]);
  });

  it("words a start Memory refused by its code, and shows the core's sentence only under a code it has no words for", async () => {
    const refused = (failure: string) => ({ source: "memory" as const, group: "choose" as const, state: "my_turn" as const, cause: "Wait for the pending Memory change to finish",
      attempt: { phase: "failed" as const, started_at_unix_ms: 1, pr_number: null, url: null, agent_pane: null, failure, purpose: "branch" as const, reference: null, branch: null } });
    await render(suggestionsProject({ rows: [suggestionRow("m1", refused("action_busy")), suggestionRow("m2", refused("not_started"))] }));
    expect(q('[data-suggestion="m1"] [data-suggestion-attempt]')?.textContent).toContain("Didn't start · press again when the other Memory change ends");
    expect(q('[data-suggestion="m1"] [data-suggestion-failure-detail]')).toBeNull();
    expect(q('[data-suggestion="m2"] [data-suggestion-attempt]')?.textContent).toContain("Didn't start");
    expect(q('[data-suggestion="m2"] [data-suggestion-failure-detail]')?.textContent).toBe("Wait for the pending Memory change to finish");
    expect(q('[data-suggestion-retry="m1"]')).not.toBeNull();
  });

  /** A ready branch as the core sends it, under 고를 것 as the operator's turn (PRD hide-ai-branch-first-apply B3). */
  const ready = (failure: string | null, files = 2, push: "allowed" | "pr_only" | "unknown" = "allowed", base: { base_unpushed?: number | null; moved_to?: string | null; base_unsaved?: string[]; agent_pane?: string | null } = {}) => ({
    group: "choose" as const,
    state: "my_turn" as const,
    attempt: {
      phase: "ready" as const, started_at_unix_ms: 1, pr_number: null, url: null, agent_pane: base.agent_pane ?? null, failure, purpose: "branch" as const, reference: null,
      branch: { name: "hide-suggestion-s1-x", base: "main", checkout: "/wt", files: [{ path: "AGENTS.md", added: 4, removed: 1, binary: false }, { path: "docs/a.md", added: 2, removed: 0, binary: false }].slice(0, files), files_total: files, added: 6, removed: 1, push, base_unpushed: base.base_unpushed ?? null, moved_to: base.moved_to ?? null, base_unsaved: base.base_unsaved ?? [] },
    },
  });

  it("offers a ready branch a PR, and a merge and push only while GitHub's base takes one, where GitHub is connected, and opens its card, or its one file's diff, as a card tab on a desk (hide-ai-branch-first-apply B3, B4, B6-B10)", async () => {
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", ready(null)),
      suggestionRow("s2", ready(null, 1)),
      suggestionRow("s3", ready("merge_dirty")),
      suggestionRow("s4", ready("merge_conflict")),
      suggestionRow("s5", { group: "applying", state: "hide_ai_working", attempt: { phase: "working", started_at_unix_ms: Date.now(), pr_number: null, url: null, agent_pane: null, failure: null, purpose: "branch", reference: null, branch: null } }),
      suggestionRow("s6", { group: "choose", state: "my_turn", attempt: { phase: "failed", started_at_unix_ms: 1, pr_number: null, url: null, agent_pane: null, failure: "no_change", purpose: "branch", reference: null, branch: null } }),
      suggestionRow("m7", { source: "memory", memory_cards: [7, 9, 12], ...ready(null) }),
      suggestionRow("s7", ready(null, 2, "pr_only")),
      suggestionRow("s8", ready(null, 2, "unknown")),
      suggestionRow("s9", ready("push_refused")),
    ] }));
    expect(q('[data-suggestion-merge="m7"]')).toBeNull();
    expect(q('[data-suggestion-open-pr="m7"]')?.textContent).toBe("Open a PR");
    expect(q('[data-suggestion-merge-push="m7"]')?.textContent).toBe("Merge and push to main");
    expect(q('[data-suggestion-merge-push="s7"]')).toBeNull();
    expect(q('[data-suggestion-pr-only="s7"]')?.textContent).toBe("This repository takes PRs only");
    expect(q('[data-suggestion-open-pr="s7"]')).not.toBeNull();
    expect(q('[data-suggestion-merge-push="s8"]')).toBeNull();
    expect(q('[data-suggestion-pr-only="s8"]')).toBeNull();
    expect(q('[data-suggestion-open-pr="s8"]')).not.toBeNull();
    expect(q('[data-suggestion="s9"] [data-suggestion-attempt]')?.textContent).toBe("Couldn't push · GitHub did not take the push, so the merge was put back");
    expect(q('[data-suggestion-merge-push="s9"]')).toBeNull();
    expect(q('[data-suggestion-open-pr="s9"]')).not.toBeNull();
    expect(q('[data-suggestion="s1"] [data-suggestion-mark]')?.getAttribute("data-suggestion-mark")).toBe("my_turn");
    expect(q('[data-suggestion-branch-view="s1"]')?.textContent).toBe("See what changed");
    expect(q('[data-suggestion="s1"] [data-suggestion-branch]')?.textContent).toContain("2 files+6−1");
    expect(q('[data-suggestion-merge="s1"]')).toBeNull();
    expect(q('[data-suggestion-open-pr="s1"]')?.textContent).toBe("Open a PR");
    expect(q('[data-suggestion-merge-push="s1"]')?.textContent).toBe("Merge and push to main");
    expect(q('[data-suggestion-discard="s1"]')?.textContent).toBe("Discard");
    expect(q('[data-suggestion="s3"] [data-suggestion-attempt]')?.textContent).toBe("Couldn't merge · main has unsaved changes in the same files");
    expect(q('[data-suggestion-merge="s3"]')).toBeNull();
    expect(q('[data-suggestion-open-pr="s3"]')).not.toBeNull();
    expect(q('[data-suggestion-merge-push="s3"]')?.textContent).toBe("Try again");
    expect(q('[data-suggestion="s4"] [data-suggestion-attempt]')?.textContent).toContain("main changed, so it has to be made again");
    expect(q('[data-suggestion-merge="s4"]')).toBeNull();
    expect(q('[data-suggestion-merge-push="s4"]')?.textContent).toBe("Try again");
    expect(q('[data-suggestion="s5"] [data-suggestion-attempt]')?.textContent).toContain("Fixing");
    expect(q('[data-suggestion="s6"] [data-suggestion-attempt]')?.textContent).toContain("Ended without changing anything");
    expect(q('[data-suggestion-retry="s6"]')).not.toBeNull();
    await click('[data-suggestion-branch-view="s1"]');
    await click('[data-suggestion-branch-view="s2"]');
    await click('[data-suggestion-open-pr="s1"]');
    await click('[data-suggestion-merge-push="s1"]');
    await click('[data-suggestion-merge-push="s4"]');
    await click('[data-suggestion-discard="s1"]');
    expect(sent("detail_open")).toEqual([
      { item: { kind: "branch", workspace_id: "p", row: "s1" } },
      { item: { kind: "branch", workspace_id: "p", row: "s2", path: "AGENTS.md" } },
    ]);
    expect(sent("suggestion_action")).toEqual([
      { workspace_id: "p", id: "s1", action: "open_pr" },
      { workspace_id: "p", id: "s1", action: "merge_push" },
      { workspace_id: "p", id: "s4", action: "merge_push" },
      { workspace_id: "p", id: "s1", action: "discard" },
    ]);
  });

  it("offers a local merge and no PR without GitHub, fixes the docs without it (hide-ai-branch-first-apply B1, B7, B9)", async () => {
    await render(suggestionsProject({ github: "missing", rows: [
      suggestionRow("s1", ready(null)),
      suggestionRow("s2"),
      suggestionRow("m7", { source: "memory", memory_cards: [7, 9, 12], ...ready(null) }),
      suggestionRow("s4", ready("merge_dirty")),
    ] }));
    expect(q('[data-suggestion-merge="s1"]')?.textContent).toBe("Merge into main");
    expect(q('[data-suggestion-open-pr="s1"]')).toBeNull();
    expect(q('[data-suggestion-merge="m7"]')?.textContent).toBe("Merge into main");
    expect(q('[data-suggestion-open-pr="m7"]')).toBeNull();
    expect(q('[data-suggestion-merge-push="s1"]')).toBeNull();
    expect(q('[data-suggestion-merge-push="m7"]')).toBeNull();
    expect(q('[data-suggestion-merge="s4"]')?.textContent).toBe("Try again");
    await click('[data-suggestion-merge="s1"]');
    expect(sent("suggestion_action")).toEqual([{ workspace_id: "p", id: "s1", action: "merge" }]);
    expect(q('[data-suggestion="s2"] [data-suggestion-apply]')?.textContent).toBe("Fix the docs");
    expect(q('[data-suggestion="s2"] [data-suggestion-github-needed]')).toBeNull();
    expect(q('[data-suggestion="m7"]')?.textContent).toContain("Apply 3 corrections to the docs");
  });

  it("words a Memory card's failed way into the documents, with its card id and the core's detail (D-02, B12)", async () => {
    const failed = (failure: string, cause: string | null) => ({ group: "choose" as const, state: "my_turn" as const, source: "memory" as const, cause, attempt: { phase: "failed" as const, started_at_unix_ms: 1, pr_number: null, url: null, agent_pane: null, failure, purpose: "pr" as const, reference: null, branch: null } });
    await render(suggestionsProject({ rows: [
      suggestionRow("m8", failed("shell_starting", "[oh-my-zsh] Would you like to update? [Y/n]")),
      suggestionRow("m14", failed("unbuilt", "The backlog screen is not built yet")),
      suggestionRow("m15", failed("card_not_processed", null)),
      suggestionRow("m16", failed("start_failed", null)),
      suggestionRow("m17", failed("a_code_of_a_newer_build", null)),
      suggestionRow("s18", { ...failed("issue_failed", null), source: "notebook", outcome: "issue" }),
    ] }));
    const line = (id: string) => q(`[data-suggestion="${id}"] [data-suggestion-attempt]`)?.textContent;
    expect(line("m8")).toBe("The shell didn't finish starting");
    expect(q('[data-suggestion="m8"] [data-suggestion-failure-detail]')?.textContent).toBe("[oh-my-zsh] Would you like to update? [Y/n]");
    expect(line("m14")).toBe("Not built yet, so the docs were left as they are");
    expect(q('[data-suggestion="m14"] [data-suggestion-failure-detail]')?.textContent).toBe("The backlog screen is not built yet");
    expect(line("m15")).toBe("The agent didn't write this memory in");
    expect(q('[data-suggestion="m15"] [data-suggestion-failure-detail]')).toBeNull();
    expect(line("m16")).toBe("Couldn't start the agent");
    expect(line("m17")).toBe("Ended without a PR");
    expect(line("s18")).toBe("Couldn't open the issue");
    expect(q('[data-suggestion="m8"] [data-suggestion-memory]')?.textContent).toBe("m8");
    await click('[data-suggestion-retry="m14"]');
    expect(sent("suggestion_action")).toEqual([{ workspace_id: "p", id: "m14", action: "retry" }]);
  });

  it("folds 반영됨 with how many worked, and keeps the watch a quiet line inside it (B15)", async () => {
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", { group: "applied", state: "watching", watch: { sessions_seen: 2, sessions_needed: 5 } }),
      suggestionRow("s2", { group: "applied", state: "effective" }),
      suggestionRow("s3", { group: "applied", state: "applied" }),
      suggestionRow("s4", { escalated: { level: 1, previous_pr_url: "https://github.com/acme/one/pull/1720", previous_pr_reference: { repository: { host: "github", authority: "github.com", path: "acme/one" }, number: 1720, key: `github:github.com/acme/one${"#"}1720`, label: `${"#"}1720`, url: "https://github.com/acme/one/pull/1720", checks_url: "", files_url: "" } } }),
      suggestionRow("s5", { escalated: { level: 1, previous_pr_url: "https://gitlab.com/acme/shop/-/merge_requests/7", previous_pr_reference: { repository: { host: "gitlab", authority: "gitlab.com", path: "acme/shop" }, number: 7, key: "gitlab:gitlab.com/acme/shop!7", label: "!7", url: "https://gitlab.com/acme/shop/-/merge_requests/7", checks_url: "", files_url: "" } } }),
    ] }));
    expect(q("[data-suggestions-fold]")?.textContent).toBe("Fixed 3· worked 1");
    expect(q('[data-suggestion="s1"]')).toBeNull();
    // It came back after its fix merged: back in 고를 것 with the last PR.
    expect(q('[data-suggestion="s4"] [data-suggestion-escalated]')?.textContent).toContain("The doc didn't do it");
    expect(q('[data-suggestion="s4"] [data-suggestion-escalated]')?.textContent).toContain(`Last PR ${"#"}1720`);
    // A gitlab.com reference is named by its host: the item word and the number form both come from it.
    expect(q('[data-suggestion="s5"] [data-suggestion-escalated]')?.textContent).toContain("Last MR !7");
    await click("[data-suggestions-fold]");
    expect(q('[data-suggestion="s1"] [data-suggestion-watch]')?.textContent).toBe("Watching · sessions 2/5");
    expect(q('[data-suggestion="s1"] [data-suggestion-mark]')).toBeNull();
    expect(q('[data-suggestion="s2"] [data-suggestion-effective]')?.textContent).toBe("Worked");
  });

  it("writes a personal line into the Hide global instruction with the preview it showed, and takes it back alone (memory-self-improve B6-B10)", async () => {
    const openPath = vi.fn();
    window.hideHost = { kind: "electron", platform: "darwin", openPath } as never;
    const local = { line: "Answer in Korean when asked in Korean.", preview: "before", present: false, applied_at_unix_ms: null, recurred: false, failure: null };
    const said = { kind: "session" as const, signal: "repeated_request" as const, improvement: null, agent: "claude", session_id: "r1", pr_number: null, url: null, at_unix_ms: 1, gone: false, reference: null, given: null, excerpt: null, unreadable: false };
    await render(suggestionsProject({ global: { path: "/state/global-instruction.md", unusable: null }, rows: [
      suggestionRow("s1", { outcome: "local", basis: { signal: "repeated_request", tag: "korean" }, local, evidence: [said] }),
      suggestionRow("s2", { outcome: "local", local: { ...local, line: "No em dash.", recurred: true } }),
      suggestionRow("s3", { outcome: "local", local: { ...local, preview: null, failure: "no_room" } }),
      suggestionRow("s4", { outcome: "local", group: "applied", state: "applied", local: { ...local, present: true, preview: null } }),
      suggestionRow("s5", { outcome: "local", group: "applied", state: "applied", local: { ...local, preview: null, failure: "edited" } }),
    ] }));
    expect(q("[data-suggestions-global]")).toBeNull();
    expect(q('[data-suggestion="s1"] [data-suggestion-local-line]')?.textContent).toContain("Answer in Korean when asked in Korean.");
    expect(q('[data-suggestion="s2"] [data-suggestion-local]')?.textContent).toBe("Said again after it went inOpen file");
    // No room for the line: held, with the file to make room in.
    expect(q('[data-suggestion="s3"] [data-suggestion-local]')?.textContent).toContain("No room");
    expect(q('[data-suggestion="s3"] [data-suggestion-apply]')?.hasAttribute("disabled")).toBe(true);
    await click('[data-suggestion="s3"] [data-suggestion-open-file]');
    expect(openPath).toHaveBeenCalledWith("/state/global-instruction.md");
    await click('[data-suggestion="s1"] [data-suggestion-apply="local"]');
    // Opening the row reads its words again; folding it stops that.
    await click('[data-suggestion-toggle="s1"]');
    await click('[data-suggestion-toggle="s1"]');
    expect(sent("suggestion_evidence")).toEqual([{ workspace_id: "p", id: "s1" }, { workspace_id: "p", id: null }]);
    await click("[data-suggestions-fold]");
    await click('[data-suggestion-revert="s4"]');
    expect(q('[data-suggestion-revert="s5"]')).toBeNull();
    expect(q('[data-suggestion="s5"] [data-suggestion-local]')?.textContent).toContain("changed by hand");
    expect(sent("suggestion_action")).toEqual([
      { workspace_id: "p", id: "s1", action: "apply", preview: "before" },
      { workspace_id: "p", id: "s4", action: "revert" },
    ]);
  });

  it("holds a line whose evidence cannot be read again, and says once when the file cannot be given to sessions (memory-self-improve B5, B7)", async () => {
    const local = { line: "Answer in Korean.", preview: "before", present: false, applied_at_unix_ms: null, recurred: false, failure: null };
    const said = (session_id: string, excerpt: string | null) => ({ kind: "session" as const, signal: "repeated_request" as const, improvement: null, agent: "claude", session_id, pr_number: null, url: null, at_unix_ms: 1, gone: false, reference: null, given: null, excerpt, unreadable: excerpt === null });
    await act(async () => useUiStore.getState().showHideAiTab("suggestions", "s1"));
    await render(suggestionsProject({ global: { path: "/state/global-instruction.md", unusable: null }, rows: [
      suggestionRow("s1", { outcome: "local", local, evidence: [said("a", "answer in korean please"), said("b", null)] }),
    ] }));
    expect(q('[data-suggestion="s1"] [data-suggestion-excerpt]')?.textContent).toBe("answer in korean please");
    expect(q('[data-suggestion="s1"] [data-suggestion-excerpt-unreadable]')?.textContent).toBe("Can't confirm the evidence");
    expect(q('[data-suggestion-apply="local"]')).not.toBeNull();
    await render(suggestionsProject({ global: { path: "/state/global-instruction.md", unusable: "too_large" }, rows: [
      suggestionRow("s1", { outcome: "local", local: { ...local, preview: null }, evidence_unconfirmed: true, evidence: [said("a", null)] }),
    ] }));
    expect(q("[data-suggestions-global]")?.textContent).toContain("Too large, so sessions aren't given it");
    expect(q('[data-suggestion="s1"] [data-suggestion-local]')?.textContent).toContain("Can't confirm the evidence");
    expect(q('[data-suggestion-apply="local_held"]')?.hasAttribute("disabled")).toBe(true);
  });

  it("draws no GitHub hold and no word of GitHub for a gitlab.com project, whose host files no issues (docs/UI_BEHAVIOR.md, Code hosts)", async () => {
    const project = suggestionsProject({ rows: [suggestionRow("s3", { outcome: "issue", hold: "github_needed" })] });
    project.settings.signals = project.settings.signals.map((row) => (row.signal === "check_failed" || row.signal === "change_request" ? { ...row, enabled: false, unavailable: "no_github" as const } : row));
    await render(project);
    const onGitlab = structuredClone(rest);
    onGitlab.navigator!.workspaces![0]!.checkouts[0]!.github = { failure_category: null, available: true, loading: false, stale: false, last_success_at_unix_ms: 1, host: GITLAB, unread_queries: [] };
    await act(async () => useShellStore.setState({ rest: onGitlab }));
    expect(q('[data-suggestion="s3"] [data-suggestion-github-needed]')).toBeNull();
    expect(q('[data-suggestion="s3"] [data-suggestion-dismiss]')?.textContent).toBe("Skip");
    await press("[data-hide-ai-settings-open]");
    expect(q("[data-hide-ai-settings]")?.textContent).not.toContain("GitHub");
  });

  it("opens on the row a Needs You row named, in 제안 (B11)", async () => {
    await act(async () => useUiStore.getState().showHideAiTab("memory"));
    await act(async () => useUiStore.getState().showHideAiTab("suggestions", "m72"));
    await render(suggestionsProject({ rows: [suggestionRow("s1"), suggestionRow("m72", { source: "memory", group: "applying", state: "my_turn", attempt: { phase: "pr_open", started_at_unix_ms: 1, pr_number: 924, url: "https://github.com/acme/one/pull/924", agent_pane: null, failure: null, reference: null, branch: null, purpose: "pr" } })] }));
    expect(q('[data-hide-ai-tool-tab="suggestions"]')?.getAttribute("aria-selected")).toBe("true");
    expect(q('[data-suggestion="m72"]')?.getAttribute("data-suggestion-open")).toBe("true");
    expect(q('[data-suggestion="s1"]')?.getAttribute("data-suggestion-open")).toBeNull();
  });

  it("sets how many, how fixes are applied and the skipped lines in ⚙ (B5, B13, B16, B19)", async () => {
    const project = suggestionsProject({ ai: "not_ready" });
    // What cannot be read, for want of a GitHub repository or with Memory off, is no choice: nothing is said of it.
    project.settings.signals = project.settings.signals.map((row) => (
      row.signal === "check_failed" || row.signal === "change_request" ? { ...row, enabled: false, unavailable: "no_github" as const }
        : row.signal === "correction" ? { ...row, enabled: false, unavailable: "memory_off" as const } : row
    ));
    project.settings.dismissed = [{ id: "s9", discomfort: "Tab names come out wrong", basis: null, may_return: true }, { id: "s8", discomfort: "Bell too loud", basis: null, may_return: false }];
    await render(project);
    await press("[data-hide-ai-settings-open]");
    const sheet = q("[data-hide-ai-settings]");
    expect(sheet?.querySelector("[data-hide-ai-provider]")?.textContent).toContain("Hide AI is off or signed out");
    expect(sheet?.querySelector('[data-hide-ai-choice="quantity"]')?.getAttribute("data-hide-ai-choice-value")).toBe("few");
    expect(sheet?.textContent).toContain("One at a time");
    expect(sheet?.textContent).toContain("Press Fix it and an agent fixes it on its own branch.");
    expect(sheet?.querySelector("[data-hide-ai-read-from]")).toBeNull();
    await click("#hide-ai-quantity-many");
    await click("#hide-ai-apply_mode-auto_pr");
    await click("[data-hide-ai-dismissed] button");
    expect(sheet?.querySelector("[data-hide-ai-dismissed] > button")?.textContent).toBe("2 skipped suggestions");
    expect([...sheet!.querySelectorAll("[data-hide-ai-dismissed-may-return]")].map((line) => line.textContent)).toEqual(["Comes back once if it piles up again", "Won't come back"]);
    await click('[data-hide-ai-restore="s9"]');
    expect(sent("suggestion_settings")).toEqual([
      { workspace_id: "p", quantity: "many" },
      { workspace_id: "p", apply_mode: "auto_pr" },
    ]);
    expect(sent("suggestion_action")).toEqual([{ workspace_id: "p", id: "s9", action: "restore" }]);
    await click("[data-hide-ai-provider-chip]");
    expect(useUiStore.getState()).toMatchObject({ overlay: "settings", settingsTab: "hideAi" });
  });

  it("says a place an earlier choice keeps unread, until its switch turns it back on", async () => {
    const project = suggestionsProject();
    project.settings.signals = project.settings.signals.map((row) => (row.signal === "check_failed" || row.signal === "change_request" ? { ...row, enabled: false } : row));
    await render(project);
    await press("[data-hide-ai-settings-open]");
    expect([...q("[data-hide-ai-settings]")!.querySelectorAll("[data-hide-ai-signal-group]")].map((row) => row.textContent)).toEqual(["This project doesn't read GitHub"]);
    await click("#hide-ai-read-p-github");
    expect(sent("suggestion_settings")).toEqual([{ workspace_id: "p", signal_group: { group: "github", enabled: true } }]);
  });

  it("names the agent standing in under ⚙ while Runs on is past the limit, and nothing in the head", async () => {
    await render(suggestionsProject(), { ...rest.status!.background_ai!, refusal: { provider: "claude", reason: "past_limit", retry_at_ms: null, using: "codex", used_percent: 93, limit: 90, profile: null, using_profile: null } });
    expect(q("[data-lane-header]")?.textContent).not.toContain("Codex");
    await press("[data-hide-ai-settings-open]");
    expect(q("[data-hide-ai-provider-chip]")?.textContent).toBe("Codex");
  });

  it("shows a document fix's result, why, its file and draft before the press, and names the file on the button", async () => {
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", { discomfort: "머지할 때마다 같은 절차를 말했어요", plan: { title: "Write the merge steps down", path: "docs/CONTRIBUTING.md", new_file: true, draft: "+ Merge in merge-order's order." } }),
      suggestionRow("s2"),
      suggestionRow("s3", { discomfort: "테스트 명령을 매번 말했어요", plan: { title: "Name the test command", path: "AGENTS.md", new_file: false, draft: "+ Test with verify-web.sh." } }),
    ] }));
    // The card is titled by the problem; the file and its exact words unfold with the conversations.
    const card = q('[data-suggestion="s1"]')!;
    expect(card.querySelector("h3")?.textContent).toBe("머지할 때마다 같은 절차를 말했어요");
    expect(card.querySelector("[data-suggestion-better]")?.textContent).toBe("Write the merge steps down");
    expect(card.querySelector("[data-suggestion-plan]")).toBeNull();
    await click('[data-suggestion-toggle="s1"]');
    expect(card.querySelector("[data-suggestion-plan]")?.textContent).toContain("docs/CONTRIBUTING.md");
    expect(card.querySelector("[data-suggestion-plan-new]")?.textContent).toBe("New file");
    expect(card.querySelector("[data-suggestion-draft]")?.textContent).toBe("+ Merge in merge-order's order.");
    // A row says the result first, why, and names the file on its button.
    const row = q('[data-suggestion="s3"]')!;
    expect(row.querySelector("[title]")?.textContent).toBe("Name the test command");
    expect(row.querySelector("[data-suggestion-reason]")?.textContent).toBe("테스트 명령을 매번 말했어요");
    expect(row.querySelector("[data-suggestion-plan]")?.textContent).toContain("AGENTS.md");
    expect(row.querySelector("[data-suggestion-apply]")?.textContent).toBe("Fix AGENTS.md");
    // A line written before plans keeps its fix sentence and the plain button.
    expect(q('[data-suggestion="s2"] [data-suggestion-fix]')?.textContent).toContain("fix s2");
    expect(q('[data-suggestion="s2"] [data-suggestion-apply="pr"]')?.textContent).toBe("Fix the docs");
  });

  it("opens an offered Memory card to its text, its evidence and who picks the document", async () => {
    await render(suggestionsProject({ rows: [
      suggestionRow("m569", { source: "memory", discomfort: "premerge-check는 공용 잠금으로 한 번에 하나씩", cause: null, fix: null, memory: { body: "Run premerge-check under the shared lock.", human_sessions: 3, pulled_sessions: 0 } }),
    ] }));
    expect(q("[data-suggestion-memory-card]")?.textContent).toBe("You said it in 3 sessions");
    expect(q("[data-suggestion-memory-body]")).toBeNull();
    await click('[data-suggestion-toggle="m569"]');
    expect(q("[data-suggestion-memory-body]")?.textContent).toBe("Run premerge-check under the shared lock.");
    expect(q("[data-suggestion-memory-where]")?.textContent).toBe("The agent picks the document, and you see what changed before it merges");
  });

  it("shows the applying agent's question with the way to its session, and links the agent by its pane", async () => {
    const asking = { id: "herdr-7", pane_id: "w1:p2", agent_kind: "claude", identity_label: "fix s1", mark: "turn", status_code: "question", group: "", state: { asking: true, working: false, line: { text: "Make the commit title English?", mode: "request" } } };
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", { group: "applying", state: "hide_ai_working", attempt: { phase: "working", started_at_unix_ms: Date.now(), pr_number: null, url: null, agent_pane: "w1:p2", failure: null, purpose: "branch", reference: null, branch: null } }),
    ] }));
    await act(async () => useShellStore.setState({ agents: [asking] as never }));
    expect(q("[data-suggestion-asking]")?.textContent).toContain("The agent is asking");
    expect(q("[data-suggestion-asking]")?.textContent).toContain("Make the commit title English?");
    expect(q('[data-suggestion-agent="w1:p2"]')).not.toBeNull();
    await click('[data-suggestion-answer="w1:p2"]');
    expect(sent("focus_pane")).toEqual([expect.objectContaining({ pane_id: "w1:p2" })]);
  });

  it("unfolds a ready branch's files and the chosen file's diff inside its open row, with the evidence folded", async () => {
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", { ...ready(null), evidence: [{ kind: "pr", signal: "check_failed", improvement: null, agent: null, session_id: null, pr_number: 12, url: "https://github.com/acme/one/pull/12", at_unix_ms: 1, gone: false, reference: null, given: null, excerpt: null, unreadable: false }] }),
    ] }));
    expect(q("[data-suggestion-branch-files]")).toBeNull();
    await click('[data-suggestion-toggle="s1"]');
    expect(q("[data-suggestion-branch-files]")?.textContent).toContain("AGENTS.md");
    expect(q("[data-suggestion-evidence-folded]")?.textContent).toContain("1 piece of evidence");
    expect(q("[data-suggestion-evidence]")).toBeNull();
    // Inside the row the file list already names the file, so its diff starts at its first hunk.
    const text = "diff --git a/AGENTS.md b/AGENTS.md\n--- a/AGENTS.md\n+++ b/AGENTS.md\n@@ -1,1 +1,2 @@\n keep\n+added\n";
    await act(async () => useShellStore.setState((state) => ({ rest: { ...state.rest, pr_work: { link: null, feedback: null, branch_diffs: [{ workspace_id: "p", row: "s1", path: "AGENTS.md", reading: false, failed: false, notice: null, text }] } } as never })));
    const shown = q('[data-branch-card-diff="AGENTS.md"] .cm-content')?.textContent ?? "";
    expect(shown.startsWith("@@ -1,1 +1,2 @@")).toBe(true);
    expect(shown).not.toContain("diff --git");
    expect(shown).toContain("+added");
    // The diff sits under its file in a box of fixed height that scrolls, so the buttons stay below it.
    expect(q('[data-suggestion-branch-diff="AGENTS.md"] [data-branch-card-diff]')?.className).toContain("max-h-(--size-relationship-list-max)");
    expect(q('[data-suggestion-branch-diff="AGENTS.md"] [data-branch-card-diff]')?.className).toContain("overflow-auto");
    await click('[data-suggestion-branch-file="docs/a.md"]');
    expect(sent("suggestion_branch_file").at(-1)).toEqual({ workspace_id: "p", row: "s1", path: "docs/a.md" });
    expect(sent("suggestion_branch_file")[0]).toEqual({ workspace_id: "p", row: "s1", path: "AGENTS.md" });
    // The open file pressed again folds, and no diff is asked for.
    await click('[data-suggestion-branch-file="docs/a.md"]');
    expect(q("[data-suggestion-branch-diff]")).toBeNull();
    expect(q('[data-suggestion-branch-file="docs/a.md"]')?.getAttribute("aria-expanded")).toBe("false");
    expect(sent("suggestion_branch_file").at(-1)).toEqual({ workspace_id: "p", row: "s1", path: null });
    expect(q('[data-suggestion-branch-buttons="s1"]')).not.toBeNull();
    await click('[data-suggestion-branch-file="AGENTS.md"]');
    expect(sent("suggestion_branch_file").at(-1)).toEqual({ workspace_id: "p", row: "s1", path: "AGENTS.md" });
    await click('[data-suggestion-evidence-unfold="s1"]');
    expect(q("[data-suggestion-evidence]")).not.toBeNull();
    await click('[data-suggestion-toggle="s1"]');
    expect(sent("suggestion_branch_file").at(-1)).toEqual({ workspace_id: "p", row: "s1", path: null });
  });

  it("says why a ready branch's merge or push did not happen, with the button that answers it, and links its agent once", async () => {
    const agent = { id: "herdr-7", pane_id: "w1:p2", agent_kind: "claude", identity_label: "fix s1", mark: "done", status_code: "done", group: "", state: { asking: false, working: false, line: null } };
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", ready("merge_sign_failed", 2, "allowed", { agent_pane: "w1:p2" })),
      suggestionRow("s2", ready("push_base_ahead", 2, "allowed", { base_unpushed: 2 })),
      suggestionRow("s3", ready("push_base_diverged")),
      suggestionRow("s4", ready("sync_dirty", 2, "allowed", { base_unsaved: ["notes.md", "src/a.rs"] })),
      suggestionRow("s5", ready(null, 2, "allowed", { moved_to: "local-main-1030" })),
      suggestionRow("s6", ready("a_code_of_a_newer_build")),
      suggestionRow("s7", ready("discard_failed")),
    ] }));
    await act(async () => useShellStore.setState({ agents: [agent] as never }));
    const line = (id: string) => q(`[data-suggestion="${id}"] [data-suggestion-attempt]`)?.textContent;
    expect(line("s1")).toBe("Couldn't merge · Signing the commit failed");
    expect(q('[data-suggestion-merge-push="s1"]')?.textContent).toBe("Try again");
    expect(document.querySelectorAll('[data-suggestion="s1"] [data-suggestion-agent="w1:p2"]')).toHaveLength(1);
    expect(line("s2")).toBe("Couldn't push · Your main has 2 commits GitHub does not have");
    expect(q('[data-suggestion-open-pr="s2"]')?.textContent).toBe("Open a PR");
    expect(q('[data-suggestion-sync-base="s2"]')?.textContent).toBe("Move my commits to a branch and sync main");
    expect(q('[data-suggestion-merge-push="s2"]')).toBeNull();
    expect(line("s3")).toBe("Couldn't push · Your main differs from GitHub's");
    expect(line("s4")).toBe("Couldn't sync · main has unsaved files");
    expect(q('[data-suggestion="s4"] [data-suggestion-unsaved]')?.textContent).toBe("notes.md, src/a.rs");
    expect(q('[data-suggestion-sync-base="s4"]')).not.toBeNull();
    expect(q('[data-suggestion="s5"] [data-suggestion-attempt]')).toBeNull();
    expect(q('[data-suggestion="s5"] [data-suggestion-moved-to]')?.textContent).toBe("Your commits moved to the local-main-1030 branch");
    expect(q('[data-suggestion-merge-push="s5"]')?.textContent).toBe("Merge and push to main");
    expect(line("s6")).toBe("Couldn't merge");
    expect(line("s7")).toBe("Couldn't discard");
    await click('[data-suggestion-sync-base="s2"]');
    expect(sent("suggestion_action")).toEqual([{ workspace_id: "p", id: "s2", action: "sync_base" }]);
  });

  it("draws a ready branch as the card, and what else waits under it where the core puts it", async () => {
    await render(suggestionsProject({ rows: [
      suggestionRow("s1", ready("merge_sign_failed")),
      suggestionRow("s2", { group: "choose", state: "my_turn", attempt: { phase: "failed", started_at_unix_ms: 1, pr_number: null, url: null, agent_pane: null, failure: "no_change", purpose: "branch", reference: null, branch: null } }),
      suggestionRow("s3"),
      suggestionRow("s4", { group: "applying", state: "hide_ai_working", attempt: { phase: "working", started_at_unix_ms: Date.now(), pr_number: null, url: null, agent_pane: null, failure: null, purpose: "branch", reference: null, branch: null } }),
    ] }));
    const ids = (group: string) => [...document.querySelectorAll(`[data-suggestions-group="${group}"] [data-suggestion]`)].map((row) => row.getAttribute("data-suggestion"));
    expect(q("[data-suggestion-card]")?.getAttribute("data-suggestion")).toBe("s1");
    expect(ids("choose")).toEqual(["s2", "s3"]);
    expect(ids("applying")).toEqual(["s4"]);
    // A pressed row offers its decision, never the fix it was offered with.
    expect(q('[data-suggestion="s1"] [data-suggestion-apply]')).toBeNull();
    expect(q('[data-suggestion="s1"] [data-suggestion-fix]')).toBeNull();
    expect(q('[data-suggestion="s2"] [data-suggestion-retry="s2"]')).not.toBeNull();
    expect(q('[data-suggestion="s3"] [data-suggestion-apply="pr"]')).not.toBeNull();
  });

  it("says in how many conversations a problem was seen, past the ones it lists, and offers those from the card", async () => {
    const at = Date.now();
    const seen = (session: string) => ({ kind: "session" as const, signal: "correction" as const, improvement: null, agent: "claude", session_id: session, pr_number: null, url: null, at_unix_ms: at, gone: false, reference: null, given: null, excerpt: null, unreadable: false });
    await render(suggestionsProject({ rows: [suggestionRow("s1", { sessions: 23, evidence: [seen("a"), seen("b")] })] }));
    expect(q("[data-suggestion-seen]")?.textContent).toBe("In 23 conversations");
    expect(q('[data-suggestion-toggle="s1"]')?.textContent).toBe("See the conversations");
    await click('[data-suggestion-toggle="s1"]');
    expect(document.querySelectorAll("[data-suggestion-evidence]")).toHaveLength(2);
    expect(q('[data-suggestion-toggle="s1"]')?.textContent).toBe("Fold");
  });

  it("keeps the card on the suggestion being fixed when another is offered meanwhile, and gives it back to what waits for the operator", async () => {
    const working = suggestionRow("s1", { group: "applying", state: "hide_ai_working", attempt: { phase: "working", started_at_unix_ms: Date.now(), pr_number: null, url: null, agent_pane: null, failure: null, purpose: "branch", reference: null, branch: null } });
    const card = () => q("[data-suggestion-card]")?.getAttribute("data-suggestion");
    await render(suggestionsProject({ rows: [suggestionRow("s2"), working] }));
    expect(card()).toBe("s1");
    expect(q('[data-suggestions-group="choose"] [data-suggestion="s2"]')).not.toBeNull();
    await render(suggestionsProject({ rows: [suggestionRow("s3", ready(null)), suggestionRow("s2"), working] }));
    expect(card()).toBe("s3");
    // An open pull request waits elsewhere, so what is new comes before it.
    const reviewed = suggestionRow("s4", { group: "applying", state: "my_turn", attempt: { phase: "pr_open", started_at_unix_ms: 1, pr_number: 9, url: null, agent_pane: null, failure: null, purpose: "pr", reference: null, branch: null } });
    await render(suggestionsProject({ rows: [suggestionRow("s2"), reviewed] }));
    expect(card()).toBe("s2");
  });

  it("says nothing waits before today's run too, once an earlier one looked", async () => {
    await render(suggestionsProject({ status: "idle", rows: [] }));
    expect(q('[data-suggestions-status="idle"]')?.textContent).toContain("No suggestions right now");
  });


  it("says a ready fix waits for the merge, with what it changed and what Hide does after", async () => {
    await render(suggestionsProject({ rows: [suggestionRow("s1", ready(null))] }));
    expect(q("[data-suggestion-ready]")?.textContent).toBe("Fixed. Merge it and it is done");
    expect([...document.querySelectorAll("[data-suggestion-branch-name]")].map((file) => file.textContent)).toEqual(["AGENTS.md+4−1", "docs/a.md+2−0"]);
    expect(q('[data-suggestion-hint="ready"]')?.textContent).toContain("watches whether it happens again");
    expect(q('[data-suggestion-branch-view="s1"]')?.textContent).toBe("See what changed");
    // A Memory card's fix is not watched after its merge, and nothing says it is.
    await render(suggestionsProject({ rows: [suggestionRow("m7", { source: "memory", ...ready(null) })] }));
    expect(q("[data-suggestion-ready]")).not.toBeNull();
    expect(q('[data-suggestion-hint="ready"]')).toBeNull();
  });

  it("keeps the card while Hide AI works on it, with no second button to press", async () => {
    await render(suggestionsProject({ rows: [suggestionRow("s1", { group: "applying", state: "hide_ai_working", attempt: { phase: "working", started_at_unix_ms: Date.now(), pr_number: null, url: null, agent_pane: null, failure: null, purpose: "branch", reference: null, branch: null } })] }));
    expect(q("[data-suggestion-card]")?.getAttribute("data-suggestion")).toBe("s1");
    expect(q("[data-suggestion-apply]")).toBeNull();
    expect(q('[data-suggestions-group="applying"]')).toBeNull();
  });
});
