import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it } from "vitest";
import { catalogFor, forgetCatalogs } from "./agentPicker";
import { AgentPickerView } from "./components/agent-picker";
import { TooltipProvider } from "./components/ui/tooltip";
import type { BackgroundAi } from "./snapshot";

let ai: BackgroundAi | undefined;

function draw(kind: "claude" | "codex" | "grok" | "terminal", model: string | null, withTerminal = false, effort: string | null = null) {
  return renderToStaticMarkup(
    <TooltipProvider>
      <AgentPickerView value={{ kind, model, effort }} catalog={kind === "terminal" ? null : catalogFor(ai, kind)} onKind={() => undefined} onModel={() => undefined} onEffort={() => undefined} withTerminal={withTerminal} />
    </TooltipProvider>,
  );
}

const withCatalog = (next: Partial<BackgroundAi>) => {
  ai = next as BackgroundAi;
};

beforeEach(() => {
  forgetCatalogs();
  ai = undefined;
});

describe("the agent picker (B27, B28)", () => {
  it("shows the remembered model, disabled with a reason, while the catalog is not read", () => {
    const html = draw("claude", "opus");
    expect(html).toContain('data-agent-kind="claude"');
    expect(html).toContain('data-agent-model="opus"');
    expect(html).toContain("data-agent-model-reason");
    expect(html).toMatch(/data-agent-model="opus"[^>]*disabled|disabled[^>]*data-agent-model="opus"/);
  });

  it("opens to a line to type a name once no list came, whoever the agent is, the closed box saying the default or the name chosen", () => {
    withCatalog({ providers: [{ id: "codex", label: "Codex", agent: "codex", state: "needs_login", headline: "", message: null, model: "", models: [], models_unavailable_reason: "Codex is not signed in" }] } as never);
    const box = (model: string | null) => draw("codex", model).match(/<button[^>]*data-agent-model=.*?<\/button>/)![0];
    expect(box(null)).toContain("Default model");
    expect(box("gpt-7")).toContain("gpt-7");
    for (const html of [box(null), box("gpt-7")]) {
      expect(html).toContain('aria-haspopup="dialog"');
      expect(html).not.toMatch(/ disabled=/);
    }
  });

  it("enables the model menu once the catalog lists the kind", () => {
    withCatalog({ providers: [{ id: "claude", label: "Claude", agent: "claude-code", state: "ready", headline: "", message: null, model: "", models: ["haiku", "opus"], models_unavailable_reason: null }] } as never);
    const html = draw("claude", "opus");
    expect(html).not.toContain("data-agent-model-reason");
    expect(html).toContain('data-agent-model="opus"');
  });

  it("draws the effort menu beside the model for an agent that takes one, and none for one that does not", () => {
    expect(draw("claude", null, false, "high")).toContain('data-agent-effort="high"');
    // An effort the agent does not take is not what a start sends.
    expect(draw("codex", null, false, "unlisted")).toContain('data-agent-effort=""');
    expect(draw("grok", null, false, "high")).not.toContain("data-agent-effort");
    expect(draw("terminal", null, true)).not.toContain("data-agent-effort");
  });

  it("has no model menu for a terminal, which only New worktree offers", () => {
    const html = draw("terminal", null, true);
    expect(html).toContain('data-agent-kind="terminal"');
    expect(html).not.toContain("data-agent-model-kind");
  });
});
