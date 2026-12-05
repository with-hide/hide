// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { DEFAULT_CONDUCTOR } from "./conductorSettings";
import { clientI18n } from "./i18n/translator";
import { SettingsGate } from "./SettingsSheet";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// A link inside a Settings page moves the open sheet to the page it names, as
// a way in from outside does (settings.md: Mission's `용도별 모델 열기` opens
// Settings › 용도별 모델).

const browserLayout = vi.hoisted(() => {
  const canvas = HTMLCanvasElement.prototype.getContext;
  const scroll = Element.prototype.scrollIntoView;
  // The shell's modules reach xterm, which asks jsdom for a canvas it lacks; Radix scrolls a picked option into view.
  HTMLCanvasElement.prototype.getContext = () => null;
  Element.prototype.scrollIntoView = () => {};
  return { restore: () => {
    HTMLCanvasElement.prototype.getContext = canvas;
    Element.prototype.scrollIntoView = scroll;
  } };
});
afterAll(() => browserLayout.restore());
afterEach(() => {
  document.body.innerHTML = "";
});

it("Mission's link to Models by purpose shows that page in the open sheet", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const actions = createActions(() => true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const language = clientI18n.language;
  try {
    await act(async () => {
      await clientI18n.changeLanguage("en");
      useShellStore.setState({ connection: "live", rest: { ui_state: { conductor_settings: DEFAULT_CONDUCTOR } } } as never);
      actions.openSettings("conductor");
      root.render(<TooltipProvider><SettingsGate actions={actions} /></TooltipProvider>);
    });
    const title = () => document.querySelector("[data-settings-page-title]")?.textContent;
    expect(title()).toBe("Mission");

    await act(async () => {
      document.querySelector<HTMLElement>("[data-conductor-models-open]")!.click();
    });

    expect(title()).toBe("Models by purpose");
    expect(document.querySelector('[data-settings-tab="delegation"]')?.getAttribute("data-state")).toBe("active");
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    await clientI18n.changeLanguage(language);
    vi.unstubAllGlobals();
  }
});
