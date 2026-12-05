import { RepeatIcon, UserIcon } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import hideBotFace from "../../../design/brand/hide-icon.svg";
import { AgentLogo } from "../AgentLogo";
import { agentProductName } from "../agentAdapters";
import { useInterfaceTranslation } from "../i18n/client";
import { BOT_ANIMAL_SRC, BOT_COLOR_CLASS, botLook, deskBotFace, type BotLook, type BotModeKind } from "../bots";
import { sentAttachment } from "../deskComposer";
import { cn } from "../lib/utils";
import { useSentPictures } from "../sentPictures";
import type { DeskAttachment, RowMark } from "../snapshot";
import { MarkCircle } from "./mark-shapes";
import { markLook } from "./status-mark";

/**
 * `large` is the head of a bot's settings window, `app` the phone bot tab's
 * tile, an app icon's size, `tile` a device tile's size (the rail, Settings'
 * rows and the phone's room head), `face` a sidebar bot tile's and the
 * settings window's animal picker, `row` a menu row's mark and a bot room's
 * head, `line` a mark inside a line of text, `badge` the corner of an agent's
 * logo (where Hide AI's owl sits) and `mark` an agent mark's own size,
 * standing in for the logo while logos are hidden; `message` is the face
 * column of a thread's message and a room's post, and `bar` the face of a
 * post's reply bar (Doop page `가독성 (Slack처럼) 12-03`, Avatar s28 and s20).
 */
const SIZE = {
  large: "size-(--size-bot-face-large) rounded-lg",
  app: "size-(--size-mobile-app-icon) rounded-xl",
  tile: "size-(--size-icon-button-standard) rounded-md",
  face: "size-(--size-bot-face-tile) rounded-lg",
  row: "size-(--size-icon-lg) rounded-sm",
  line: "size-(--size-icon) rounded-xs",
  badge: "size-(--size-hide-badge) rounded-xs",
  mark: "size-(--size-agent-badge-compact) rounded-xs",
  message: "size-(--size-control) rounded-md",
  bar: "size-(--size-icon-lg) rounded-sm",
} as const;

export type BotFaceSize = keyof typeof SIZE;

/** A Hide Bot as its face reads it (`DeskBot`'s fields). */
export type DeskBotFaceOf = { default: boolean; name: string; look: BotLook | null; photo: DeskAttachment | null };

type BotFaceProps = {
  size: BotFaceSize;
  mode?: BotModeKind;
  /** The agent that wrote a message, whose logo goes at the message face's lower-right corner. */
  agent?: string | null;
  className?: string;
} & ({ name: string; bot?: undefined } | { bot: DeskBotFaceOf; name?: undefined });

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
export function BotFace({ name, bot, size, mode, agent = null, className }: BotFaceProps) {
  if (agent && size === "message") {
    // The logo sits on the face's corner as it is, with no ring or ground around it (operator 2026-12-05).
    return (
      <span aria-hidden="true" className={cn("relative flex shrink-0", className)} data-bot-face-agent={agent}>
        {bot ? <BotFace bot={bot} size={size} /> : <BotFace name={name} size={size} />}
        <span className="pointer-events-none absolute -right-xxs -bottom-xxs flex rounded-xs">
          <AgentLogo kind={agent} className="size-(--size-bot-face-badge-message)!" />
        </span>
      </span>
    );
  }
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
      <span data-bot-full="true" className="absolute -right-xxs -bottom-xxs flex size-(--size-rail-badge) items-center justify-center rounded-xs bg-primary text-primary-foreground">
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
 * The default bot's face, Hide (PRD hide-bot-threads D-01; Hide Bot 2 B6,
 * D-19): the Hide icon at rest (`design/brand/hide-icon.svg`, never the
 * blinking one, since a face at rest does not move) wherever Hide is named,
 * its sidebar tile, the room's head, a reply's line, a Needs You row, the
 * `@` menu's thread and Settings › Bots; decorative, since its name stands
 * beside it. `HideMark` stays the Hide AI mark.
 */
export function HideBotFace({ className = "" }: { className?: string }) {
  return <img src={hideBotFace} alt="" aria-hidden="true" data-hide-bot-face="true" className={cn("size-(--size-icon) shrink-0 rounded-xs object-contain", className)} />;
}

/**
 * The operator's own face where a post or a message stands beside the bot's (Doop Avatar `me`): `나` on the face tile (`--face-tile`),
 * a `message` face's size, radius and weight. Decorative: the name `나` stands beside it.
 */
