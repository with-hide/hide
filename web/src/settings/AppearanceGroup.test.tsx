// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { resetCustomAppearance, rgbHex, setCustomTerminalLineHeight } from "../customAppearance";
import { useShellStore } from "../store";
import { AppearanceGroup } from "./AppearanceGroup";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

/** Types into a controlled input the way a person does, so React sees the change. */
function type(input: HTMLInputElement, text: string) {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, text);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

it("saves the terminal font on the Enter that is not an input method's, and not on the one that confirms a syllable", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const sent: unknown[] = [];
  const actions = createActions((event) => { sent.push(event); return true; });
  const saved = () => sent.filter((event) => JSON.stringify(event).includes("terminal_font_family"));
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: { ui_state: {} } } as never);
      root.render(<TooltipProvider><AppearanceGroup actions={actions} /></TooltipProvider>);
    });
    const field = container.querySelector<HTMLInputElement>("[data-terminal-font]")!;
    await act(async () => type(field, "한글"));
    // Chromium marks the confirming Enter as composing; Safari sends it after compositionend with only keyCode 229.
    await act(async () => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, isComposing: true })));
    await act(async () => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, keyCode: 229 })));
    expect(saved()).toEqual([]);
    await act(async () => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    expect(saved()).toHaveLength(1);
  } finally {
    await act(async () => root.unmount());
  }
});

it("takes the reader's background color and text color from a picker or a code, and each reset returns it to the theme's", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const actions = createActions(() => true);
  const enter = (field: HTMLInputElement) => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  const slate = rgbHex(32, 33, 36);
  const light = rgbHex(238, 238, 238);
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: { ui_state: {} } } as never);
      root.render(<TooltipProvider><AppearanceGroup actions={actions} /></TooltipProvider>);
    });
    // Nothing is chosen at first, so no reset is offered.
    expect(container.querySelector("[data-bg-color-picker]")).not.toBeNull();
    expect(container.querySelector("[data-bg-color-reset], [data-fg-color-reset]")).toBeNull();

    const picker = container.querySelector<HTMLInputElement>("[data-bg-color-picker]")!;
    await act(async () => {
      type(picker, slate);
    });
    expect(container.querySelector<HTMLInputElement>("[data-bg-color-picker]")!.value).toBe(slate);
    expect(container.querySelector<HTMLInputElement>("[data-bg-color-code]")!.value).toBe(slate);
    expect(container.querySelector("[data-bg-color-reset]")).not.toBeNull();

    const fgCode = container.querySelector<HTMLInputElement>("[data-fg-color-code]")!;
    await act(async () => type(fgCode, "EEE"));
    await act(async () => enter(fgCode));
    expect(container.querySelector<HTMLInputElement>("[data-fg-color-picker]")!.value).toBe(light);
    await act(async () => type(fgCode, "nope"));
    await act(async () => enter(fgCode));
    expect(fgCode.value).toBe(light);

    await act(async () => container.querySelector<HTMLButtonElement>("[data-bg-color-reset]")!.click());
    await act(async () => container.querySelector<HTMLButtonElement>("[data-fg-color-reset]")!.click());
    expect(container.querySelector("[data-bg-color-reset], [data-fg-color-reset]")).toBeNull();
    expect(container.querySelector<HTMLInputElement>("[data-bg-color-picker]")!.value).not.toBe(slate);
  } finally {
    resetCustomAppearance();
    await act(async () => root.unmount());
  }
});

it("offers the terminal line height at 1.00 with no reset, and a reset once another is chosen", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const actions = createActions(() => true);
  try {
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: { ui_state: {} } } as never);
      root.render(<TooltipProvider><AppearanceGroup actions={actions} /></TooltipProvider>);
    });
    const row = container.querySelector("[data-appearance-row='terminal-line-height']")!;
    expect(row.querySelector("[data-terminal-line-height]")).not.toBeNull();
    expect(row.textContent).toContain("1.00");
    expect(row.querySelector("[data-terminal-line-height-reset]")).toBeNull();
    await act(async () => setCustomTerminalLineHeight(1.25));
    expect(row.textContent).toContain("1.25");
    await act(async () => row.querySelector<HTMLButtonElement>("[data-terminal-line-height-reset]")!.click());
    expect(row.textContent).toContain("1.00");
    expect(row.querySelector("[data-terminal-line-height-reset]")).toBeNull();
  } finally {
    resetCustomAppearance();
    await act(async () => root.unmount());
  }
});
