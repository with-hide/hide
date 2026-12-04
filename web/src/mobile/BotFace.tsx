// A Hide Bot bot's face on the phone (PRD Hide Bot 2 D-19, B36): the
// desktop's own face (`components/bot-mark.tsx`) at the phone's sizes, from
// the look the core sent. A photo stays on the computer; the phone draws the
// look.

import { BotFace as DeskBotFace, type BotFaceSize } from "../components/bot-mark";
import type { BotFaceOf } from "./gather";

/** `tile` the bot tab's tile, `head` a room's head, `line` inside 내 차례 and `bar` in a reply line. */
const SIZE = { tile: "app", head: "tile", line: "row", bar: "bar" } satisfies Record<string, BotFaceSize>;

/** Decorative: the bot's name is always beside it or in the control's name. */
export function BotFace({ bot, size, className }: { bot: Pick<BotFaceOf, "default" | "name" | "look">; size: keyof typeof SIZE; className?: string }) {
  return <DeskBotFace bot={{ default: bot.default, name: bot.name, look: bot.look, photo: null }} size={SIZE[size]} className={className} />;
}
