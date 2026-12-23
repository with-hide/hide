import { ChevronDownIcon, ChevronRightIcon, PlusIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import type { DeskBot } from "../snapshot";
import { botTileDot } from "../deskBots";
import { BotFace, BotFaceWithDot } from "./bot-mark";
import { EntryContextMenu, type MenuEntry } from "./entry-menu";
import { SidebarSectionHead, type SidebarSectionMenuProps } from "./sidebar-section";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";
import { Badge } from "./ui/badge";
import { Keycap } from "./ui/keycap";
import { DIGITS } from "../shortcuts";

/** One bot's tile: the bot, and what its one dot reads (B2; operator 2026-12-04), 내 차례 before unread before at work. */
export type BotTile<Bot = DeskBot> = { bot: Bot; unread: boolean; turn: boolean; working: boolean };

export type BotTileAction = "open" | "settings" | "rename" | "read_all" | "delete";

/**
 * The sidebar's bot section (PRD Hide Bot 2 D-07, B1-B6, B12): under the tool rows and over the 프로젝트 | 태스크 |
 * PR switch, a head that folds it to the head alone and a `+` that opens a new bot's settings at the room's right, then a
 * tile per bot, its face and its name on one line, as many columns as the width holds (four at the ideal width). A tile carries no
 * state words, only its dot; the one in front is selected, and pressing it again leaves Hide Bot. `off` is why the device in front has no bots here (an
 * SSH device's sidebar), drawn dimmed with that reason. Drawn from props, so a test renders it without the stores.
 */
export function SidebarBots({ tiles, selected, leave = null, folded, off, numbered = false, onOpen, onFold, onAdd, onAction, sectionMenu, className }: {
  tiles: readonly BotTile[];
  selected: string | null;
  /** The selected tile's hint, where pressing it again goes, with its chord (PRD desk-2-ui D-32). */
  leave?: { label: string; chord: string | null } | null;
  folded: boolean;
  off?: readonly string[] | null;
  /** An ⌥⇧ hold shows each tile's number, the order ⌥⇧n opens them in (`numberedBots`). */
  numbered?: boolean;
  onOpen: (bot: string) => void;
  onFold: (folded: boolean) => void;
  onAdd: () => void;
  onAction: (bot: string, action: BotTileAction) => void;
  /** Section `⋯` menu actions; absent in standalone fixtures. */
  sectionMenu?: SidebarSectionMenuProps;
  className?: string;
}) {
  const { t } = useInterfaceTranslation();
  // The fold's hint gives way while the pointer is on the Beta chip, which says its own line.
  const [onBeta, setOnBeta] = useState(false);
  const reason = off && off.length > 0 ? off.join("\n") : null;
  const menu = (bot: DeskBot): MenuEntry<BotTileAction>[] => [
    { id: "open", label: t("deskBots.menu.open"), unavailable: null },
    { id: "settings", label: t("deskBots.menu.settings"), unavailable: null },
    { id: "rename", label: t("deskBots.menu.rename"), unavailable: null },
    { id: "read_all", label: t("deskBots.menu.readAll"), unavailable: null },
    { id: "delete", label: t("deskBots.menu.delete"), unavailable: bot.default ? t("deskBots.menu.defaultKept") : null, separated: true, destructive: true },
  ];
  return (
    <section
      aria-label={t("deskBots.section")}
      data-sidebar-bots="true"
      data-sidebar-section="bots"
      data-sidebar-bots-folded={folded ? "true" : undefined}
      data-sidebar-section-folded={folded ? "true" : undefined}
      aria-disabled={reason ? true : undefined}
      className={cn(
        "shrink-0 px-sm",
        !folded && "pb-xs",
        sectionMenu ? undefined : "border-b border-border",
        reason && "opacity-(--opacity-disabled)",
        className,
      )}
    >
      <SidebarSectionHead
        section="bots"
        folded={folded}
        menu={sectionMenu}
        className="px-none"
        lead={
          <Hint label={folded ? t("deskBots.unfold") : t("deskBots.fold")} active={!onBeta}>
            <Button variant="ghost" size="sm" aria-expanded={!folded} data-sidebar-bots-fold="true" data-sidebar-section-fold="bots" onClick={() => onFold(!folded)} className="h-(--size-control-sm) gap-xxs px-xs text-micro font-medium text-muted-foreground">
              {t("deskBots.section")}
              <BetaChip onHover={setOnBeta} />
              {folded ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
            </Button>
          </Hint>
        }
        end={
          <Hint label={reason ?? t("deskBots.add")}>
            <Button variant="ghost" size="icon-xs" aria-label={t("deskBots.add")} aria-disabled={reason ? true : undefined} data-sidebar-bots-add="true" onClick={reason ? undefined : onAdd} className="text-muted-foreground">
              <PlusIcon aria-hidden="true" />
            </Button>
          </Hint>
        }
      />
      {folded ? null : <div className="grid grid-cols-[repeat(auto-fill,minmax(var(--size-bot-tile-min),1fr))] gap-xxs" data-sidebar-bots-grid="true">
        {tiles.map((tile, index) => {
          const { bot } = tile;
          const dot = botTileDot(tile);
          const label = dot === "turn" ? t("deskBots.turn", { name: bot.name }) : dot === "unread" ? t("deskBots.unread", { name: bot.name }) : dot === "working" ? t("deskBots.working", { name: bot.name }) : bot.name;
          return (
            <EntryContextMenu key={bot.id} asChild label={bot.name} items={() => menu(bot)} onSelect={(action) => onAction(bot.id, action)} disabled={reason !== null}>
              <span className="flex min-w-0">
                <Hint label={reason ? [bot.name, reason].join(", ") : selected === bot.id && leave ? `${bot.name} · ${leave.label}` : label} shortcut={selected === bot.id && leave ? leave.chord : null}>
                  <Button variant="ghost" aria-current={selected === bot.id ? "page" : undefined} aria-label={label} aria-disabled={reason ? true : undefined}
                    data-sidebar-bot={bot.id} data-sidebar-bot-dot={dot ?? undefined} onClick={reason ? undefined : () => onOpen(bot.id)}
                    className={botTileClass("desktop", selected === bot.id)}>
                    <BotTileBody face={<BotFace bot={bot} size="face" />} name={bot.name} dot={dot} size="desktop">
                      {numbered && !reason && index < DIGITS.length ? <Keycap number={DIGITS[index]!} /> : null}
                    </BotTileBody>
                  </Button>
                </Hint>
              </span>
            </EntryContextMenu>
          );
        })}
      </div>}
    </section>
  );
}

/**
 * A bot tile's press: the sidebar's, the same height whatever its name's length, and the phone's at a finger's size over
 * its 에이전트 tab's list (operator 2026-12-07, mission-135).
 */
export function botTileClass(size: "desktop" | "phone", selected = false): string {
  return cn(
    "relative min-w-0 flex-col items-center justify-start gap-xs whitespace-normal rounded-md px-xxs font-normal",
    size === "phone" ? "h-auto min-w-(--size-bot-tile-phone-min) pt-sm pb-xs" : "h-(--size-bot-tile) flex-1 pt-xs",
    selected ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground",
  );
}

/**
 * What a bot tile shows: every face at the same height a step under the tile's top, its name one step under it, on one
 * line ending in `…` in the sidebar, where four tiles share a row and the whole name is the tile's hint (operator
 * 2026-12-20), and in up to two lines on the phone (operator 2026-12-04, Doop BotTile); the dot sits on the face's
 * upper-right corner, cut out of it (operator 2026-12-05). `face` is the face at the tile's size, the sidebar's or the phone's.
 */
export function BotTileBody({ face, name, dot, size, children }: { face: ReactNode; name: string; dot: ReturnType<typeof botTileDot>; size: "desktop" | "phone"; children?: ReactNode }) {
  return (
    <>
      <BotFaceWithDot face={face} badge={dot ? { dot } : null} />
      <span className={cn("w-full text-center text-micro leading-tight", size === "phone" ? "line-clamp-2 break-keep" : "truncate")} data-sidebar-bot-name="true">{name}</span>
      {children}
    </>
  );
}

/**
 * The bot section's Beta chip (PRD external-connections B45, D-44; beta-chip.html, candidate A): grey words in a thin
 * outline right after the head's `봇`, the same word in every language, kept while the section is folded. It has no
 * action of its own and sits inside the fold button, so a press anywhere on `봇 Beta ▾` folds the section. Hovered it says what beta means, and a screen reader hears
 * the same line in place of the word.
 */
function BetaChip({ onHover }: { onHover: (on: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("deskBots.beta.hint")}>
      <Badge variant="outline" className="px-xxs font-normal text-muted-foreground" onPointerEnter={() => onHover(true)} onPointerLeave={() => onHover(false)} data-sidebar-bots-beta="true">
        <span aria-hidden="true">{t("deskBots.beta")}</span>
        <span className="sr-only">{t("deskBots.beta.hint")}</span>
      </Badge>
    </Hint>
  );
}
