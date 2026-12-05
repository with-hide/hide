// How a bot looks (PRD Hide Bot 2 D-19): one of seven animals on one of
// seven tile colours. An outside tool's bot (`hide bot request`) and a Hide
// Bot whose look was never picked both read theirs from the name, so the
// same bot looks the same on the rail, in Settings, on a pane head, in the
// sidebar and on the phone; the core reads a Hide Bot's the same way
// (`DeskBotLook::of_name`). Every desktop surface draws it through `BotFace`
// (`components/bot-mark.tsx`); the phone reads the same data from here.

import cat from "./assets/bots/cat.png";
import fox from "./assets/bots/fox.png";
import frog from "./assets/bots/frog.png";
import koala from "./assets/bots/koala.png";
import otter from "./assets/bots/otter.png";
import penguin from "./assets/bots/penguin.png";
import rabbit from "./assets/bots/rabbit.png";
import type { AccessMode, DeskAttachment, DeskBotLook, ToolWork } from "./snapshot";

/** In the core's order (`desk_bot_animal`, `desk_bot_color`), which the name's hash indexes. */
export const BOT_ANIMALS = ["fox", "cat", "otter", "penguin", "rabbit", "frog", "koala"] as const;
export const BOT_COLORS = ["slate", "coral", "teal", "lavender", "mustard", "sage", "charcoal"] as const;
export type BotAnimal = (typeof BOT_ANIMALS)[number];
export type BotColor = (typeof BOT_COLORS)[number];
export type BotLook = DeskBotLook;

/** Each animal's face, a transparent square the tile's colour shows around (images made for Hide, D-19). */
export const BOT_ANIMAL_SRC: Record<BotAnimal, string> = { fox, cat, otter, penguin, rabbit, frog, koala };

/** Each tile colour's fill (`--bot-*` in `design/tokens.json`). */
export const BOT_COLOR_CLASS: Record<BotColor, string> = {
  slate: "bg-bot-slate",
  coral: "bg-bot-coral",
  teal: "bg-bot-teal",
  lavender: "bg-bot-lavender",
  mustard: "bg-bot-mustard",
  sage: "bg-bot-sage",
  charcoal: "bg-bot-charcoal",
};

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

/** What a Hide Bot's tile draws (D-19, B6): Hide's own icon for the default bot, else its picture, else its animal. */
export type DeskBotFace = { kind: "hide" } | { kind: "photo"; photo: DeskAttachment } | { kind: "look"; look: BotLook };

export function deskBotFace(bot: { default: boolean; name: string; look: BotLook | null; photo: DeskAttachment | null }): DeskBotFace {
  if (bot.default) return { kind: "hide" };
  if (bot.photo) return { kind: "photo", photo: bot.photo };
  return { kind: "look", look: bot.look ?? botLook(bot.name) };
}

/**
 * A bot's mode as the screen names it: `own`, its own space, where it reaches
 * only the agents and missions it started, or `all`, where it also reaches the
 * workspaces the operator works in.
 */
export type BotModeKind = AccessMode["kind"];
export const BOT_MODES: readonly BotModeKind[] = ["own", "all"];

/**
 * The 전체-mode bot that started an agent the operator now keeps, by its
 * name, or null: such a row carries `tool` only to name its starter
 * (`owns` false), while a bot in its own space keeps its work (`owns`).
 */
export function botStarter(row: { tool?: ToolWork | null } | null | undefined): string | null {
  const tool = row?.tool;
  return tool && !tool.owns ? tool.name : null;
}
