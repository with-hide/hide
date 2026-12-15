import { EllipsisIcon, KeyboardIcon, PlusIcon } from "lucide-react";
import { useMemo, useRef, useState, type ReactNode } from "react";
import { callAccess, type MadeBot } from "../../accessCall";
import type { Actions } from "../../actions";
import { botThreads, rowBot } from "../../deskBots";
import { fromOutside } from "../../deskNow";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { agoText, sentenceText } from "../../externalTools";
import { cn } from "../../lib/utils";
import { ConnectDialog, SentenceDialog, type ConnectBot } from "../../settings/ConnectDialog";
import type { AccessConnection, AccessInvite, DeskBotThreads, DeskJob, DeskOutsidePlace, DeskThreadRow, DeskThreadSource, DeskThreadsSection } from "../../snapshot";
import { useShellStore } from "../../store";
import { useThreadPages } from "../../useThreadPages";
import { ConnectionFace } from "../bot-mark";
import { useMinuteClock, useRemaining } from "../elapsed";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "../entry-menu";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { ReadState, useReadOn } from "./all-threads";
import { GLANCE_ROW, GlanceGroup, GlancePageFrame, GlanceSlot } from "./glance-panel";
import { ThreadRow, type ThreadRowPresses } from "./thread-row";

// `개요 › 외부 대화` (contract B17, drawing 18): the bot's talk from outside, grouped by where it came from, its hotkey's
// first, then each connection, each program of this computer and a terminal, the one that moved last first. A live
// connection stands with no thread yet, its `⋯` and right-click holding `끊기`; a cut one stays while it has a thread. A
// code that waits for its AI, or ran out, is a row over `＋ 연결하기` (PRD external-connections B1, B3, B5). What needs the
// operator also stands in 개요's 내 차례. Only this machine's own window makes, copies or disconnects (B38).

/** One group: where its talk came from, the connection while it stands, and how many threads came, null until all were read. */
type Place = Omit<DeskOutsidePlace, "threads"> & { threads: number | null; connection: AccessConnection | null };

/** Whether a thread came from `place`: a connection is its id, a program its name. */
function cameFrom(row: DeskThreadRow, { place, id, name }: Pick<DeskOutsidePlace, "place" | "id" | "name">): boolean {
  if (row.source !== place) return false;
  if (place === "connection") return row.opener.kind === "connection" && row.opener.id === id;
  return place !== "program" || (row.opener.kind === "operator" && row.opener.from === name);
}

/** Where a thread came from, as the core would list it. */
function placeOf(row: DeskThreadRow): DeskOutsidePlace | null {
  if (!row.source || row.source === "conversation") return null;
  const named = row.source === "connection" && row.opener.kind === "connection" ? { id: row.opener.id, name: row.opener.name } : row.source === "program" && row.opener.kind === "operator" && row.opener.from ? { name: row.opener.from } : {};
  return { place: row.source, ...named, threads: 1, last_at_unix_ms: row.last_at_unix_ms };
}

/**
 * The places, as the core lists them; then any other that a thread of `rows` came from, one past the core's cap or every
 * one on a core before `outside`, its number said once every thread was read (`whole`); then the connections that have
 * not talked yet.
 */
function places(outside: readonly DeskOutsidePlace[], rows: readonly DeskThreadRow[], connections: readonly AccessConnection[], whole: boolean): Place[] {
  const others: DeskOutsidePlace[] = [];
  for (const row of rows) {
    const place = [...outside, ...others].some((one) => cameFrom(row, one)) ? null : placeOf(row);
    if (place) others.push(place);
  }
  const listed = [...outside, ...others];
  const standing = (place: DeskOutsidePlace) => (place.place === "connection" ? (connections.find((one) => one.id === place.id) ?? null) : null);
  const talked = new Set(listed.map((place) => place.id));
  return [
    ...outside.map((place) => ({ ...place, connection: standing(place) })),
    ...others.map((place) => ({ ...place, threads: whole ? rows.filter((row) => cameFrom(row, place)).length : null, connection: standing(place) })),
    ...connections.filter((one) => !talked.has(one.id)).map((one) => ({ place: "connection" as const, id: one.id, name: one.name, threads: 0, last_at_unix_ms: one.last_used_ms, connection: one })),
  ];
}

/** The rows the window holds of the bot's talk from outside: its hotkey's conversation first, then the others. */
export function outsideRows(section: DeskThreadsSection | null, bot: string): DeskThreadRow[] {
  return [...(section?.sources ?? []), ...(section?.rows ?? []), ...(section?.live_rows ?? [])].filter((row) => fromOutside(row) && rowBot(row) === bot);
}

/** How many places the bot's talk from outside comes from, its line's number: a live connection that has not talked is one. A core before `outside` names none, so what the window holds (`rows`) does. */
export function outsideCount(own: Pick<DeskBotThreads, "outside" | "outside_more"> | null, rows: readonly DeskThreadRow[], connections: readonly AccessConnection[]): number {
  return places(own?.outside ?? [], own?.outside ? [] : rows, connections, true).length + (own?.outside_more ?? 0);
}

