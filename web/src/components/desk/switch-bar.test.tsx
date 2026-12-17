// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import type { DeskAgent } from "../../desk";
import { TooltipProvider } from "../ui/tooltip";
import { SwitchAgentBar } from "./switch-bar";

// Mission-163: a thread's and the room's bar shows another agent picked for the next turn behind `다음 메시지부터`, and a
// model picked meanwhile goes with that agent rather than to the one the thread runs on now.

const AGENTS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [{ id: "opus", label: "Opus" }], efforts: [] },
  { id: "codex", label: "Codex", state: "ready", detail: null, signed_in: true, login_command: "codex login", models: [{ id: "gpt", label: "GPT" }, { id: "mini", label: "Mini" }], efforts: [] },
];
const CURRENT = { agent: "claude" as const, model: "opus", effort: null, profile: null };

async function mount(props: Partial<Parameters<typeof SwitchAgentBar>[0]>) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  const calls = { onSwitch: vi.fn(), onModel: vi.fn(), onEffort: vi.fn() };
  await act(async () => root.render(
    <TooltipProvider>
      <SwitchAgentBar agents={AGENTS} current={CURRENT} waiting={null} {...calls} {...props} />
    </TooltipProvider>,
  ));
  return calls;
}

it("shows the thread's own agent with no hint while nothing waits, and a model goes to it", async () => {
  const calls = await mount({ open: "model" });
  expect(document.body.querySelector("[data-desk-switch-next]")).toBeNull();
  expect(document.body.querySelector("[data-desk-bar='agent']")?.textContent).toContain("Claude Code");
  await act(async () => document.body.querySelector<HTMLElement>("[data-bar-choice='opus']")?.click());
  expect(calls.onSwitch).not.toHaveBeenCalled();
});

it("shows the agent picked for the next turn behind its hint, and a model picked meanwhile goes with that agent", async () => {
  const calls = await mount({ waiting: { agent: "codex", model: "gpt", effort: null, profile: null }, open: "model" });
  expect(document.body.querySelector("[data-desk-switch-next]")?.textContent).toBe("From your next message");
  expect(document.body.querySelector("[data-desk-bar='agent']")?.textContent).toContain("Codex");
  await act(async () => document.body.querySelector<HTMLElement>("[data-bar-choice='mini']")?.click());
  expect(calls.onSwitch).toHaveBeenCalledWith({ agent: "codex", model: "mini" });
  expect(calls.onModel).not.toHaveBeenCalled();
});
