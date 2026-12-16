import { describe, expect, it, vi } from "vitest";
import { initializeInterfaceI18n } from "../../../web/src/i18n/instance";

vi.mock("electron", () => ({ Menu: {}, Tray: class {}, nativeImage: {} }));
const { hasTray, trayTemplate } = await import("./tray");
const korean = initializeInterfaceI18n("ko").getFixedT(null, "translation");

describe("the tray", () => {
  it("is on Windows and Linux only, where no Dock brings the app back", () => {
    expect(["win32", "linux", "darwin"].map((platform) => hasTray(platform as NodeJS.Platform))).toEqual([true, true, false]);
  });

  it("opens a window, switches Hide & Peek, and quits, each doing its own", () => {
    const done: string[] = [];
    const template = trayTemplate({ t: korean, open: () => done.push("open"), quit: () => done.push("quit"), askHotkey: { on: true, accelerator: "Control+Shift+Space", toggle: (on) => done.push(`hotkey:${on}`) } });
    // Doop ⑦: the switch sits right under open, one line parts them from quit, which shows the app menu's chord.
    expect(template.map((item) => item.id ?? item.type)).toEqual(["tray_open", "ask_hotkey", "separator", "tray_quit"]);
    expect(template.at(-1)).toMatchObject({ accelerator: "Control+Shift+Q", registerAccelerator: false });
    const items = template.filter((item) => item.type !== "separator");
    expect(items.map((item) => [item.label, item.type ?? "normal", item.checked])).toEqual([
      ["Hide 열기", "normal", undefined],
      ["Hide & Peek", "checkbox", true],
      ["Hide 종료", "normal", undefined],
    ]);
    // The chord stands beside the name as an accelerator does; the global shortcut owns the press, so the menu registers none.
    expect(template.find((item) => item.id === "ask_hotkey")).toMatchObject({ accelerator: "Control+Shift+Space", registerAccelerator: false });
    for (const item of items) (item.click as (menuItem: { checked: boolean }) => void)({ checked: false });
    expect(done).toEqual(["open", "hotkey:false", "quit"]);
  });

  it("leaves the switch out while Ask with a hotkey is off", () => {
    expect(trayTemplate({ t: korean, open: () => undefined, quit: () => undefined }).map((item) => item.id ?? item.type)).toEqual(["tray_open", "separator", "tray_quit"]);
  });
});
