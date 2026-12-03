// A Hide Bot bot's face on the phone (PRD Hide Bot 2 D-19, B36): the
// desktop's own face (`components/bot-mark.tsx`) at the phone's sizes, from
// the look the core sent. A photo stays on the computer; the phone draws the
// look.

import { BotFace as DeskBotFace, type BotFaceSize } from "../components/bot-mark";
import type { BotFaceOf } from "./gather";

/** `tile` the bot tab's tile, `head` a room's head, `line` a mark inside a line of 내 차례. */
const SIZE: Record<"tile" | "head" | "line", BotFaceSize> = { tile: "app", head: "tile", line: "row" };

/** Decorative: the bot's name is always beside it or in the control's name. */
export function BotFace({ bot, size, className }: { bot: Pick<BotFaceOf, "default" | "name" | "look">; size: keyof typeof SIZE; className?: string }) {
  return <DeskBotFace bot={{ default: bot.default, name: bot.name, look: bot.look, photo: null }} size={SIZE[size]} className={className} />;
}
