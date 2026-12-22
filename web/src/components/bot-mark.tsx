import { ClockIcon, RepeatIcon } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import hideBotFace from "../../../design/brand/hide-icon.svg";
import { AgentLogo } from "../AgentLogo";
import { agentProductName } from "../agentAdapters";
import type { AutoKind } from "../autoCard";
import { useInterfaceTranslation } from "../i18n/client";
import { BOT_ANIMAL_SRC, BOT_COLOR_CLASS, botLook, deskBotFace, type BotLook } from "../bots";
import { sentAttachment } from "../deskComposer";
import { cn } from "../lib/utils";
import { useSentPictures } from "../sentPictures";
import type { DeskAttachment } from "../snapshot";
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
  phone: "size-(--size-bot-face-phone) rounded-xl",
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
  /** The agent that wrote a message, whose logo goes at the message face's lower-right corner. */
  agent?: string | null;
  className?: string;
} & ({ name: string; bot?: undefined } | { bot: DeskBotFaceOf; name?: undefined });

/**
 * A bot's face (PRD Hide Bot 2 D-19): an outside tool's bot (`name`) wears
 * the animal and tile colour its name gives (`botLook`), so the same bot
 * looks the same wherever it is drawn; a Hide Bot (`bot`) wears Hide's own
 * icon when it is the default bot, else the picture it was given, else the
 * animal and colour picked or read from its name (`deskBotFace`). Decorative: its name
 * is always beside it or in the control's accessible name.
 */
/**
 * Each face size's corner badge, set once in `web/src/index.css` (`badge-corner-*`): its size, how far it stands out
 * past the face's edges, the cutout's width and its corner radius. The badge is placed and sized from these, and the
 * face's hole (`badge-hole-top`, `badge-hole-bottom`) is cut from the same ones, so neither can drift from the other.
 */
const CORNER = {
  tileDot: "badge-corner-tile-dot",
  replyDot: "badge-corner-reply-dot",
  replyAgent: "badge-corner-reply-agent",
  messageAgent: "badge-corner-message-agent",
  markAutomation: "badge-corner-mark-automation",
} as const;

/** A badge on the face's lower-right corner, placed and sized from its `CORNER`. */
const BOTTOM_BADGE = "pointer-events-none absolute -right-(--badge-bottom-out) -bottom-(--badge-bottom-out) flex size-(--badge-bottom-size) rounded-(--badge-bottom-radius)";

