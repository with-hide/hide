// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { closeShortcutPolicy, deskFocusSide, installKeyboardOwner, newTabPolicy, noteDeskFocusSide, type KeyboardOwner } from "./viewFocus";

describe("close shortcut policy", () => {
  const decide = (owner: KeyboardOwner, displayId: string | null = "d1", paneIds = ["p1", "p2"]) =>
    closeShortcutPolicy({ owner, workspace: "workspace", displayId, paneIds });

  it("closes the view even while an agent pane remains focused in the core", () => {
    expect(decide({ kind: "view", workspace: "workspace", areaId: "a1" })).toEqual({ kind: "view", id: "d1" });
  });

  it("closes nothing while the display in front is fixed on its desk", () => {
    const owner: KeyboardOwner = { kind: "view", workspace: "workspace", areaId: "a1" };
    expect(closeShortcutPolicy({ owner, workspace: "workspace", displayId: "d1", fixed: true, paneIds: ["p1"] })).toEqual({ kind: "nothing", reason: "the focused View is fixed on its desk" });
  });

  it("closes only the keyboard's pane in a split tab or a one-pane tab", () => {
    const owner: KeyboardOwner = { kind: "pane", workspace: "workspace", paneId: "p2" };
    expect(decide(owner)).toEqual({ kind: "pane", id: "p2" });
    expect(decide(owner, null, ["p2"])).toEqual({ kind: "pane", id: "p2" });
  });

  it("never falls through from tools, no focus, a retired view or a retired pane", () => {
    expect(decide({ kind: "tool", workspace: "workspace" })).toEqual({ kind: "nothing", reason: "the lane's tool owns the keyboard" });
    expect(decide({ kind: "agent", workspace: "workspace" })).toMatchObject({ kind: "nothing" });
    expect(decide({ kind: "none" })).toEqual({ kind: "nothing", reason: "no keyboard owner" });
    expect(decide({ kind: "view", workspace: "workspace", areaId: "gone" }, null)).toMatchObject({ kind: "nothing" });
    expect(decide({ kind: "pane", workspace: "workspace", paneId: "gone" })).toMatchObject({ kind: "nothing" });
    expect(decide({ kind: "pane", workspace: "elsewhere", paneId: "p1" })).toMatchObject({ kind: "nothing" });
  });
});

describe("new tab policy", () => {
  const decide = (owner: KeyboardOwner, viewAreaIds = ["v1", "v2"], workspace: string | null = "workspace") =>
    newTabPolicy({ owner, workspace, viewAreaIds, paneAreas: { p1: "a1", p2: "a2" } });

  it("opens in the View area that holds the keyboard, not the View active area", () => {
    expect(decide({ kind: "view", workspace: "workspace", areaId: "v2" })).toEqual({ kind: "view", areaId: "v2" });
  });

  it("opens in the Agent area showing the keyboard's pane", () => {
    expect(decide({ kind: "pane", workspace: "workspace", paneId: "p2" })).toEqual({ kind: "agent", areaId: "a2" });
  });

  it("keeps the Agent active area for anything else", () => {
    const active = { kind: "agent", areaId: null };
    expect(decide({ kind: "none" })).toEqual(active);
    expect(decide({ kind: "tool", workspace: "workspace" })).toEqual(active);
    expect(decide({ kind: "agent", workspace: "workspace" })).toEqual(active);
    expect(decide({ kind: "view", workspace: "workspace", areaId: "v1" }, [])).toEqual(active);
    expect(decide({ kind: "view", workspace: "workspace", areaId: "v1" }, ["v1"], null)).toEqual(active);
    expect(decide({ kind: "pane", workspace: "elsewhere", paneId: "p1" })).toEqual(active);
    expect(decide({ kind: "pane", workspace: "workspace", paneId: "gone" })).toEqual(active);
  });
});

describe("bot room focus side", () => {
  afterEach(() => {
    document.body.innerHTML = "";
    noteDeskFocusSide("none");
  });

  it("tracks centre vs right panel across focusin and primary pointerdown and clears on layers, floating left, and cleanup", () => {
    document.body.innerHTML = `
      <div data-desk-room="side">
        <div data-desk-chat-head="true"><button id="head-btn">head</button></div>
        <main data-desk-chat-column="true"><textarea id="main-input"></textarea><p id="main-msg">msg</p></main>
        <aside data-desk-session-panel="docked">
          <button id="tab-files">Files</button>
          <button id="stay-btn" data-keyboard-stays="true">Close</button>
          <textarea id="side-input"></textarea>
        </aside>
        <section data-desk-tab-panel="left"><button id="left-btn">left</button></section>
      </div>
      <div role="menu"><button id="menu-item">item</button></div>
      <div data-palette="true"><input id="palette-input" /></div>
      <div role="dialog"><button id="dialog-btn">ok</button></div>
    `;
    const uninstall = installKeyboardOwner();
    try {
      expect(deskFocusSide()).toBe("none");

      // Focusing the thread input moves ownership to the right panel.
      document.getElementById("side-input")!.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
      expect(deskFocusSide()).toBe("side");

      // Primary press on a non-focusable message in the main conversation moves ownership left.
      document.getElementById("main-msg")!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      expect(deskFocusSide()).toBe("centre");

      // Secondary click and data-keyboard-stays presses leave the recorded side unchanged.
      document.getElementById("tab-files")!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 2 }));
      expect(deskFocusSide()).toBe("centre");
      document.getElementById("stay-btn")!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      expect(deskFocusSide()).toBe("centre");

      // Primary press on any right-panel tab (files/automations/threads) moves ownership right.
      document.getElementById("tab-files")!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      expect(deskFocusSide()).toBe("side");

      // Menus, search palette, dialogs, room head, and floating thread left clear the side so nothing veils.
      for (const id of ["menu-item", "palette-input", "dialog-btn", "head-btn", "left-btn"]) {
        document.getElementById("main-input")!.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
        expect(deskFocusSide()).toBe("centre");
        document.getElementById(id)!.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
        expect(deskFocusSide(), `focus in #${id} clears desk focus side`).toBe("none");
      }
    } finally {
      uninstall();
    }
    expect(deskFocusSide()).toBe("none");
  });
});
