// The chords a screen runs and prints: a command's chord in the running host
// and on the system the operator types on, with that host's stored set
// applied, so a label never names a key the window listener does not answer.
// Another computer's screen in a desktop window runs that window's own set,
// as the window's own screen does (`screenShortcuts`).

import { useSyncExternalStore } from "react";
import { hostKind, keySystem, type HostKind } from "./host";
import { readViewer, subscribeViewer } from "./remoteView";
import {
  displayChord,
  displayCommand,
  familyModifiers,
  fieldChord,
  modifierLabel,
  numberedCommand,
  resolvedRegistry,
  storedBindings,
  type BindingProblem,
  type Chord,
  type Command,
  type CommandId,
  type EffectiveRegistry,
  type KeySystem,
  type Passthrough,
  type SheetRow,
  type StoredShortcutSets,
} from "./shortcuts";
import { commandTitle, FAMILY_TITLE } from "./commandTitle";
import { useShellStore } from "./store";
import type { TFunction } from "i18next";

/**
 * The shortcuts a screen runs: `host`'s column with `stored` applied, and
 * whether they are the showing window's (`follows`) rather than its own
 * core's set, which its Settings then lists without an editor.
 */
export type ScreenShortcuts = EffectiveRegistry & { host: HostKind; stored: Readonly<Record<string, string>> | undefined; follows: boolean };

/**
 * The one rule: on another computer's screen, the set the desktop window
 * showing it sends (`Viewer.bindings`), in the desktop column, since that
 * screen is in the desktop app and its keys are that window's; on every
 * other screen, and from an older desktop app that sends none, its own host
 * and its own core's set. Nothing is written to that computer's core. Either
 * way the chords are the keys of `system`, the machine the operator types on
 * (`keySystem`), which for another computer's screen is the window's, since
 * the page runs inside that window's app.
 */
export function screenShortcuts(uiState: StoredShortcutSets, system: KeySystem = keySystem()): ScreenShortcuts {
  const window = readViewer()?.bindings ?? null;
  const host: HostKind = window ? "electron" : hostKind();
  const stored = window ?? storedBindings(uiState, host);
  return { ...resolvedRegistry(stored, host, system), host, stored, follows: window !== null };
}

/** `screenShortcuts` for a component: it renders again when the core's sets or the showing window's set move. */
export function useScreenShortcuts(): ScreenShortcuts {
  useSyncExternalStore(subscribeViewer, readViewer, () => null);
  const uiState = useShellStore((s) => s.rest?.ui_state);
  return screenShortcuts(uiState);
}

/** A sheet row's title: a folded numbered family reads with its range ("1-9"). */
export function sheetRowTitle(row: SheetRow, t: TFunction<"translation">): string {
  if (!row.range) return commandTitle(row.id, t);
  return t(FAMILY_TITLE[numberedCommand(row.id)!.family], { number: row.range });
}

export function commandGroupTitle(group: Command["group"], t: TFunction<"translation">): string {
  return t(`commands.group.${group.toLowerCase() as Lowercase<Command["group"]>}`);
}

export function passthroughText(passthrough: Passthrough, t: TFunction<"translation">): string {
  return t(passthrough === "explorer" ? "commands.explorerOnly" : passthrough === "message_box" ? "commands.messageBoxOnly" : "commands.trashMacHint");
}

/** Why a chord is refused, in the operator's language. */
export function bindingProblemText(problem: BindingProblem, t: TFunction<"translation">): string {
  switch (problem.code) {
    case "system_key": return t("commands.binding.systemKey");
    case "native_key": return t("commands.binding.nativeKey");
    case "browser_key": return t("commands.binding.browserKey");
    case "modifier": return t("commands.binding.modifier", { modifier: modifierText(problem.modifier, t) });
    case "mac_reserved": return t("commands.binding.macReserved", { chord: problem.chord });
    case "system_reserved": return t("commands.binding.systemReserved", { chord: problem.chord });
    case "browser_reserved": return t("commands.binding.browserReserved", { chord: problem.chord, system: problem.macos ? "macOS" : t("commands.binding.system") });
    case "terminal_copy": return t("commands.binding.terminalCopy", { chord: problem.chord });
    case "terminal_paste": return t("commands.binding.terminalPaste", { chord: problem.chord });
    case "conflict": return t("commands.binding.conflict", { chord: problem.chord, command: commandTitle(problem.commandId, t) });
    case "peek": return t("commands.binding.peek", { chord: problem.chord });
  }
}

/** Why a pressed chord was not taken: a rule's refusal, or AltGr, which types a character on Windows and Linux layouts. */
export type ChordRefusal = BindingProblem | "altgr";

/** A recorder's refusal in the operator's language. */
export function chordRefusalText(refusal: ChordRefusal, t: TFunction<"translation">): string {
  return refusal === "altgr" ? t("settings.shortcuts.altGr") : bindingProblemText(refusal, t);
}

function modifierText(modifier: Extract<BindingProblem, { code: "modifier" }>["modifier"], t: TFunction<"translation">): string {
  switch (modifier) {
    case "desktop_mac": return "⌘";
    case "desktop_pc": return t("commands.binding.modifierDesktopPc");
    case "browser_mac": return t("commands.binding.modifierBrowserMac");
    case "browser_pc": return t("commands.binding.modifierBrowserPc");
  }
}

/** `id`'s chord as the operator reads it, or "" when this host has none. */
export function commandLabel(id: CommandId, uiState: StoredShortcutSets = useShellStore.getState().rest?.ui_state): string {
  const system = keySystem();
  const { host, registry } = screenShortcuts(uiState, system);
  return displayCommand(id, host, registry, system);
}

/** A chord written as this system presses it, in that system's glyphs. */
export function chordLabel(chord: Chord): string {
  return displayChord(chord, keySystem());
}

/** The system's command key with `code` inside a text field or palette: "⌘↵" on macOS, "Ctrl+Enter" elsewhere. */
export function fieldLabel(code: string): string {
  return chordLabel(fieldChord(code, keySystem()));
}

/**
 * The key an Agents hold presses (⌥, or Alt on Windows and Linux), which also
 * peeks at the agent logos; null where the host has no such family, a browser
 * (PRD agent-logo-view-mode D-11, B16).
 */
export function agentPeekKey(uiState: StoredShortcutSets = useShellStore.getState().rest?.ui_state): string | null {
  const system = keySystem();
  const { host, registry } = screenShortcuts(uiState, system);
  const modifiers = familyModifiers("agents", registry, host);
  return modifiers ? modifierLabel(modifiers, system) : null;
}