export function MyFace({ className }: { className?: string }) {
  const { t } = useInterfaceTranslation();
  return <span aria-hidden="true" data-my-face="true" className={cn("flex size-(--size-control) shrink-0 items-center justify-center rounded-md bg-face-tile text-caption font-semibold text-subtle-foreground", className)}>{t("desk.list.me")}</span>;
}

/**
 * An automation's face where its post stands in a bot's room (PRD bot-automation B9, Doop ①): the repeat mark on the
 * quiet tile `나` stands on, so the post reads as the automation's, not the operator's. Decorative: its name stands beside it.
 */
export function AutomationFace({ className }: { className?: string }) {
  return (
    <span aria-hidden="true" data-automation-face="true" className={cn("flex size-(--size-control) shrink-0 items-center justify-center rounded-md bg-secondary text-subtle-foreground", className)}>
      <RepeatIcon className="size-(--size-icon)" />
    </span>
  );
}

/**
 * A bot's dot on its face's upper-right corner (PRD Hide Bot 2 B2; operator 2026-12-03): orange while a line of its
 * threads stands in 내 차례, green while a reply is unread (something finished to see; blue is work in progress, operator
 * 2026-12-04), with no ring around it (operator 2026-12-05).
 * The sidebar's tile, a room's unread post and the phone's both wear the same one. Given a `mark` instead, the core's status mark of a
 * thread the face stands for (a reply bar's, operator 2026-12-04) in the same place and size, in that mark's own
 * colour and breath (`markLook`), dimmed when `read`; a thread at rest wears the faint ring a resting row does
 * (final.html 3).
 */
type BotDotProps = ({ dot: "turn" | "unread"; mark?: undefined } | { mark: RowMark; dot?: undefined }) & { read?: boolean; className?: string } & Record<`data-${string}`, string | undefined>;

export function BotDot({ dot, mark, read = false, className, ...data }: BotDotProps) {
  const look = mark === undefined ? null : markLook(mark);
  if (mark !== undefined && look === null) return null;
  return (
    <span aria-hidden="true" data-bot-dot={dot ?? "mark"} data-mark={mark} data-mark-read={read ? "true" : undefined} {...data}
      className={cn("size-(--size-hide-badge) shrink-0 rounded-full", dot === "turn" ? "bg-warning" : dot === "unread" ? "bg-success" : "bg-background", read && "opacity-(--opacity-read-turn)", className)}>
      {look ? (
        <svg viewBox="0 0 12 12" className="block size-full">
          <MarkCircle filled={look.filled} working={look.working} fullSize className={look.className} />
        </svg>
      ) : null}
    </span>
  );
}

/** A bot's face and status corner, with the replying agent's logo in the lower corner of a reply line. */
export function BotFaceWithDot({ face, badge, agent, size = "tile", className }: {
  face: ReactNode;
  badge: BotDotProps | null;
  agent?: string | null;
  size?: "tile" | "reply";
  className?: string;
}) {
  const reply = size === "reply";
  const replyAgent = reply ? agent : null;
  return (
    <span className={cn("relative flex shrink-0", replyAgent && "mr-xs", className)} data-bot-face-with-dot={size}>
      {face}
      {badge ? (
        <BotDot {...badge} className={cn("absolute -top-xxs -right-xxs", reply && "size-(--size-status-mark)", badge.className)} />
      ) : null}
      {replyAgent ? (
        <span className="pointer-events-none absolute -right-xs -bottom-xs flex rounded-(--radius-reply-bar-agent)" data-bot-reply-agent={replyAgent}>
          <AgentLogo kind={replyAgent} className="size-(--size-agent-mark)! rounded-(--radius-reply-bar-agent)!" />
          <span className="sr-only">{agentProductName(replyAgent)}</span>
        </span>
      ) : null}
    </span>
  );
}

/**
 * The default Hide Bot's face as a line glyph, at an icon's size in the text colour: the rounded head and its two eyes, drawn as a
 * lucide icon is, so it stands among them, as the phone bar's 봇 tab does (mission-131, operator 2026-12-05). Decorative.
 */
export function BotFaceGlyph({ className }: { className?: string; "aria-hidden"?: "true" }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" className={className} data-bot-face-glyph="">
      <path d="M5 9.5a7 7 0 0 1 14 0V15a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4z" />
      <circle cx="9.3" cy="12" r="1.4" fill="currentColor" stroke="none" />
      <circle cx="14.7" cy="12" r="1.4" fill="currentColor" stroke="none" />
    </svg>
  );
}
