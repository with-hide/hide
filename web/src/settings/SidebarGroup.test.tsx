// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { useShellStore } from "../store";
import { SidebarGroup } from "./SidebarGroup";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

it("offers one switch per hideable section (not list), waits for a live connection, and restores hidden sections", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const sent: unknown[] = [];
  const actions = createActions((event) => { sent.push(event); return true; });
  const toggle = (section: string) => container.querySelector<HTMLElement>(`[data-sidebar-section-switch="${section}"]`);
  try {
    await act(async () => {
      useShellStore.setState({
        connection: "closed",
        desk: { bots: [], settings: { enabled: true }, lane: {} } as never,
        rest: { ui_state: { sidebar_sections: { order: ["shortcuts", "bots", "list"], folded: [], hidden: ["shortcuts"] } } },
      } as never);
      root.render(<TooltipProvider><SidebarGroup actions={actions} /></TooltipProvider>);
    });

    // Only hideable sections have a switch; list cannot be hidden.
    expect(toggle("shortcuts")?.getAttribute("aria-checked")).toBe("false");
    expect(toggle("bots")?.getAttribute("aria-checked")).toBe("true");
    expect(toggle("list")).toBeNull();
    expect(toggle("shortcuts")?.hasAttribute("disabled")).toBe(true);

    // Once connected, turning shortcuts back on sends sidebar_sections_set with hidden: false.
    await act(async () => useShellStore.setState({ connection: "live" } as never));
    await act(async () => toggle("shortcuts")!.click());
    expect(sent).toEqual([{ schema_version: 2, kind: "sidebar_sections_set", payload: { change: "hide", section: "shortcuts", hidden: false } }]);

    // Turning bots off sends hidden: true.
    await act(async () => toggle("bots")!.click());
    expect(sent.at(-1)).toEqual({ schema_version: 2, kind: "sidebar_sections_set", payload: { change: "hide", section: "bots", hidden: true } });

    // Reflects core snapshot updates.
    await act(async () => useShellStore.setState({
      rest: { ui_state: { sidebar_sections: { order: ["shortcuts", "bots", "list"], folded: [], hidden: ["bots"] } } },
    } as never));
    expect(toggle("shortcuts")?.getAttribute("aria-checked")).toBe("true");
    expect(toggle("bots")?.getAttribute("aria-checked")).toBe("false");
  } finally {
    await act(async () => root.unmount());
  }
});
