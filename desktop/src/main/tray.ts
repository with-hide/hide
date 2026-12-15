// The tray icon on Windows and Linux (D4): while Ask with a hotkey is on, the
// app stays running when its last window closes, as it always does on macOS
// (`resident.ts`), and the tray is how the operator opens a window again and
// quits there, since neither system keeps an app in a Dock. Off, there is no
// tray icon. macOS keeps its Dock icon and has no tray item.

import { Menu, nativeImage, Tray, type MenuItemConstructorOptions } from "electron";
import type { TFunction } from "i18next";
import { askArrowItem, askHotkeyItem, QUIT_CHORD_PC, type AskArrowItem, type AskHotkeyItem } from "./menu";
import { staticFile } from "./statusPage";

/** Whether this system gets the tray icon. */
export function hasTray(platform: NodeJS.Platform): boolean {
  return platform === "win32" || platform === "linux";
}

/** The name the tray says, as its `Hide 열기` does: the brand, not the bundle's lower-case product name (verify O-V4). */
const TRAY_NAME = "Hide";

/**
 * The tray's menu (Doop ⑦): open a window and Ask with a hotkey's switch while it is on, then quit with the
 * app menu's chord beside it, which the app menu already holds (so the tray only shows it).
 */
export function trayTemplate(options: { t: TFunction<"translation">; open: () => void; quit: () => void; askHotkey?: AskHotkeyItem; askArrow?: AskArrowItem }): MenuItemConstructorOptions[] {
  const { t } = options;
  return [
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

export class HostTray {
  private readonly tray: Tray;

  constructor(iconFile: string, private readonly open: () => void) {
    // Windows draws a tray icon at 16 DIPs, GNOME and KDE at 22 to 24; the system scales a 32 px picture down cleanly.
    this.tray = new Tray(nativeImage.createFromPath(iconFile).resize({ width: 32, height: 32 }));
    this.tray.setToolTip("hide");
    // A left click opens the window on Windows; Linux shows the menu on any click.
    this.tray.on("click", () => this.open());
  }

  show(template: MenuItemConstructorOptions[]): void {
    this.tray.setContextMenu(Menu.buildFromTemplate(template));
  }

  destroy(): void {
    this.tray.destroy();
  }
}