export function OutsideTalks({ bot, sources, connections, invites, own, connectable, jobs, presses, actions, onBack, onFold }: {
  bot: ConnectBot;
  /** The bot's hotkey conversation (`desk_threads.sources`, mission-156). */
  sources: readonly DeskThreadRow[];
  connections: readonly AccessConnection[];
  invites: readonly AccessInvite[];
  /** This machine's own window, which alone makes, copies and disconnects. */
  own: boolean;
  /** Connections can be made here: a core that keeps none (no `access` section) shows its talk alone. */
  connectable: boolean;
  jobs: Readonly<Record<string, DeskJob>>;
  presses: ThreadRowPresses;
  actions: Actions;
  onBack: () => void;
  onFold: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const [making, setMaking] = useState(false);
  const [shown, setShown] = useState<MadeBot | null>(null);
  const outside = useShellStore((s) => botThreads(s.deskThreads, bot.id)?.outside);
  const pages = useThreadPages({ bot: bot.id, outside: true });
  const scroller = useRef<HTMLDivElement>(null);
  const onScroll = useReadOn(scroller, pages);
  const rows = useMemo(() => [...sources, ...pages.rows], [sources, pages.rows]);
  const groups = useMemo(() => places(outside ?? [], rows, connections, !pages.more && pages.state === "ready"), [outside, rows, connections, pages.more, pages.state]);
  const waiting = own ? invites : [];
  const nothing = groups.length + waiting.length === 0;
  return (
    <GlancePageFrame title={t("ask.overview.titleNone")} onBack={onBack} onFold={onFold} scrollRef={scroller} onScroll={onScroll} data-desk-outside={bot.id}>
      {nothing ? <p className="text-body text-muted-foreground" data-desk-outside-empty="true">{t("externalTools.overview.empty")}</p> : null}
      {groups.map((place) => (
        <OutsideGroup key={`${place.place}:${place.id ?? place.name ?? ""}`} place={place} own={own} actions={actions}>
          {rows.filter((row) => cameFrom(row, place)).map((row) => <ThreadRow key={row.number} thread={row.number} row={row} jobs={jobs} end="ago" presses={presses} />)}
        </OutsideGroup>
      ))}
      {pages.state !== "ready" ? <ReadState pages={pages} empty={null} /> : null}
      {waiting.length > 0 || (own && connectable) ? (
        <div className="flex min-w-0 flex-col gap-xs">
          {waiting.map((invite) => <InviteRow key={invite.id} invite={invite} botName={bot.face.name} actions={actions} onShow={setShown} />)}
          {own && connectable ? (
            <Button variant="text" size="inline" className="gap-xs self-start text-caption text-subtle-foreground" aria-label={t("externalTools.overview.addLabel")} onClick={() => setMaking(true)} data-desk-outside-connect="true">
              <PlusIcon aria-hidden="true" className="size-(--size-icon-sm)" />
              {t("externalTools.overview.add")}
            </Button>
          ) : null}
        </div>
      ) : null}
      {making ? <ConnectDialog bot={bot} actions={actions} onClose={() => setMaking(false)} /> : null}
      {shown ? <SentenceDialog made={shown} botName={bot.face.name} actions={actions} onClose={() => setShown(null)} /> : null}
    </GlancePageFrame>
  );
}

/** One place's threads under its name with how many came; a live connection's name holds its `⋯`, whose `끊기` ends it at once. */
function OutsideGroup({ place, own, actions, children }: { place: Place; own: boolean; actions: Actions; children: ReactNode }) {
  const { t, i18n } = useInterfaceTranslation();
  const now = useMinuteClock();
  const [menu, setMenu] = useState(false);
  const name = place.name ?? t(place.place === "terminal" ? "common.terminal" : "ask.source.hotkey");
  const data = { "data-desk-outside-place": place.place, "data-desk-outside-connection": place.connection?.id };
  // The hotkey's is one conversation, so it says no number; a connection that has not talked says when it last came by.
  const count = place.place === "hotkey" ? null : place.threads || null;
  const said = count === null && place.connection ? agoText(place.last_at_unix_ms, now, t, requireInterfaceLanguage(i18n.language)) : count;
  if (!place.connection || !own) return <GlanceGroup name={name} end={<span className="shrink-0 tabular-nums">{said}</span>} label={name} {...data}>{children}</GlanceGroup>;
  const { id } = place.connection;
  const label = t("externalTools.overview.menu", { name });
  const items: MenuEntry<"disconnect">[] = [{ id: "disconnect", label: t("externalTools.disconnect"), unavailable: null, destructive: true }];
  const disconnect = () => actions.revokeAccess(id);
  return (
    <GlanceGroup
      name={<EntryContextMenu label={label} items={() => items} onSelect={disconnect} data-desk-outside-context={id}>{name}</EntryContextMenu>}
      end={(
        <span className="group/place flex shrink-0 items-center gap-xs">
          <EntryDropdown
            label={label}
            items={items}
            onOpenChange={setMenu}
            onSelect={disconnect}
            data-desk-outside-menu={id}
            trigger={<Button variant="row-action" size="icon-xs" className={cn(!menu && "opacity-0 group-hover/place:opacity-100 focus-visible:opacity-100 hoverless:opacity-100")} aria-label={label} data-desk-outside-more={id}><EllipsisIcon /></Button>}
          />
          <span className="tabular-nums">{said}</span>
        </span>
      )}
      label={name}
      {...data}
    >
      {children}
    </GlanceGroup>
  );
}

/** The words a source conversation's row is named by (`단축키`). */
const SOURCE_NAME: Record<DeskThreadSource, "ask.source.hotkey"> = { hotkey: "ask.source.hotkey" };

/**
 * One source conversation of the bot (mission-156, E3; Doop frames ⑤ and ⑨): where it comes from, when it last moved,
 * its title and `새 답` while an answer waits to be read; a press opens it as the thread on the phone, the one screen that
 * draws it, in a finger's height.
 */
export function SourceRow({ row, onOpen }: { row: Pick<DeskThreadRow, "number" | "source" | "title" | "unread" | "last_at_unix_ms">; onOpen: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const now = useMinuteClock();
  if (row.source && row.source !== "hotkey") return null;
  const name = t(SOURCE_NAME[row.source ?? "hotkey"]);
  return (
    <RowButton className="min-h-(--size-touch-target) items-start rounded-xs px-lg py-xs" aria-label={t("ask.overview.open", { name })} onClick={onOpen} data-desk-glance-source={row.source} data-desk-glance-source-thread={row.number}>
      {/* The source's mark in a tile, as a connection's letter stands beside it (Doop ④ and ⑥). */}
      <GlanceSlot className="h-(--size-sidebar-line)">
        <span aria-hidden="true" className="flex size-(--size-icon-lg) shrink-0 items-center justify-center rounded-sm border border-border text-subtle-foreground [&_svg]:size-(--size-icon-sm)">
          <KeyboardIcon />
        </span>
      </GlanceSlot>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex min-w-0 items-center gap-xs">
          <span className="min-w-0 flex-1 truncate text-body font-semibold text-foreground">{name}</span>
          {row.last_at_unix_ms > 0 ? <span className="shrink-0 text-caption tabular-nums text-muted-foreground">{agoText(row.last_at_unix_ms, now, t, language)}</span> : null}
          {/* An answer waiting to be read is one dot after the time (mission-156 round 2, open question: one dot). */}
          {row.unread ? <span role="img" aria-label={t("ask.overview.newReply")} className="size-(--size-tab-status-dot) shrink-0 rounded-full bg-foreground" data-desk-glance-source-new="true" /> : null}
        </span>
        <span className="min-w-0 truncate text-body text-subtle-foreground">{row.title}</span>
      </span>
    </RowButton>
  );
}

function InviteRow({ invite, botName, actions, onShow }: { invite: AccessInvite; botName: string; actions: Actions; onShow: (made: MadeBot) => void }) {
  const { t } = useInterfaceTranslation();
  const remaining = useRemaining(invite.expires_ms, invite.created_ms);
  const expired = remaining === "past";
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    const answer = await callAccess({ call: "code", id: invite.id });
    if (answer.ok) setCopied(await actions.copyText(sentenceText(botName, answer.value.code, t), "bot sentence"));
  };
  const renew = async () => {
    const answer = await callAccess({ call: "renew", id: invite.id });
    if (answer.ok) onShow(answer.value);
  };
  const left = expired ? t("externalTools.invites.expired") : remaining ? t("externalTools.invites.left", { left: remaining.text }) : null;
  const presses = (
    <>
      {expired ? (
        <Button variant="text" size="inline" className="text-caption" onClick={() => void renew()} data-access-invite-renew={invite.id}>{t("externalTools.invites.renew")}</Button>
      ) : (
        <Button variant="text" size="inline" className="text-caption" onClick={() => void copy()} data-access-invite-copy={invite.id}>
          {copied ? t("externalTools.sentence.copied") : t("externalTools.invites.copy")}
        </Button>
      )}
      <span aria-hidden="true">·</span>
      <Button variant="text" size="inline" className="text-caption text-destructive" onClick={() => actions.cancelAccessInvite(invite.id)} data-access-invite-cancel={invite.id}>
        {t("externalTools.invites.cancel")}
      </Button>
    </>
  );
  return (
    <div className={cn("flex min-w-0 items-start py-xs", GLANCE_ROW)} data-access-invite={invite.id} data-access-invite-expired={String(expired)}>
      <GlanceSlot className="h-(--size-sidebar-line)"><ConnectionFace name={invite.name} size="row" className="opacity-(--opacity-dimmed)" /></GlanceSlot>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-body font-semibold text-foreground">{t("externalTools.invites.waiting")}</span>
        <span className="flex min-w-0 flex-wrap items-center gap-x-xs text-caption text-subtle-foreground" data-access-invite-line={invite.id}>
          <span className="min-w-0 truncate">{invite.name}</span>
          {left ? <><span aria-hidden="true">·</span><span className="whitespace-nowrap">{left}</span></> : null}
          <span aria-hidden="true">·</span>
          {presses}
        </span>
      </span>
    </div>
  );
}
