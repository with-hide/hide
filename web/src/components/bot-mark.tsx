import { UserIcon } from "lucide-react";
import { useMemo } from "react";
import hideBotFace from "../../../design/brand/hide-icon-blinking.svg";
import { BOT_ANIMAL_SRC, BOT_COLOR_CLASS, botLook, deskBotFace, type BotLook, type BotModeKind } from "../bots";
import { sentAttachment } from "../deskComposer";
import { cn } from "../lib/utils";
import { useSentPictures } from "../sentPictures";
import type { DeskAttachment } from "../snapshot";

/**
 * `app` is the phone bot tab's tile, an app icon's size; `tile` a device
 * tile's (the rail, Settings' rows and the sidebar's bot tiles, the phone's
 * room head), `row` a menu row's mark and a bot room's head, `line` a mark
 * inside a line of text, `badge` the corner of an agent's logo (where Hide
 * AI's owl sits) and `mark` an agent mark's own size, standing in for the
 * logo while logos are hidden.
 */
const SIZE = {
  app: "size-(--size-mobile-app-icon) rounded-xl",
  tile: "size-(--size-icon-button-standard) rounded-md",
  row: "size-(--size-icon-lg) rounded-sm",
  line: "size-(--size-icon) rounded-xs",
  badge: "size-(--size-hide-badge) rounded-xs",
  mark: "size-(--size-agent-badge-compact) rounded-xs",
} as const;

export type BotFaceSize = keyof typeof SIZE;

/** A Hide Bot as its face reads it (`DeskBot`'s fields). */
export type DeskBotFaceOf = { default: boolean; name: string; look: BotLook | null; photo: DeskAttachment | null };

type BotFaceProps = { size: BotFaceSize; mode?: BotModeKind; className?: string } & ({ name: string; bot?: undefined } | { bot: DeskBotFaceOf; name?: undefined });

/**
 * A bot's face (PRD Hide Bot 2 D-19): an outside tool's bot (`name`) wears
 * the animal and tile colour its name gives (`botLook`), so the same bot
 * looks the same wherever it is drawn; a Hide Bot (`bot`) wears Hide's own
 * icon when it is the default bot, else the picture it was given, else the
 * animal and colour picked or read from its name (`deskBotFace`). Given a
 * mode, a bot in `all` mode, which works as the operator, wears a person in
 * the face's lower corner; a bot in its own space none. Decorative: its name
 * is always beside it or in the control's accessible name.
 */
export function BotFace({ name, bot, size, mode, className }: BotFaceProps) {
  const face = bot ? deskBotFace(bot) : { kind: "look" as const, look: botLook(name) };
  const drawn =
    face.kind === "hide" ? (
      <span aria-hidden="true" data-bot-face="hide" className={cn("flex shrink-0 overflow-hidden", SIZE[size], mode !== "all" && className)}>
        <HideBotFace className="size-full rounded-none" />
      </span>
    ) : face.kind === "photo" ? (
      <BotPhoto photo={face.photo} look={bot?.look ?? botLook(bot?.name ?? "")} size={size} className={mode !== "all" ? className : undefined} />
    ) : (
      <LookFace look={face.look} size={size} className={mode !== "all" ? className : undefined} />
    );
  if (mode !== "all") return drawn;
  return (
    <span aria-hidden="true" className={cn("relative flex shrink-0", className)}>
      {drawn}
      <span data-bot-full="true" className="absolute -right-xxs -bottom-xxs flex size-(--size-rail-badge) items-center justify-center rounded-xs bg-primary text-primary-foreground ring-2 ring-card">
        <UserIcon className="size-(--size-hide-badge-mark)" strokeWidth={3} />
      </span>
    </span>
  );
}

function LookFace({ look, size, className }: { look: BotLook; size: BotFaceSize; className?: string }) {
  return (
    <span aria-hidden="true" data-bot-face={`${look.animal}:${look.color}`} className={cn("flex shrink-0 overflow-hidden", SIZE[size], BOT_COLOR_CLASS[look.color], className)}>
      <img src={BOT_ANIMAL_SRC[look.animal]} alt="" draggable={false} className="size-full select-none" />
    </span>
  );
}

/** A bot's picture, read back from Hide Bot's sent files on the core's machine; its animal stands in until the picture is read, or when it cannot be. */
function BotPhoto({ photo, look, size, className }: { photo: DeskAttachment; look: BotLook; size: BotFaceSize; className?: string }) {
  const files = useMemo(() => [sentAttachment(photo.path, photo.bytes)], [photo.path, photo.bytes]);
  const url = useSentPictures(files, null)[0]?.preview;
  if (!url) return <LookFace look={look} size={size} className={className} />;
  return (
    <span aria-hidden="true" data-bot-face="photo" className={cn("flex shrink-0 overflow-hidden", SIZE[size], className)}>
      <img src={url} alt="" draggable={false} className="size-full select-none object-cover" />
    </span>
  );
}

/**
 * Hide Bot's face (PRD hide-bot-threads D-01): the blinking Hide icon
 * (`design/brand/hide-icon-blinking.svg`) wherever Hide Bot is named, the
 * sidebar row, the room's head, a reply's line, a Needs You row, the `@`
 * menu's thread and Settings › Bots; decorative, since `Hide Bot` stands
 * beside it. `HideMark` stays the Hide AI mark.
 */
export function HideBotFace({ className = "" }: { className?: string }) {
  return <img src={hideBotFace} alt="" aria-hidden="true" data-hide-bot-face="true" className={cn("size-(--size-icon) shrink-0 rounded-xs object-contain", className)} />;
}
