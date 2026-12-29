// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { renderToStaticMarkup } from "react-dom/server";
import { afterAll, afterEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { AgentMark } from "./AgentMark";
import { AGENT_ADAPTERS, agentAdapter, agentProductName, setAgentCopies } from "./agentAdapters";
import { agentMarkOf } from "./agentLogos";
import { PROVIDER_KINDS, rememberedSelection, startKinds } from "./agentPicker";
import { candidateAgent } from "./conductorSettings";
import { TooltipProvider } from "./components/ui/tooltip";
import { LinkTimeline } from "./LinkSessions";
import { disarmKeyTarget } from "./keyTarget";
import { resumeProvider } from "./linkPanel";
import { AgentLead, AgentStatusMark } from "./mobile/parts";
import { applyFrame } from "./mobile/store";
import type { PhoneAgent } from "./mobile/protocol";
import { NO_CHOICE, selectionOf, startChoices } from "./mobile/start";
import { agentSwitch } from "./sessionInput";
import type { Checkout, LinkPanel, Workspace } from "./snapshot";
import { useShellStore } from "./store";
import type { DispatchFn } from "./ws";
import { emptyScope } from "../test/legacyAgentScope";
import { blankDevice } from "./blankRows";

// Match the browser's lack of a canvas capability in jsdom, without a probe log.
const canvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => canvas.restore());

it.each([
  [" CLAUDE-CODE ", "claude"], [" CLAUDE ", "claude"], [" CLAUDE_CODE ", "claude"], [" CODEX ", "codex"],
])("renders %s with its existing branded mark and canonical resume provider", (kind, canonical) => {
  expect(renderToStaticMarkup(<AgentMark kind={kind} />)).toContain(`data-agent-mark="${canonical}"`);
  expect(resumeProvider(kind)).toBe(canonical);
});

// Every built-in agent has a logo (scripts/check-agent-logos.mjs), so none of them wears the neutral mark.
it.each(AGENT_ADAPTERS.map((row) => [row.id, row.agent_cli]))("draws the logo of %s, never the neutral mark", (id, engineKind) => {
  const markup = renderToStaticMarkup(<AgentMark kind={engineKind} />);
  expect(markup).toContain(`data-agent-mark="${engineKind}"`);
  expect(markup).toContain("<img");
  expect(renderToStaticMarkup(<AgentMark kind={` ${id.toUpperCase()} `} />)).toContain(`data-agent-mark="${engineKind}"`);
});

// A plain shell has no kind, and a retired kind names no agent Hide actively supports.
it.each(["future-agent", "gemini-cli", "cursor", "", null, undefined])("keeps %s neutral", (kind) => {
  const markup = renderToStaticMarkup(<AgentMark kind={kind} />);
  expect(markup).toContain('data-agent-mark="neutral"');
  expect(markup).not.toContain("<img");
});

// A row without a logo names its agent by product, never by the raw engine kind (PRD agent-mark-quiet B6, B7).
it.each([["claude", "Claude Code"], [" CLAUDE-CODE ", "Claude Code"], ["codex", "Codex"], ["future-agent", "future-agent"]])("names %s as %s", (kind, name) => {
  expect(agentProductName(kind)).toBe(name);
});
it.each([null, undefined])("has no product name for %s", (kind) => {
  expect(agentProductName(kind)).toBeNull();
});

// A copy (`based_on`) is its base's runtime under its own name, and is started and resumed as itself only once its file gives it a folder of its own (ADR 0018).
describe("a copy of a built-in agent", () => {
  const copy = { id: "mycx", name: "MYCX", based_on: "codex", start: "no_folder" as const };
  afterEach(() => setAgentCopies(undefined));

  it("is named by its own definition while the core lists the copy", () => {
    setAgentCopies([copy]);
    expect(agentProductName("mycx")).toBe("MYCX");
    expect(agentProductName("codex")).not.toBe("MYCX");
    setAgentCopies([]);
    expect(agentProductName("mycx")).toBe("mycx");
  });

  it("draws its base's mark and offers its base's model switch, under its own name", () => {
    setAgentCopies([copy]);
    expect(renderToStaticMarkup(<AgentMark kind=" MYCX " />)).toContain('data-agent-mark="codex"');
    expect(agentMarkOf("mycx")?.label).toBe("MYCX");
    expect(agentSwitch("mycx")).not.toBeNull();
    expect(agentSwitch("mycx")).toEqual(agentSwitch("codex"));
  });

  it("is never resumed or picked as its base", () => {
    setAgentCopies([copy]);
    expect(resumeProvider("mycx")).toBeNull();
    expect(candidateAgent("mycx")).toBeNull();
    expect(startKinds()).toEqual(PROVIDER_KINDS);
  });

  it("is started and resumed as itself once its file gives it a folder of its own", () => {
    setAgentCopies([{ ...copy, start: "starts" }]);
    expect(startKinds()).toEqual([...PROVIDER_KINDS, "mycx"]);
    expect(resumeProvider("MYCX")).toBe("mycx");
    expect(candidateAgent("mycx")).toBe("mycx");
    expect(rememberedSelection({ kind: "mycx", models: { mycx: "m1" } })).toEqual({ kind: "mycx", model: "m1", effort: null });
  });

  it("draws its base's mark on the phone from the computer's list", () => {
    const agent = { mark: "going", tone: "working", agent_kind: "mycx", title: "작업", emphasized: false } as unknown as PhoneAgent;
    applyFrame({ type: "agents", groups: [], devices: [], interface_language: null, color_theme: null, agent_copies: [copy] });
    expect(renderToStaticMarkup(<AgentLead agent={agent} />)).toContain('data-agent-mark="codex"');
    // A computer before the copies sends none, and its copies draw the neutral mark.
    applyFrame({ type: "agents", groups: [], devices: [], interface_language: null, color_theme: null });
    expect(renderToStaticMarkup(<AgentLead agent={agent} />)).toContain('data-agent-mark="neutral"');
  });
});

