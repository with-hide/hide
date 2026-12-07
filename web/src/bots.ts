// How a bot looks (PRD Hide Bot 2 D-19): a glowing pixel figure in one of
// seven colours on a black ground (operator 2026-12-08). The core still keeps
// one of seven animals with the colour; no face draws it any more. An outside tool's bot (`hide bot request`) and a Hide
// Bot whose look was never picked both read theirs from the name, so the
// same bot looks the same on the rail, in Settings, on a pane head, in the
// sidebar and on the phone; the core reads a Hide Bot's the same way
// (`DeskBotLook::of_name`). Every desktop surface draws it through `BotFace`
// (`components/bot-mark.tsx`); the phone reads the same data from here.

import type { AccessMode, DeskAttachment, DeskBotLook, ToolWork } from "./snapshot";

/** In the core's order (`desk_bot_animal`, `desk_bot_color`), which the name's hash indexes. */
export const BOT_ANIMALS = ["fox", "cat", "otter", "penguin", "rabbit", "frog", "koala"] as const;
export const BOT_COLORS = ["slate", "coral", "teal", "lavender", "mustard", "sage", "charcoal"] as const;
export type BotAnimal = (typeof BOT_ANIMALS)[number];
export type BotColor = (typeof BOT_COLORS)[number];
export type BotLook = DeskBotLook;

/** Each colour as a fill, a settings swatch's (`--bot-*` in `design/tokens.json`). */
export const BOT_COLOR_CLASS: Record<BotColor, string> = {
  slate: "bg-bot-slate",
  coral: "bg-bot-coral",
  teal: "bg-bot-teal",
  lavender: "bg-bot-lavender",
  mustard: "bg-bot-mustard",
  sage: "bg-bot-sage",
  charcoal: "bg-bot-charcoal",
};

/** Each colour as the pixel figure's own, which it draws in and glows with. */
export const BOT_FIGURE_CLASS: Record<BotColor, string> = {
  slate: "text-bot-slate",
  coral: "text-bot-coral",
  teal: "text-bot-teal",
  lavender: "text-bot-lavender",
  mustard: "text-bot-mustard",
  sage: "text-bot-sage",
  charcoal: "text-bot-charcoal",
};

/** The default bot's colour: Hide's lime. */
export const HIDE_BOT_COLOR: BotColor = "sage";

/** FNV-1a over the name's UTF-16 units: the same name gives the same number in every window, on the phone and in the core. */
function nameHash(name: string): number {
  let hash = 0x811c9dc5;
  for (let index = 0; index < name.length; index += 1) {
    hash ^= name.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash;
}

/**
 * A bot's animal and tile colour from its name: the animal from the hash's
 * remainder by seven and the colour from the next base-seven digit, so the
 * two vary independently and two bots share both one time in 49.
 */
export function botLook(name: string): BotLook {
  const hash = nameHash(name);
  return { animal: nth(BOT_ANIMALS, hash), color: nth(BOT_COLORS, Math.floor(hash / BOT_ANIMALS.length)) };
}

function nth<T>(list: readonly T[], value: number): T {
  const item = list[value % list.length];
  if (item === undefined) throw new Error(`no item ${value} in a list of ${list.length}`);
  return item;
}

/** What a Hide Bot's tile draws (D-19, B6): Hide's lime figure for the default bot, else its picture, else its figure in its colour. */
export type DeskBotFace = { kind: "hide" } | { kind: "photo"; photo: DeskAttachment } | { kind: "look"; look: BotLook };

export function deskBotFace(bot: { default: boolean; name: string; look: BotLook | null; photo: DeskAttachment | null }): DeskBotFace {
  if (bot.default) return { kind: "hide" };
  if (bot.photo) return { kind: "photo", photo: bot.photo };
  return { kind: "look", look: bot.look ?? botLook(bot.name) };
}

/**
 * A connection's kind as the screen names it: `bot`, which talks with one
 * Hide Bot bot, or `full`, which runs every command as the operator does
 * (PRD external-connections D-10).
 */
export type BotModeKind = AccessMode["kind"];

/**
 * The connection that started an agent, by its name, or null: the row's
 * `tool` only names its starter, since every connection's work is the operator's.
 */
export function botStarter(row: { tool?: ToolWork | null } | null | undefined): string | null {
  return row?.tool?.name ?? null;
}
