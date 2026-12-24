// The tray icon (D4), while Hide & Peek is on and on every system: Hide's face
// with a dot for what the hotkey conversation does (blue working, orange asking,
// lime done; `trayDot`), and the menu of Hide & Peek (its status, the small window,
// Hide's room, whether the desk Hide sits on the screen; `peekItems`), which a
// right press on the desk Hide shows too (Doop page `Hide & Peek 책상 위 Hide ·
// 시나리오 (12-17)` ⑧). On Windows and Linux the app stays running when its last
// window closes while Hide & Peek is on, as it always does on macOS
// (`resident.ts`), and the tray is how the operator opens a window again and
// quits there, since neither system keeps an app in a Dock; macOS keeps its
// Dock icon for those, and its menu bar item is the face alone. Off, there is
// no tray icon.

import { Menu, nativeImage, nativeTheme, Tray, type MenuItemConstructorOptions, type NativeImage, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { askArrowItem, askHotkeyItem, QUIT_CHORD_PC, type AskArrowItem, type AskHotkeyItem } from "./menu";
import { staticFile } from "./statusPage";

/** Whether the tray icon shows: while Hide & Peek is on, on every system. */
export function hasTray(peekOn: boolean): boolean {
  return peekOn;
}

/** What the dot on the tray's face says, as the desk Hide's badge does; none at rest. */
export type TrayDot = "working" | "asking" | "done" | null;

/** The dot's colour for each, the dark theme's `--agent-working`, `--warning` and `--accent-choice-lime`, which read on a dark and a light menu bar alike. */
const DOT_COLOURS: Record<Exclude<TrayDot, null>, [number, number, number]> = { working: [0x71, 0xa3, 0xff], asking: [0xff, 0xb7, 0x56], done: [0xb9, 0xff, 0x66] };

/**
 * Paints the dot into a square BGRA picture of `size` pixels: a small disc at its bottom right, about a third of the side across,
 * with a clear ring around it so it stands apart from the face under it.
 */
export function paintDot(bitmap: Buffer, size: number, dot: Exclude<TrayDot, null>): Buffer {
  const out = Buffer.from(bitmap);
  const radius = size * 0.16;
  const ring = Math.max(1, size * 0.06);
  const centre = size - radius - 0.5;
  const [r, g, b] = DOT_COLOURS[dot];
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const far = Math.hypot(x + 0.5 - (centre + 0.5), y + 0.5 - (centre + 0.5));
      if (far > radius + ring) continue;
      const at = (y * size + x) * 4;
      if (far > radius) {
        out[at + 3] = 0;
        continue;
      }
      out[at] = b;
      out[at + 1] = g;
      out[at + 2] = r;
      out[at + 3] = 255;
    }
  }
  return out;
}

/** Whether `(x, y)`, in the glyph's own square from 0 to 1, lies in a rounded square of half side `half` and corner `corner` about its middle. */
function inRounded(x: number, y: number, half: number, corner: number): boolean {
  const dx = Math.max(Math.abs(x - 0.5) - (half - corner), 0);
  const dy = Math.max(Math.abs(y - 0.5) - (half - corner), 0);
  return Math.hypot(dx, dy) <= corner;
}

/** Whether `(x, y)` is ink of Hide's face glyph: the tile's rounded outline and the owl's two eyes, as the mark draws them. */
function faceInk(x: number, y: number): boolean {
  const outline = inRounded(x, y, 0.4, 0.12) && !inRounded(x, y, 0.4 - 0.08, 0.12 - 0.08);
  const eye = (cx: number, cy: number) => Math.hypot(x - cx, y - cy) <= 0.105;
  return outline || eye(0.37, 0.58) || eye(0.64, 0.55);
}

/**
 * Hide's face as a menu bar glyph (operator, 2026-12-18: the colour tile stood larger than every other item): its tile's
 * outline and its eyes in one ink, a square BGRA picture of `size` pixels, its edges smoothed by 4x4 samples a pixel.
 */
export function faceGlyph(size: number, ink: [number, number, number]): Buffer {
  const out = Buffer.alloc(size * size * 4);
  const [r, g, b] = ink;
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      let hits = 0;
      for (let sy = 0; sy < 4; sy += 1) for (let sx = 0; sx < 4; sx += 1) if (faceInk((x + (sx + 0.5) / 4) / size, (y + (sy + 0.5) / 4) / size)) hits += 1;
      if (hits === 0) continue;
      const at = (y * size + x) * 4;
      out[at] = b;
      out[at + 1] = g;
      out[at + 2] = r;
      out[at + 3] = Math.round((hits / 16) * 255);
    }
  }
  return out;
}

/** What the tray's menu holds of Hide & Peek, and what each item does. */
export type PeekMenu = {
  /** What goes on now, in a few words (`쉬는 중`, what the conversation does). */
  status: string;
  chord: string;
  openSmall: () => void;
  openHide: () => void;
  desk: boolean;
  setDesk: (on: boolean) => void;
};

/**
 * Hide & Peek's part of the tray's menu, which a right press on the desk Hide shows alone (Doop ⑧): its status, the
 * small window with its chord, Hide's room, and whether the desk Hide sits on the screen. A native menu reads a single
 * `&` as a mnemonic mark and drops it, so the name's `&` is doubled.
 */
