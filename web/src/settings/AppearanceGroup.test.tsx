// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { resetCustomAppearance, rgbHex } from "../customAppearance";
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

function mount(root: ReturnType<typeof createRoot>) {
  const actions = createActions(() => true);
  return act(async () => {
    useShellStore.setState({ connection: "live", rest: { ui_state: {} } } as never);
    root.render(<TooltipProvider><AppearanceGroup actions={actions} /></TooltipProvider>);
  });
}

it("is the App section: the terminal's rows are the Terminal group's, and the reader's own rows are in it", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  try {
    await mount(root);
    expect([...container.querySelectorAll("[data-appearance-row]")].map((row) => row.getAttribute("data-appearance-row"))).toEqual([
      "language",
      "color-theme",
      "mode",
      "accent",
      "background-color",
      "text-color",
      "text-tone",
      "markdown-font",
      "interface-text",
      "rail-counts",
    ]);
    expect(container.querySelector("[data-terminal-font], [data-terminal-font-size], [data-terminal-line-height]")).toBeNull();
  } finally {
    await act(async () => root.unmount());
  }
});

it("takes the app's background and text color from a picker or a code, and each reset returns it to the theme's", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const enter = (field: HTMLInputElement) => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  const slate = rgbHex(32, 33, 36);
  const light = rgbHex(238, 238, 238);
  const step = rgbHex(14, 15, 18);
  // jsdom loads no stylesheet: the theme's palette steps the swatches read are set here.
  document.documentElement.style.setProperty("--gray-17", step);
  document.documentElement.style.setProperty("--slate-20", rgbHex(18, 23, 27));
  try {
    await mount(root);
    // Nothing is chosen at first, so no reset is offered.
    expect(container.querySelector("[data-bg-color-reset], [data-fg-color-reset]")).toBeNull();

    await act(async () => type(container.querySelector<HTMLInputElement>("[data-bg-color-picker]")!, slate));
    expect(container.querySelector<HTMLInputElement>("[data-bg-color-code]")!.value).toBe(slate);
    expect(container.querySelector("[data-bg-color-reset]")).not.toBeNull();

    const fgCode = container.querySelector<HTMLInputElement>("[data-fg-color-code]")!;
    await act(async () => type(fgCode, "EEE"));
    await act(async () => enter(fgCode));
    expect(container.querySelector<HTMLInputElement>("[data-fg-color-picker]")!.value).toBe(light);
    // A code that is not a color is not saved: it stays in the field, marked, and the color in use stays.
    await act(async () => type(fgCode, "nope"));
    await act(async () => enter(fgCode));
    expect(fgCode.value).toBe("nope");
    expect(fgCode.getAttribute("aria-invalid")).toBe("true");
    expect(container.querySelector("[data-color-code-invalid]")).not.toBeNull();
    expect(container.querySelector<HTMLInputElement>("[data-fg-color-picker]")!.value).toBe(light);
    await act(async () => fgCode.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));
    expect(fgCode.value).toBe(light);
    expect(container.querySelector("[data-color-code-invalid]")).toBeNull();

    // A swatch is a palette step of the theme; choosing it moves the picker and the code, and typing its code marks it.
    const swatch = container.querySelector<HTMLButtonElement>("[data-bg-preset='--gray-17']")!;
    await act(async () => swatch.click());
    expect(container.querySelector<HTMLInputElement>("[data-bg-color-picker]")!.value).toBe(step);
    expect(container.querySelector<HTMLInputElement>("[data-bg-color-code]")!.value).toBe(step);
    expect(swatch.getAttribute("aria-checked")).toBe("true");
    const other = container.querySelector<HTMLButtonElement>("[data-bg-preset='--slate-20']")!;
    expect(other.getAttribute("aria-checked")).toBe("false");
    const bgCode = container.querySelector<HTMLInputElement>("[data-bg-color-code]")!;
    await act(async () => type(bgCode, "12171b"));
    await act(async () => enter(bgCode));
    expect(other.getAttribute("aria-checked")).toBe("true");
    expect(swatch.getAttribute("aria-checked")).toBe("false");

    await act(async () => container.querySelector<HTMLButtonElement>("[data-bg-color-reset]")!.click());
    await act(async () => container.querySelector<HTMLButtonElement>("[data-fg-color-reset]")!.click());
    expect(container.querySelector("[data-bg-color-reset], [data-fg-color-reset]")).toBeNull();
    expect(container.querySelector<HTMLInputElement>("[data-bg-color-picker]")!.value).not.toBe(slate);
  } finally {
    resetCustomAppearance();
    document.documentElement.style.removeProperty("--gray-17");
    document.documentElement.style.removeProperty("--slate-20");
    await act(async () => root.unmount());
  }
});

it("sets the text color by a typed tone number, keeps it in 0 to 100 and shows the tone the color has", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const { textToneOf } = await import("../customAppearance");
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const enter = (field: HTMLInputElement) => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  try {
    await mount(root);
    const field = container.querySelector<HTMLInputElement>("[data-text-tone-field]")!;
    await act(async () => type(field, "72"));
    await act(async () => enter(field));
    expect(container.querySelector("[data-fg-color-reset]")).not.toBeNull();
    expect(textToneOf(container.querySelector<HTMLInputElement>("[data-fg-color-picker]")!.value)).toBe(72);
    expect(field.value).toBe("72");
    await act(async () => type(field, "250"));
    await act(async () => enter(field));
    expect(field.value).toBe("100");
    await act(async () => type(field, ""));
    await act(async () => enter(field));
    expect(field.value).toBe("100");
  } finally {
    resetCustomAppearance();
    await act(async () => root.unmount());
  }
});

it("offers the markdown font with the theme's own chosen", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  resetCustomAppearance();
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  try {
    await mount(root);
    expect(container.querySelector("[data-markdown-font]")!.getAttribute("data-markdown-font")).toBe("default");
  } finally {
    await act(async () => root.unmount());
  }
});
