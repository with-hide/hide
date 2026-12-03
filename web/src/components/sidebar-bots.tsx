import { ChevronDownIcon, ChevronRightIcon, PlusIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import type { DeskBot } from "../snapshot";
import { BotFace } from "./bot-mark";
import { EntryContextMenu, type MenuEntry } from "./entry-menu";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

/** One bot's tile: the bot, and its dot (B2): orange while a row of it is in 내 차례, else blue while a reply is unread. */
export type BotTile = { bot: DeskBot; unread: boolean; turn: boolean };

export type BotTileAction = "open" | "settings" | "rename" | "read_all" | "delete";

/**
 * The sidebar's bot section (PRD Hide Bot 2 D-07, B1-B6, B12): under the tool rows and over the 프로젝트 | 태스크 |
 * PR switch, a head that folds it to its first row and a `+` that opens the bot settings window to make one, then a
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
  const grid = useRef<HTMLDivElement>(null);
  const columns = useGridColumns(grid, tiles.length);
  const shown = folded ? tiles.slice(0, columns) : tiles;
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
        <Button variant="ghost" size="sm" aria-expanded={!folded} data-sidebar-bots-fold="true" onClick={() => onFold(!folded)} className="h-(--size-control-sm) gap-xxs px-xs text-caption font-normal text-muted-foreground">
          {t("deskBots.section")}
          {folded ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
        </Button>
        <Hint label={reason ?? t("deskBots.add")}>
          <Button variant="ghost" size="icon-xs" aria-label={t("deskBots.add")} aria-disabled={reason ? true : undefined} data-sidebar-bots-add="true" onClick={reason ? undefined : onAdd} className="text-muted-foreground">
            <PlusIcon aria-hidden="true" />
          </Button>
        </Hint>
      </div>
      <div ref={grid} className="grid grid-cols-[repeat(auto-fill,minmax(var(--size-bot-tile-min),1fr))] gap-xxs" data-sidebar-bots-grid="true">
        {shown.map((tile) => {
          const { bot } = tile;
          const dot = tile.turn ? "turn" : tile.unread ? "unread" : null;
          const label = dot === "turn" ? t("deskBots.turn", { name: bot.name }) : dot === "unread" ? t("deskBots.unread", { name: bot.name }) : bot.name;
          return (
            <EntryContextMenu key={bot.id} asChild label={bot.name} items={() => menu(bot)} onSelect={(action) => onAction(bot.id, action)} disabled={reason !== null}>
              <span className="flex min-w-0">
                <Hint label={reason ? [bot.name, reason].join(", ") : selected === bot.id && leave ? leave.label : label} shortcut={selected === bot.id && leave ? leave.chord : null}>
                  <Button variant="ghost" aria-current={selected === bot.id ? "page" : undefined} aria-label={label} aria-disabled={reason ? true : undefined}
                    data-sidebar-bot={bot.id} data-sidebar-bot-dot={dot ?? undefined} onClick={reason ? undefined : () => onOpen(bot.id)}
                    className={cn("relative h-(--size-bot-tile) min-w-0 flex-1 flex-col items-center justify-center gap-xxs whitespace-normal rounded-md px-xxs py-xs font-normal", selected === bot.id ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground")}>
                    <BotFace bot={bot} size="face" />
                    <span className="line-clamp-2 w-full break-keep text-center text-micro leading-tight" data-sidebar-bot-name="true">{bot.name}</span>
                    {dot ? <span aria-hidden="true" data-bot-dot={dot} className={cn("absolute top-xs right-xs size-(--size-status-mark) rounded-full", dot === "turn" ? "bg-warning" : "bg-agent-working")} /> : null}
                  </Button>
                </Hint>
              </span>
            </EntryContextMenu>
          );
        })}
      </div>
    </section>
  );
}

/** How many columns the grid lays its tiles in at its width, read from the grid itself; folded, that many stand. */
function useGridColumns(grid: React.RefObject<HTMLDivElement | null>, count: number): number {
  const [columns, setColumns] = useState(count);
  useLayoutEffect(() => {
    const element = grid.current;
    if (!element) return;
    const read = () => {
      const tracks = getComputedStyle(element).gridTemplateColumns.split(" ").filter((track) => track !== "" && track !== "none").length;
      setColumns(tracks > 0 ? tracks : count);
    };
    read();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(read);
    observer.observe(element);
    return () => observer.disconnect();
  }, [grid, count]);
  return columns;
}
