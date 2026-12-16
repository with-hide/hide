// Settings › Labs over an invented desktop bridge: Hide & Peek's row with its
// chord at the default, a chord of the person's own, or one another app holds,
// on macOS or Windows, for review captures (mockup peek-key, 2026-12-16).
// Recording and a refusal are pressed on the scene itself. What the app does
// with a chord is the desktop's and is tested in `desktop/src/main/ask/hotkey.test.ts`.
import { useLayoutEffect } from "react";
import { TooltipProvider } from "../components/ui/tooltip";
import type { AskHotkeyStatus, HostBridge } from "../host";
import { InterfaceLanguageBoundary } from "../i18n/client";
import { LabsTab } from "../settings/LabsTab";
import { useShellStore } from "../store";

const STATUS: Record<string, Record<string, AskHotkeyStatus>> = {
  darwin: {
    default: { on: true, chord: "⇧⌘Space", keys: { code: "Space", meta: true, shift: true }, custom: false, taken: null },
    custom: { on: true, chord: "⌃⌥Space", keys: { code: "Space", ctrl: true, alt: true }, custom: true, taken: null },
    taken: { on: true, chord: "⇧⌘Space", keys: { code: "Space", meta: true, shift: true }, custom: false, taken: "⌃⌥Space" },
  },
  win32: {
    default: { on: true, chord: "Ctrl+Shift+Space", keys: { code: "Space", ctrl: true, shift: true }, custom: false, taken: null },
    custom: { on: true, chord: "Ctrl+Alt+K", keys: { code: "KeyK", ctrl: true, alt: true }, custom: true, taken: null },
    taken: { on: true, chord: "Ctrl+Shift+Space", keys: { code: "Space", ctrl: true, shift: true }, custom: false, taken: "Ctrl+Alt+K" },
  },
};

/** The bridge the scene's page reads: the status at once, and a choice that changes nothing. */
function bridge(platform: string, status: AskHotkeyStatus): HostBridge {
  return {
    kind: "electron",
    platform,
    askHotkey: { onStatus: (listener: (value: AskHotkeyStatus) => void) => (listener(status), () => undefined), set: () => undefined, choose: () => undefined, pause: () => undefined },
    appNotes: { onList: (listener: (apps: unknown[]) => void) => (listener([]), () => undefined), forget: () => Promise.resolve(true) },
  } as unknown as HostBridge;
}

export function LabsSettingsScene({ params }: { params: URLSearchParams }) {
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const platform = params.get("platform") ?? "darwin";
  const state = params.get("state") ?? "default";
  const status = STATUS[platform]?.[state];
  if (!status) throw new Error(`Unknown Labs settings scene ${platform} ${state}`);
  const lang = params.get("lang") ?? "ko";
  if (!["en", "ko", "ja", "zh-CN"].includes(lang)) throw new Error(`Unknown Labs settings language ${lang}`);
  // Before the page's first read of the switch, which subscribes once.
  (window as { hideHost?: HostBridge }).hideHost = bridge(platform, status);
  useLayoutEffect(() => {
    useShellStore.setState({ connection: "live", rest: { status: {}, ui_state: { interface_language: lang } } } as never);
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
  }, [theme, lang]);
  return (
    <TooltipProvider>
      <InterfaceLanguageBoundary />
      <div className="w-[calc(var(--size-settings-sheet-w)-var(--size-settings-nav-w))] bg-background px-xl py-lg" data-gallery-scene="labs-settings" data-scene-ready="true">
        <LabsTab />
      </div>
    </TooltipProvider>
  );
}
