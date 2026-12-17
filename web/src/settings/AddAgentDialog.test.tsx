// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { Actions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { AddAgentDialog } from "./AddAgentDialog";

afterEach(() => {
  document.body.innerHTML = "";
});

it("sends the request on Enter, but not on the Enter that confirms a syllable an input method is still writing (mission-164)", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const ask = vi.fn(async () => null);
  const actions = { askHideBotInThread: ask, copyText: vi.fn(async () => true) } as unknown as Actions;
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><AddAgentDialog actions={actions} onClose={() => {}} /></TooltipProvider>));
  const field = document.querySelector<HTMLInputElement>("[data-agents-add-name]")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "헤르메스");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  // Safari's confirming Enter comes with keyCode 229 alone; Chromium's with isComposing.
  await act(async () => { field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", keyCode: 229, bubbles: true })); });
  await act(async () => { field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", isComposing: true, bubbles: true })); });
  expect(ask).not.toHaveBeenCalled();
  await act(async () => { field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  expect(ask).toHaveBeenCalledTimes(1);
  expect((ask.mock.calls[0] as unknown as [string])[0]).toContain("헤르메스");
  await act(async () => root.unmount());
});
