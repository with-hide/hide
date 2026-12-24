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
 * What a link names: a web address, a mail address (`mailto:`), a file or a
 * folder of a registered checkout, or a file or folder of this computer
 * outside every checkout.
 */
export type LinkPressed = "page" | "mail" | "file" | "folder" | "outside";

/**
 * Whether `url` is a mail address, which no View shows: only the system's
 * mail app opens it, whatever the click or the Opening setting, and the
 * desktop host hands the system nothing but a web or mail address
 * (`desktop/src/main/externalLink.ts`).
 */
export function isMailAddress(url: string): boolean {
  return /^mailto:/i.test(url);
}

/** Where the press happened: the screen, the Workspace whose Views are in front, and Hide Bot's desk (null while Hide Bot is off). */
export type LinkPlace = { screen: Screen | null | undefined; front: ViewWorkspace | null; desk: ViewWorkspace | null };

/**
 * Whether a click on a link asks for the operating system: the modifier (⌘
 * on macOS, Ctrl elsewhere: `holdsCommandKey`), which the operator's choice
 * of the default browser (Settings > General > Opening, `ui_state.link_open`)
 * swaps for a web address alone, so a plain click goes to the system and the
 * modifier opens it in Hide. A file or a folder keeps the modifier's meaning.
 * Only a click asks this: a menu's Open in Hide or Open in default browser,
 * and a button that names the default browser, say where they open.
 */
export function clickAsksSystem(pressed: LinkPressed, modifier: boolean, linkOpen: LinkOpen): boolean {
  return pressed === "page" && linkOpen === "browser" ? !modifier : modifier;
}

/**
 * `external` says the operator asked for the operating system: a modifier
 * click as `clickAsksSystem` reads it, or a choice that names it; a mail
 * address goes there however it was pressed. A press in
 * a bot's room never leaves the room: a file outside every checkout opens on
 * Hide Bot's desk as it opens in a Workspace, and a folder, which that desk
 * cannot hold, goes to the system as the modifier sends it, where the desktop
 * host reveals it rather than running anything.
 */
export function linkWhere(pressed: LinkPressed, external: boolean, { screen, front, desk }: LinkPlace): LinkWhere {
  if (external || pressed === "mail") return { to: "system" };
  if (screen?.kind === "workspace" && front) return { to: "workspace", workspace: front };
  if (screen?.kind === "desk" && desk) return pressed === "folder" ? { to: "system" } : { to: "desk", workspace: desk };
  return { to: "none" };
}

/**
 * What a text's links reach inside the app: `open` opens a web address
 * clicked with or without the modifier (`actions.openClickedLink`), and
 * `modifier` reads whether a click held it (`holdsCommandKey`), so a renderer
 * the phone shares (`mobile/markdown.tsx`) reads it without the desktop host.
 */
export type LinkOpener = { open: (url: string, modifier: boolean) => void; modifier: (press: { metaKey: boolean; ctrlKey: boolean }) => boolean };

/**
 * The opener a text's links reach (`MarkdownText`, and the phone's renderer
 * where the app draws it: a pull request's body, a turn's answer): the app's
 * `actions.openClickedLink`, and inside a pane's conversation the same with
 * that pane named, so its device's address goes through it and its agent
 * opens the View; in Hide & Peek's small window, which has no Views, the
 * default browser's always (`AskApp`). Null outside the app (a gallery scene)
 * and on the phone, whose links leave for its browser.
 */
export const LinkOpenContext = createContext<LinkOpener | null>(null);