export function BotFace({ name, bot, size, agent = null, className }: BotFaceProps) {
  if (agent && size === "message") {
    // The logo sits on the face's corner, cut out of the face (`badge-hole-bottom`), so the message's own fill shows round it.
    return (
      <span aria-hidden="true" className={cn("relative flex shrink-0", CORNER.messageAgent, className)} data-bot-face-agent={agent}>
        <span className="flex badge-hole-bottom" data-bot-face-hole="agent">
          {bot ? <BotFace bot={bot} size={size} /> : <BotFace name={name} size={size} />}
        </span>
        <span className={BOTTOM_BADGE}>
          <AgentLogo kind={agent} className="size-(--badge-bottom-size)! rounded-(--badge-bottom-radius)!" />
        </span>
      </span>
    );
  }
  const face = bot ? deskBotFace(bot) : { kind: "look" as const, look: botLook(name) };
  const drawn =
    face.kind === "hide" ? (
      <span aria-hidden="true" data-bot-face="hide" className={cn("flex shrink-0 overflow-hidden", SIZE[size], className)}>
        <HideBotFace className="size-full rounded-none" />
      </span>
    ) : face.kind === "photo" ? (
      <BotPhoto photo={face.photo} look={bot?.look ?? botLook(bot?.name ?? "")} size={size} className={className} />
    ) : (
      <LookFace look={face.look} size={size} className={className} />
    );
  return drawn;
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
 * An automation's face where its post stands in a bot's room (PRD bot-automation B9, Doop ①): the repeat mark in the
 * foreground colour on an outlined tile, where `나` stands on a filled one, so a scheduled post stands apart from the
 * operator's at a glance (operator 2026-12-06). It takes no colour: the automation colour (`--automation-once`) says
 * an automation runs once, and a room's post may come from a repeating one. Decorative: its name stands beside it.
 */
export function AutomationFace({ className }: { className?: string }) {
  return (
    <span aria-hidden="true" data-automation-face="true" className={cn("flex size-(--size-control) shrink-0 items-center justify-center rounded-md border border-border text-foreground", className)}>
      <RepeatIcon className="size-(--size-icon)" />
    </span>
  );
}

/**
 * A bot's own face, since the bot does the work, wearing an automation's mark where a message wears its agent's logo, cut out
 * of the face as that logo is: on an automation's post in its bot's conversation (`message`, contract B16), and on the row of
 * a thread an automation wakes (`mark`, `ThreadBotFace`; operator 2026-12-23), where `clock` is a once time or a bot's
 * follow-up in the once colour, as `AutomationMark` draws one. Decorative: words beside it name the automation.
 */
export function AutomationBotFace({ bot, kind = "repeat", size = "message", className }: { bot: DeskBotFaceOf; kind?: AutoKind; size?: "message" | "mark"; className?: string }) {
  const Icon = kind === "clock" ? ClockIcon : RepeatIcon;
  return (
    <span aria-hidden="true" data-automation-face="bot" data-auto-kind={kind} className={cn("relative flex shrink-0", size === "mark" ? CORNER.markAutomation : CORNER.replyAgent, className)}>
      <span className="flex badge-hole-bottom"><BotFace bot={bot} size={size} /></span>
      {/* The small face's mark takes a heavier line, which the same stroke would lose at its size. */}
      <span className={cn(BOTTOM_BADGE, "items-center justify-center", kind === "clock" ? "text-automation-once" : "text-foreground")}><Icon className="size-full" strokeWidth={size === "mark" ? 3 : 2.5} /></span>
    </span>
  );
}

/**
 * An outside connection's face (PRD external-connections D-34, B11; final3.html ①, ③): the first letter of its name on a
 * dashed tile, in the slot an automation's face takes, so a post, a row or a request reads as the connection's, never
 * the operator's, and a tile that is no Hide bot. `size` is a thread's message face (`message`), a settings or phone
 * row's (`tile`), or an overview row's (`row`). Decorative: the name stands beside it.
 */
export function ConnectionFace({ name, size = "message", className }: { name: string; size?: "message" | "tile" | "row"; className?: string }) {
  const letter = Array.from(name.trim())[0]?.toUpperCase() ?? "?";
  return (
    <span
      aria-hidden="true"
      data-connection-face="true"
      className={cn(
        "flex shrink-0 items-center justify-center border border-dashed border-muted-foreground font-semibold text-subtle-foreground",
        size === "message" ? "size-(--size-control) rounded-md text-caption" : size === "tile" ? "size-(--size-icon-button-standard) rounded-md text-caption" : "size-(--size-icon-lg) rounded-sm text-micro",
        className,
      )}
    >
      {letter}
    </span>
  );
}

/**
 * A bot's dot on its face's upper-right corner (PRD Hide Bot 2 B2; operator 2026-12-03): orange while a line of its
 * threads stands in 내 차례, green while a reply is unread (something finished to see; blue is work in progress, operator
 * 2026-12-04), cut out of the face it stands on (`BotFaceWithDot`, operator 2026-12-05); the dot itself paints no ring.
 * The sidebar's tile, a room's unread post and the phone's both wear the same one. `working` is the status mark of
 * work in progress in the same place and size, grey and breathing (`markLook("going")`), over whatever the hole shows.
 * A reply bar draws its thread's mark before `답글 n` instead (`StatusMark`, operator 2026-12-05).
 */
type BotDotProps = { dot: "turn" | "unread" | "working"; className?: string } & Record<`data-${string}`, string | undefined>;

const WORKING = markLook("going")!;

export function BotDot({ dot, className, ...data }: BotDotProps) {
  return (
    <span aria-hidden="true" data-bot-dot={dot} data-mark={dot === "working" ? "going" : undefined} {...data}
      className={cn("size-(--size-hide-badge) shrink-0 rounded-full", dot === "turn" ? "bg-warning" : dot === "unread" && "bg-success", className)}>
      {dot === "working" ? (
        <svg viewBox="0 0 12 12" className="block size-full">
          <MarkCircle filled={WORKING.filled} working fullSize className={WORKING.className} />
        </svg>
      ) : null}
    </span>
  );
}

/**
 * A bot's face and status corner, with the replying agent's logo in the lower corner of a reply line. Each badge is cut
 * out of the face as a hole of its own shape (`badge-hole-top`, `badge-hole-bottom` in `web/src/index.css`), so the
 * surface under the face, with any hover or selection on it, shows round the badge; at the reply size the cutout is
 * the thinner one (`--size-reply-bar-badge-ring`).
 */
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
    <span className={cn("relative flex shrink-0", badge && (reply ? CORNER.replyDot : CORNER.tileDot), replyAgent && ["mr-xs", CORNER.replyAgent], className)} data-bot-face-with-dot={size}>
      <span className={cn("flex", badge && "badge-hole-top")} data-bot-face-hole={badge ? "dot" : undefined}>
        <span className={cn("flex", replyAgent && "badge-hole-bottom")} data-bot-face-hole={replyAgent ? "agent" : undefined}>
          {face}
        </span>
      </span>
      {badge ? <BotDot {...badge} className={cn("absolute -top-(--badge-top-out) -right-(--badge-top-out) size-(--badge-top-size)", badge.className)} /> : null}
      {replyAgent ? (
        <span className={BOTTOM_BADGE} data-bot-reply-agent={replyAgent}>
          <AgentLogo kind={replyAgent} className="size-(--badge-bottom-size)! rounded-(--badge-bottom-radius)!" />
          <span className="sr-only">{agentProductName(replyAgent)}</span>
        </span>
      ) : null}
    </span>
  );
}

/**
 * A small mark (an icon, a file's kind) wearing a dot on its upper-right corner, cut out of the mark the way a bot's face
 * wears its dot (`badge-corner-reply-dot`, `badge-hole-top`), so the dot never covers the glyph: a Hide Bot thread's panel
 * toggle and its list's 볼 것 lines (operator, mission-141 gate d1). `dot` is the mark drawn there (a `StatusMark`), sized
 * by the corner; none draws the mark alone.
 */
export function MarkWithCornerDot({ dot, children, className }: { dot: ReactNode; children: ReactNode; className?: string }) {
  return (
    <span className={cn("relative flex shrink-0", dot ? CORNER.replyDot : null, className)} data-corner-dot={dot ? "true" : undefined}>
      <span className={cn("flex", dot ? "badge-hole-top" : null)}>{children}</span>
      {dot ? <span className="absolute -top-(--badge-top-out) -right-(--badge-top-out) flex size-(--badge-top-size) items-center justify-center [&>*]:size-full">{dot}</span> : null}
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
