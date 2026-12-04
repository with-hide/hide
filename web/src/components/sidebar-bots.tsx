import { ChevronDownIcon, ChevronRightIcon, PlusIcon } from "lucide-react";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import type { DeskBot } from "../snapshot";
import { BotDot, BotFace } from "./bot-mark";
import { EntryContextMenu, type MenuEntry } from "./entry-menu";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

/** One bot's tile: the bot, and what its one dot reads (B2; operator 2026-12-04), 내 차례 before unread before at work. */
export type BotTile = { bot: DeskBot; unread: boolean; turn: boolean; working: boolean };

export type BotTileAction = "open" | "settings" | "rename" | "read_all" | "delete";

/**
 * The sidebar's bot section (PRD Hide Bot 2 D-07, B1-B6, B12): under the tool rows and over the 프로젝트 | 태스크 |
 * PR switch, a head that folds it to the head alone and a `+` that opens the bot settings window to make one, then a
 * tile per bot, its face and its name in up to two lines, as many columns as the width holds. A tile carries no
 * state words, only its dot; the one in front is selected, and pressing it again leaves Hide Bot. `off` is why the device in front has no bots here (an
 * SSH device's sidebar), drawn dimmed with that reason. Drawn from props, so a test renders it without the stores.
 */
export function SidebarBots({ tiles, selected, leave = null, folded, off, onOpen, onFold, onAdd, onAction }: {
  tiles: readonly BotTile[];
  selected: string | null;
  /** The selected tile's hint, where pressing it again goes, with its chord (PRD desk-2-ui D-32). */
  leave?: { label: string; chord: string | null } | null;
  folded: boolean;
  off?: readonly string[] | null;
  onOpen: (bot: string) => void;
  onFold: (folded: boolean) => void;
  onAdd: () => void;
  onAction: (bot: string, action: BotTileAction) => void;
}) {
  const { t } = useInterfaceTranslation();
  const reason = off && off.length > 0 ? off.join("\n") : null;
  const menu = (bot: DeskBot): MenuEntry<BotTileAction>[] => [
    { id: "open", label: t("deskBots.menu.open"), unavailable: null },
    { id: "settings", label: t("deskBots.menu.settings"), unavailable: null },
    { id: "rename", label: t("deskBots.menu.rename"), unavailable: null },
    { id: "read_all", label: t("deskBots.menu.readAll"), unavailable: null },
    { id: "delete", label: t("deskBots.menu.delete"), unavailable: bot.default ? t("deskBots.menu.defaultKept") : null, separated: true, destructive: true },
  ];
  return (
    <section aria-label={t("deskBots.section")} data-sidebar-bots="true" data-sidebar-bots-folded={folded ? "true" : undefined} aria-disabled={reason ? true : undefined}
      className={cn("shrink-0 border-b border-border px-sm pb-xs", reason && "opacity-(--opacity-disabled)")}>
      <div className="flex h-(--size-control) items-center justify-between">
        <Hint label={folded ? t("deskBots.unfold") : t("deskBots.fold")}>
          <Button variant="ghost" size="sm" aria-expanded={!folded} data-sidebar-bots-fold="true" onClick={() => onFold(!folded)} className="h-(--size-control-sm) gap-xxs px-xs text-caption font-normal text-muted-foreground">
            {t("deskBots.section")}
            {folded ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
          </Button>
        </Hint>
        <Hint label={reason ?? t("deskBots.add")}>
          <Button variant="ghost" size="icon-xs" aria-label={t("deskBots.add")} aria-disabled={reason ? true : undefined} data-sidebar-bots-add="true" onClick={reason ? undefined : onAdd} className="text-muted-foreground">
            <PlusIcon aria-hidden="true" />
          </Button>
        </Hint>
      </div>
      {folded ? null : <div className="grid grid-cols-[repeat(auto-fill,minmax(var(--size-bot-tile-min),1fr))] gap-xxs" data-sidebar-bots-grid="true">
        {tiles.map((tile) => {
          const { bot } = tile;
          const dot = tile.turn ? "turn" : tile.unread ? "unread" : tile.working ? "working" : null;
          const label = dot === "turn" ? t("deskBots.turn", { name: bot.name }) : dot === "unread" ? t("deskBots.unread", { name: bot.name }) : dot === "working" ? t("deskBots.working", { name: bot.name }) : bot.name;
          return (
            <EntryContextMenu key={bot.id} asChild label={bot.name} items={() => menu(bot)} onSelect={(action) => onAction(bot.id, action)} disabled={reason !== null}>
              <span className="flex min-w-0">
                <Hint label={reason ? [bot.name, reason].join(", ") : selected === bot.id && leave ? `${bot.name} · ${leave.label}` : label} shortcut={selected === bot.id && leave ? leave.chord : null}>
                  <Button variant="ghost" aria-current={selected === bot.id ? "page" : undefined} aria-label={label} aria-disabled={reason ? true : undefined}
                    data-sidebar-bot={bot.id} data-sidebar-bot-dot={dot ?? undefined} onClick={reason ? undefined : () => onOpen(bot.id)}
                    className={cn("relative h-(--size-bot-tile) min-w-0 flex-1 flex-col items-center justify-start gap-xs whitespace-normal rounded-md px-xxs pt-sm font-normal", selected === bot.id ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground")}>
                    {/* Every face stands at the same height a step under the tile's top, its name one step under it, however many lines the name takes (operator 2026-12-04, Doop BotTile); the dot sits on the face's upper-right corner, in a ring of the sidebar (operator 2026-12-03). */}
                    <span className="relative flex shrink-0">
                      <BotFace bot={bot} size="face" />
                      {/* At work is the status mark's own grey breathing dot, over the sidebar's ground as it fades. */}
                      {dot === "working" ? <BotDot mark="going" className="absolute -top-xxs -right-xxs bg-sidebar ring-sidebar" /> : dot ? <BotDot dot={dot} className="absolute -top-xxs -right-xxs ring-sidebar" /> : null}
                    </span>
                    <span className="line-clamp-2 w-full break-keep text-center text-micro leading-tight [overflow-wrap:anywhere]" data-sidebar-bot-name="true">{bot.name}</span>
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
