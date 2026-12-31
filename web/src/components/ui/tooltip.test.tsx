// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import { Switch } from "./switch";
import { ToggleChip } from "./toggle-group";
import { Hint, TooltipProvider } from "./tooltip";

// A switch that was on was drawn as a lone knob under its hint: the hint's own open and closed took the place of the
// state the switch's colour is drawn from.
it("leaves a control the look of its own state under a hint, open or not", async () => {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  await act(async () => root.render(
    <TooltipProvider>
      <Hint label="Goes on in the next account"><Switch checked /></Hint>
      <Hint label="With a pull request"><ToggleChip pressed>PR</ToggleChip></Hint>
    </TooltipProvider>,
  ));
  const [sw, chip] = [...container.querySelectorAll("button")];
  expect([sw!.dataset.state, chip!.dataset.state]).toEqual(["checked", "on"]);
  await act(async () => sw!.focus());
  expect(document.querySelector('[data-slot="tooltip-content"]')).not.toBeNull();
  expect(sw!.dataset.state).toBe("checked");
});
