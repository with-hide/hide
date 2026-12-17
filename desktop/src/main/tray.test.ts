import { describe, expect, it, vi } from "vitest";
import { initializeInterfaceI18n } from "../../../web/src/i18n/instance";

vi.mock("electron", () => ({ Menu: {}, Tray: class {}, nativeImage: {}, nativeTheme: { on() {} } }));
const { faceGlyph, hasTray, paintDot, trayTemplate } = await import("./tray");
const korean = initializeInterfaceI18n("ko").getFixedT(null, "translation");

describe("the tray", () => {
  it("is there while Hide & Peek is on, on every system", () => {
    expect([hasTray(true), hasTray(false)]).toEqual([true, false]);
  });

  it("opens a window, switches Hide & Peek, and quits, each doing its own", () => {
    const done: string[] = [];
    const template = trayTemplate({ t: korean, platform: "win32", open: () => done.push("open"), quit: () => done.push("quit"), askHotkey: { on: true, chord: "Ctrl+Shift+Space", toggle: (on) => done.push(`hotkey:${on}`) } });
    // Doop ⑦: the switch sits right under open, one line parts them from quit, which shows the app menu's chord.
    expect(template.map((item) => item.id ?? item.type)).toEqual(["tray_open", "ask_hotkey", "separator", "tray_quit"]);
    expect(template.at(-1)).toMatchObject({ accelerator: "Control+Shift+Q", registerAccelerator: false });
    const items = template.filter((item) => item.type !== "separator");
    expect(items.map((item) => [item.label, item.type ?? "normal", item.checked])).toEqual([
      ["Hide 열기", "normal", undefined],
      ["Hide && Peek Ctrl+Shift+Space", "checkbox", true],
      ["Hide 종료", "normal", undefined],
    ]);
    // A native menu drops a single `&` as a mnemonic mark, so the name goes in doubled; the chord is text after it, no accelerator that would bind the key on macOS.
    expect(template.find((item) => item.id === "ask_hotkey")).not.toHaveProperty("accelerator");
    for (const item of items) (item.click as (menuItem: { checked: boolean }) => void)({ checked: false });
    expect(done).toEqual(["open", "hotkey:false", "quit"]);
  });

  it("leaves the switch out while Ask with a hotkey is off", () => {
    expect(trayTemplate({ t: korean, platform: "win32", open: () => undefined, quit: () => undefined }).map((item) => item.id ?? item.type)).toEqual(["tray_open", "separator", "tray_quit"]);
  });

  // Doop page `Hide & Peek 책상 위 Hide · 시나리오 (12-17)` ⑧: the menu bar face's menu, which a right press on Hide shows too.
  it("holds Hide & Peek's status, the small window, Hide's room and the desk Hide's switch, alone on macOS and first elsewhere", () => {
    const done: string[] = [];
    const peek = { status: "쉬는 중", chord: "⇧⌘Space", openSmall: () => done.push("small"), openHide: () => done.push("hide"), desk: true, setDesk: (on: boolean) => done.push(`desk:${on}`) };
    const mac = trayTemplate({ t: korean, platform: "darwin", open: () => undefined, quit: () => undefined, peek });
    expect(mac.map((item) => item.id ?? item.type)).toEqual(["peek_status", "separator", "peek_small", "peek_hide", "separator", "peek_desk"]);
    expect(mac.map((item) => item.label).filter(Boolean)).toEqual(["Hide && Peek · 쉬는 중", "작은 창 열기  ⇧⌘Space", "Hide에서 열기", "화면 위에 Hide 보이기"]);
    expect([mac[0]!.enabled, mac.at(-1)!.type, mac.at(-1)!.checked]).toEqual([false, "checkbox", true]);
    for (const item of mac.filter((one) => one.click)) (item.click as (menuItem: { checked: boolean }) => void)({ checked: false });
    expect(done).toEqual(["small", "hide", "desk:false"]);
    const pc = trayTemplate({ t: korean, platform: "linux", open: () => undefined, quit: () => undefined, peek });
    expect(pc.map((item) => item.id ?? item.type)).toEqual(["peek_status", "separator", "peek_small", "peek_hide", "separator", "peek_desk", "separator", "tray_open", "separator", "tray_quit"]);
  });

  it("paints the state's dot at the face's bottom right with a clear ring, leaving the rest of the face", () => {
    const size = 20;
    const face = Buffer.alloc(size * size * 4, 0x80);
    const dotted = paintDot(face, size, "done");
    const at = (x: number, y: number) => [...dotted.subarray((y * size + x) * 4, (y * size + x) * 4 + 4)];
    // BGRA: the dark theme's lime.
    expect(at(15, 15)).toEqual([0x66, 0xff, 0xb9, 255]);
    expect(at(2, 2)).toEqual([0x80, 0x80, 0x80, 0x80]);
    expect(at(13, 15)[3]).toBe(0);
  });

  // Operator, 2026-12-18: the colour tile stood at the menu bar's full height, larger than every other item.
  it("draws Hide's face as a one-ink glyph: its tile's outline and two eyes, clear everywhere else", () => {
    const size = 36;
    const glyph = faceGlyph(size, [0, 0, 0]);
    const alpha = (x: number, y: number) => glyph[(y * size + x) * 4 + 3]!;
    // An eye, the outline's left edge, and the clear middle above the eyes and the corner outside the tile.
    expect([alpha(13, 21), alpha(5, 18), alpha(18, 9), alpha(0, 0)]).toEqual([255, 255, 0, 0]);
    expect(new Set([...glyph].filter((_, at) => at % 4 !== 3))).toEqual(new Set([0]));
  });
});