export function peekItems(menu: PeekMenu, t: TFunction<"translation">): MenuItemConstructorOptions[] {
  return [
    { id: "peek_status", label: `${t("native.deskHide.label").replaceAll("&", "&&")} · ${menu.status}`, enabled: false },
    { type: "separator" },
    { id: "peek_small", label: `${t("native.peek.small")}  ${menu.chord}`, click: menu.openSmall },
    { id: "peek_hide", label: t("native.peek.openHide"), click: menu.openHide },
    { type: "separator" },
    { id: "peek_desk", type: "checkbox", label: t("native.peek.desk"), checked: menu.desk, click: (item) => menu.setDesk(item.checked) },
  ];
}

/** The name the tray says, as its `Hide 열기` does: the brand, not the bundle's lower-case product name (verify O-V4). */
const TRAY_NAME = "Hide";

/**
 * The tray's menu: Hide & Peek's part first (`peekItems`), then on Windows and Linux (Doop ⑦) open a window and Ask with
 * a hotkey's switch while it is on, then quit with the app menu's chord beside it, which the app menu already holds (so
 * the tray only shows it); macOS's menu bar item holds Hide & Peek's part alone, its Dock and app menu holding the rest.
 */
export function trayTemplate(options: { t: TFunction<"translation">; platform: NodeJS.Platform; open: () => void; quit: () => void; peek?: PeekMenu; askHotkey?: AskHotkeyItem; askArrow?: AskArrowItem }): MenuItemConstructorOptions[] {
  const { t } = options;
  const peek = options.peek ? peekItems(options.peek, t) : [];
  if (options.platform === "darwin") return peek;
  return [
    ...(peek.length > 0 ? [...peek, { type: "separator" as const }] : []),
    { id: "tray_open", label: t("native.tray.open"), click: options.open },
    ...(options.askHotkey ? [askHotkeyItem(options.askHotkey, t)] : []),
    ...(options.askArrow ? [askArrowItem(options.askArrow, t)] : []),
    { type: "separator" },
    { id: "tray_quit", label: t("native.menu.quit", { appName: TRAY_NAME }), accelerator: QUIT_CHORD_PC, registerAccelerator: false, click: options.quit },
  ];
}

/** The icon, the app's own picture beside the status page, read from beside the archive when packaged (`statusPage.ts`). */
export function trayIconFile(distDir: string): string {
  return staticFile(distDir, "tray.png");
}

/** The face's size: macOS's menu bar item is 18 points (36 px at 2x), as other items are; Windows draws a tray icon at 16 DIPs, GNOME and KDE at 22 to 24, and the system scales 32 px down cleanly. */
const faceSize = (platform: NodeJS.Platform) => (platform === "darwin" ? { pixels: 36, scaleFactor: 2 } : { pixels: 32, scaleFactor: 1 });

export class HostTray {
  private readonly tray: Tray;
  private readonly face: NativeImage;
  private dot: TrayDot = null;

  constructor(iconFile: string, private readonly open: () => void) {
    const { pixels } = faceSize(process.platform);
    this.face = nativeImage.createFromPath(iconFile).resize({ width: pixels, height: pixels });
    this.tray = new Tray(this.picture(null));
    this.tray.setToolTip("hide");
    // A left click opens the window on Windows; macOS shows the menu on a click, and Linux on any click.
    if (process.platform !== "darwin") this.tray.on("click", () => this.open());
    // macOS: a face with its dot is drawn in the menu bar's ink, which follows the system's light or dark look.
    else nativeTheme.on("updated", this.restyle);
  }

  private readonly restyle = () => {
    if (!this.tray.isDestroyed()) this.tray.setImage(this.picture(this.dot));
  };

  show(template: MenuItemConstructorOptions[]): void {
    this.tray.setContextMenu(Menu.buildFromTemplate(template));
  }

  /** The dot for what goes on now; the same one is not drawn again. */
  says(dot: TrayDot): void {
    if (dot === this.dot) return;
    this.dot = dot;
    this.tray.setImage(this.picture(dot));
  }

  /** Where the tray's item stands on the screen, which the small window and the cards open under while the desk Hide is off; null where the system does not say (Linux). */
  bounds(): Rectangle | null {
    const at = this.tray.getBounds();
    return at.width > 0 && at.height > 0 ? at : null;
  }

  destroy(): void {
    nativeTheme.removeListener("updated", this.restyle);
    this.tray.destroy();
  }

  /**
   * macOS: the face glyph at 18 points, a template image at rest that the menu bar tints for its light or dark look as it
   * does every item, and with a dot drawn in the menu bar's ink (`nativeTheme`) and the dot's colour, since a template
   * holds no colour. Windows and Linux: the app's colour face at their tray's size, the dot painted on it.
   */
  private picture(dot: TrayDot): NativeImage {
    const { pixels, scaleFactor } = faceSize(process.platform);
    if (process.platform === "darwin") {
      const ink: [number, number, number] = dot === null || !nativeTheme.shouldUseDarkColors ? [0, 0, 0] : [255, 255, 255];
      const glyph = faceGlyph(pixels, ink);
      const image = nativeImage.createFromBitmap(dot === null ? glyph : paintDot(glyph, pixels, dot), { width: pixels, height: pixels, scaleFactor });
      image.setTemplateImage(dot === null);
      return image;
    }
    if (dot === null) return this.face;
    return nativeImage.createFromBitmap(paintDot(this.face.toBitmap(), pixels, dot), { width: pixels, height: pixels, scaleFactor });
  }
}
