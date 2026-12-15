// Hide's appearance (Settings > Appearance) on a page's document: every page
// the shell serves draws the theme, the color theme, the accent and the
// interface size the core keeps, the main window (`App.tsx`) and the desktop
// host's small windows (`ask/`) alike. The rules are `theme.ts`'.

import { useEffect } from "react";
import { applyEditorTheme } from "./editor/theme";
import { FONT_SIZE_BASE, usableAccent, usableFontSize } from "./settings";
import { useShellStore } from "./store";
import { applyTerminalTheme } from "./terminals";
import { PALETTE_HIDE_CLASS, primaryValue, readColorTheme, readTheme, resolveTheme } from "./theme";

/**
 * Draws the page as Hide's appearance says, and answers whether it is known yet: until Hide told it, or could not be
 * reached, a window that opens over another app draws nothing rather than a theme that is not the operator's.
 */
export function useAppearance(): boolean {
  // Appearance is the core's: the stored accent drives the primary token and
  // the stored interface size scales the interface text tokens, so a reload
  // restores both from the snapshot (B4). A value outside what the sheet
  // offers leaves the token default rather than drawing a guess.
  const accentHex = useShellStore((s) => usableAccent(s.rest?.ui_state?.accent_hex));
  const fontSize = useShellStore((s) => usableFontSize(s.rest?.ui_state?.font_size));
  useEffect(() => {
    const root = document.documentElement.style;
    const primary = primaryValue(accentHex);
    if (primary) root.setProperty("--primary", primary);
    else root.removeProperty("--primary");
    if (fontSize) root.setProperty("--interface-scale", String(fontSize / FONT_SIZE_BASE));
    else root.removeProperty("--interface-scale");
  }, [accentHex, fontSize]);

  // The theme is the core's too (D-14, D-15): System follows the OS
  // appearance while it changes, and the terminals are re-colored in place.
  // The color theme rides on the same root as one more class
  // (hide-color-theme D-10), so a change of either re-colors once.
  const storedTheme = useShellStore((s) => s.rest?.ui_state?.theme);
  const storedColorTheme = useShellStore((s) => s.rest?.ui_state?.color_theme);
  useEffect(() => {
    const { choice, unknown } = readTheme(storedTheme);
    if (unknown) useShellStore.getState().noteDiagnostic("ui_state.theme is not one this page knows; Dark is shown");
    const palette = readColorTheme(storedColorTheme);
    if (palette.unknown) useShellStore.getState().noteDiagnostic("ui_state.color_theme is not one this page knows; Hide is shown");
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const theme = resolveTheme(choice, query.matches);
      const root = document.documentElement.classList;
      root.toggle("dark", theme === "dark");
      root.toggle("light", theme === "light");
      root.toggle(PALETTE_HIDE_CLASS, palette.choice === "hide");
      applyTerminalTheme();
      applyEditorTheme();
    };
    apply();
    if (choice !== "system") return;
    query.addEventListener("change", apply);
    return () => query.removeEventListener("change", apply);
  }, [storedTheme, storedColorTheme]);
  return useShellStore((s) => s.rest !== null || (s.connection !== "connecting" && s.connection !== "live"));
}
