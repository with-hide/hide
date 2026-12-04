// Where a pressed link opens: the one rule every link follows, a terminal's,
// a conversation's, an issue's or a path chip's alike
// (docs/ui-behavior/terminal.md, Terminal links). A surface reports only what
// was pressed and whether the modifier was held; `actions.ts` asks
// `linkWhere` and opens the link there.

import { createContext } from "react";
import type { LinkOpen } from "./generated/hided-ws";
import type { Screen } from "./ui";
import type { ViewWorkspace } from "./viewLayout";

/**
 * Where a link goes: the operating system (the modifier), the Views of the
 * Workspace in front, Hide Bot's desk in a bot's room, or `none` where the
 * screen shows no Views, where each kind of link keeps the terminal's rule for
 * a screen with no Workspace in front.
 */
export type LinkWhere =
  | { to: "system" }
  | { to: "workspace"; workspace: ViewWorkspace }
  | { to: "desk"; workspace: ViewWorkspace }
  | { to: "none" };

/**
 * What a link names: a web address, a file or a folder of a registered
 * checkout, or a file or folder of this computer outside every checkout.
 */
export type LinkPressed = "page" | "file" | "folder" | "outside";

/**
 * Where the press happened: the screen, the Workspace whose Views are in
 * front, Hide Bot's desk (null while Hide Bot is off), and the operator's
 * choice of where a plain click on a web address opens (Settings > General >
 * Opening, `ui_state.link_open`).
 */
export type LinkPlace = { screen: Screen | null | undefined; front: ViewWorkspace | null; desk: ViewWorkspace | null; linkOpen: LinkOpen };

/**
 * `external` is the modifier (⌘ on macOS, Ctrl elsewhere: `holdsCommandKey`).
 * The setting flips a web address alone: with `browser` a plain click goes
 * to the system and the modifier opens it in Hide; a file or a folder always
 * opens in Hide on a plain click. A press in a bot's room never leaves the
 * room: what Hide Bot's desk cannot hold (a folder, a file outside every
 * checkout) goes to the system as the modifier sends it, where the desktop
 * host reveals a folder or a program rather than running it.
 */
export function linkWhere(pressed: LinkPressed, external: boolean, { screen, front, desk, linkOpen }: LinkPlace): LinkWhere {
  const outward = pressed === "page" && linkOpen === "browser" ? !external : external;
  if (outward) return { to: "system" };
  if (screen?.kind === "workspace" && front) return { to: "workspace", workspace: front };
  if (screen?.kind === "desk" && desk) return pressed === "folder" || pressed === "outside" ? { to: "system" } : { to: "desk", workspace: desk };
  return { to: "none" };
}

/** Opens a web address a text links to; `external` is the modifier. */
export type OpenLink = (url: string, external: boolean) => void;

/**
 * The opener a read-only text's links reach (`MarkdownText`): the app's
 * `actions.openLink`, and inside a pane's conversation the same with that
 * pane named, so its device's address goes through it and its agent opens the
 * View. Null outside the app (a gallery scene).
 */
export const LinkOpenContext = createContext<OpenLink | null>(null);
