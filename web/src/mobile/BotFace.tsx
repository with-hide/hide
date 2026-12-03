// A Hide Bot bot's face on the phone (PRD Hide Bot 2 D-19, B36): the default
// bot wears Hide's icon, every other bot its animal on its tile colour, the
// look the core sent (picked, or read from its name), so it is the face the
// desktop draws. A photo stays on the computer; the phone draws the look.

import hideBotFace from "../../../design/brand/hide-icon-blinking.svg";
import { BOT_ANIMAL_SRC, BOT_COLOR_CLASS } from "../bots";
import { cn } from "../lib/utils";
import type { PhoneBot } from "./protocol";

/** `tile` the bot tab's tile, `head` a room's head, `line` a mark inside a line of 내 차례. */
const SIZE = {
  tile: "size-(--size-mobile-app-icon) rounded-xl",
  head: "size-(--size-icon-button-standard) rounded-md",
  line: "size-(--size-icon-lg) rounded-xs",
} as const;

/** Decorative: the bot's name is always beside it or in the control's name. */
export function BotFace({ bot, size, className }: { bot: Pick<PhoneBot, "default" | "look">; size: keyof typeof SIZE; className?: string }) {
  if (bot.default || !bot.look) return <img src={hideBotFace} alt="" aria-hidden="true" data-phone-bot-face="hide" className={cn("shrink-0 object-contain", SIZE[size], className)} />;
  return (
    <span aria-hidden="true" data-phone-bot-face={`${bot.look.animal}:${bot.look.color}`} className={cn("flex shrink-0 overflow-hidden", SIZE[size], BOT_COLOR_CLASS[bot.look.color], className)}>
      <img src={BOT_ANIMAL_SRC[bot.look.animal]} alt="" draggable={false} className="size-full select-none" />
    </span>
  );
}
