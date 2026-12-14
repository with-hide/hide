// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { resetCustomAppearance, rgbHex, setTerminalLineHeight } from "../customAppearance";
import { useShellStore } from "../store";
import { TerminalGroup } from "./TerminalGroup";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

// jsdom has no canvas to measure an installed font on: the name is taken as installed.
vi.mock("../terminalFonts", async (importOriginal) => ({ ...(await importOriginal<typeof import("../terminalFonts")>()), fontInstalled: () => true }));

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
      root.render(<TooltipProvider><TerminalGroup actions={actions} /></TooltipProvider>);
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

function mount(root: ReturnType<typeof createRoot>, rest: unknown) {
  const actions = createActions(() => true);
  return act(async () => {
    useShellStore.setState({ connection: "live", rest } as never);
    root.render(<TooltipProvider><TerminalGroup actions={actions} /></TooltipProvider>);
  });
}

it("is its own group, and keeps the terminal text size and font the core stores where they were", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  try {
    await mount(root, { ui_state: { terminal_font_size: 17, terminal_font_family: "Menlo" } });
    expect(container.querySelector("[data-settings-group='terminal']")).not.toBeNull();
    expect([...container.querySelectorAll("[data-appearance-row]")].map((row) => row.getAttribute("data-appearance-row"))).toEqual([
      "terminal-text",
      "terminal-font",
      "terminal-line-height",
      "terminal-background",
      "terminal-text-color",
    ]);
    // The same ui_state keys as before the group moved: the stored size and name are what the rows show.
    expect(container.querySelector("[data-appearance-row='terminal-text']")!.textContent).toContain("17 pt");
    expect(container.querySelector<HTMLInputElement>("[data-terminal-font]")!.value).toBe("Menlo");
  } finally {
    await act(async () => root.unmount());
  }
});

it("offers the terminal line height at 1.00 with no reset, and a reset once another is chosen", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  try {
    await mount(root, { ui_state: {} });
    const row = container.querySelector("[data-appearance-row='terminal-line-height']")!;
    expect(row.querySelector("[data-terminal-line-height]")).not.toBeNull();
    expect(row.textContent).toContain("1.00");
    expect(row.querySelector("[data-terminal-line-height-reset]")).toBeNull();
    await act(async () => setTerminalLineHeight(1.25));
    expect(row.textContent).toContain("1.25");
    await act(async () => row.querySelector<HTMLButtonElement>("[data-terminal-line-height-reset]")!.click());
    expect(row.textContent).toContain("1.00");
    expect(row.querySelector("[data-terminal-line-height-reset]")).toBeNull();
  } finally {
    resetCustomAppearance();
    await act(async () => root.unmount());
  }
});

it("takes the terminal's background and text color from a picker or a code, and each reset returns it to what the page draws", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const enter = (field: HTMLInputElement) => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  const black = rgbHex(10, 10, 10);
  const light = rgbHex(238, 238, 238);
  const step = rgbHex(14, 15, 18);
  document.documentElement.style.setProperty("--gray-17", step);
  try {
    await mount(root, { ui_state: {} });
    expect(container.querySelector("[data-terminal-bg-reset], [data-terminal-fg-reset]")).toBeNull();
    await act(async () => type(container.querySelector<HTMLInputElement>("[data-terminal-bg-picker]")!, black));
    expect(container.querySelector<HTMLInputElement>("[data-terminal-bg-code]")!.value).toBe(black);
    const code = container.querySelector<HTMLInputElement>("[data-terminal-fg-code]")!;
    await act(async () => type(code, "EEE"));
    await act(async () => enter(code));
    expect(container.querySelector<HTMLInputElement>("[data-terminal-fg-picker]")!.value).toBe(light);
    await act(async () => type(code, "nope"));
    await act(async () => enter(code));
    expect(code.value).toBe("nope");
    expect(code.getAttribute("aria-invalid")).toBe("true");
    expect(container.querySelector("[data-color-code-invalid]")).not.toBeNull();
    expect(container.querySelector<HTMLInputElement>("[data-terminal-fg-picker]")!.value).toBe(light);

    // The terminal's swatches are the same palette steps; one moves the picker and the code.
    const swatch = container.querySelector<HTMLButtonElement>("[data-terminal-bg-preset='--gray-17']")!;
    await act(async () => swatch.click());
    expect(container.querySelector<HTMLInputElement>("[data-terminal-bg-picker]")!.value).toBe(step);
    expect(container.querySelector<HTMLInputElement>("[data-terminal-bg-code]")!.value).toBe(step);
    expect(swatch.getAttribute("aria-checked")).toBe("true");
    await act(async () => container.querySelector<HTMLButtonElement>("[data-terminal-bg-reset]")!.click());
    await act(async () => container.querySelector<HTMLButtonElement>("[data-terminal-fg-reset]")!.click());
    expect(container.querySelector("[data-terminal-bg-reset], [data-terminal-fg-reset]")).toBeNull();
    expect(container.querySelector<HTMLInputElement>("[data-terminal-bg-picker]")!.value).not.toBe(black);
  } finally {
    resetCustomAppearance();
    document.documentElement.style.removeProperty("--gray-17");
    await act(async () => root.unmount());
  }
});