// The phone's list row leads with the status mark alone; only the detail screen's head draws the logo (agent-mark-quiet B12).
it("draws the provider logo in the phone detail head and not in a list row", () => {
  const agent = { mark: "going", tone: "working", agent_kind: "codex", title: "작업", emphasized: false } as unknown as PhoneAgent;
  expect(renderToStaticMarkup(<AgentStatusMark agent={agent} />)).not.toContain("data-agent-mark");
  expect(renderToStaticMarkup(<AgentLead agent={agent} />)).toContain('data-agent-mark="codex"');
});

it.each(["future-agent", "cursor"])("keeps %s ineligible for resume", (kind) => {
  expect(resumeProvider(kind)).toBeNull();
});

it.each(["grok", "pi", "omp", "gjc"])("enables the completed exact resume reader of %s", (kind) => {
  expect(resumeProvider(` ${kind.toUpperCase()} `)).toBe(kind);
});

it("derives every supported phone start and the existing default from the generated projection", () => {
  const offered = startChoices(null);
  expect(offered).toEqual([
    { id: "claude", label: "Claude" }, { id: "codex", label: "Codex" },
    { id: "grok", label: "Grok" },
    { id: "pi", label: "Pi" }, { id: "omp", label: "omp" },
    { id: "agy", label: "Antigravity" }, { id: "hermes", label: "Hermes" }, { id: "opencode", label: "OpenCode" },
    { id: "gjc", label: "Gajae-Code" },
  ]);
  expect(offered.map((row) => row.id)).toEqual(PROVIDER_KINDS);
  expect(offered).toEqual(AGENT_ADAPTERS.filter((row) => row.can_start).map((row) => ({ id: row.agent_cli, label: row.picker_label })));
  expect(selectionOf(null, NO_CHOICE).kind).toBe("claude");
  expect(agentAdapter("future-agent")).toBeUndefined();
});

it.each([[" CLAUDE_CODE ", "claude", "Claude Code"], [" CODEX ", "codex", "Codex"], [" GROK ", "grok", "Grok"], [" PI ", "pi", "Pi"], [" OMP ", "omp", "omp"], [" AGY ", "agy", "Antigravity"], [" HERMES ", "hermes", "Hermes"], [" OPENCODE ", "opencode", "OpenCode"], [" GJC ", "gjc", "Gajae-Code"]])("dispatches a canonical resume from the actual %s session button", async (kind, canonical, product) => {
  const saved = useShellStore.getState();
  const checkout = { id: "checkout", workspace_id: "project", path: "/project/task", branch: "task", exists: true } as Checkout;
  const project = { id: "project", device_id: "local", path: "/project", label: "Project", checkouts: [checkout] } as Workspace;
  const panel: LinkPanel = {
    workspace_id: project.id, target: { kind: "pr", number: 1 }, loading: false, failure: null,
    pr: null, prs: [], total: 1, sessions: [{
      agent: kind, id: "session", ids: ["session"], device_id: "local", role: "worked", pr: 1,
      request: "Resume this work", started_at_unix_ms: null, ended_at_unix_ms: null,
      path: "/sessions/session", cwd: checkout.path, file: "present", parent: null,
    }],
  };
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  try {
    useShellStore.setState({ rest: { navigator: { workspaces: [project], devices: [{ ...blankDevice(), agent_scope: emptyScope(), id: "local", kind: "local", label: "Local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null }] } } });
    await act(async () => root.render(<TooltipProvider><LinkTimeline panel={panel} project={project} host={null} pr={null} milestones={[]} branchOf={() => "task"} onRetry={() => undefined} actions={actions} /></TooltipProvider>));
    // The row leads with its status mark and the agent's logo; the logo names the product, so the line carries only the state (PRD record-card-readability D-09, B17).
    expect(container.querySelector("[data-session-row] [data-agent-mark]")).not.toBeNull();
    expect(container.querySelector("[data-session-row-line]")?.textContent).toBe("Done");
    expect(container.querySelector("[data-session-row]")?.getAttribute("aria-label")).toContain(product);
    const button = container.querySelector<HTMLButtonElement>('[data-link-button="resume"]');
    expect(button).not.toBeNull();
    expect(button?.getAttribute("aria-disabled")).not.toBe("true");
    await act(async () => button!.click());
    expect(events.filter((event) => event.kind === "agent_start_in_checkout")).toHaveLength(1);
    expect(events.find((event) => event.kind === "agent_start_in_checkout")?.payload).toMatchObject({
      provider: canonical, checkout_path: checkout.path, resume_session_id: "session",
      resume_session_path: "/sessions/session",
    });
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(saved, true);
    disarmKeyTarget();
    vi.unstubAllGlobals();
  }
});
