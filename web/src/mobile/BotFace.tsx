// A Hide Bot bot's face on the phone (PRD Hide Bot 2 D-19, B36): the
// desktop's own face (`components/bot-mark.tsx`) at the phone's sizes, from
// the look the core sent. A photo stays on the computer; the phone draws the
// look.

import { BotFace as DeskBotFace, type BotFaceSize } from "../components/bot-mark";
import type { FigureMotion } from "../pixelFigure";
import type { BotFaceOf } from "./gather";

/** `tile` the 에이전트 tab's tile, `head` a room's head, `line` inside a line of words, `mark` beside a row's status mark, as the desktop's 내 차례 row, and `bar` in a reply line. */
const SIZE = { tile: "phone", head: "tile", line: "row", mark: "mark", bar: "bar" } satisfies Record<string, BotFaceSize>;

/** Decorative: the bot's name is always beside it or in the control's name. */
export function BotFace({ bot, size, motion, className }: { bot: Pick<BotFaceOf, "default" | "name" | "look">; size: keyof typeof SIZE; motion?: FigureMotion; className?: string }) {
  return <DeskBotFace bot={{ default: bot.default, name: bot.name, look: bot.look, photo: null }} size={SIZE[size]} motion={motion} className={className} />;
}
