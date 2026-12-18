import { EllipsisIcon, KeyboardIcon, PlusIcon, TerminalIcon } from "lucide-react";
import { useMemo, useState } from "react";
import { callAccess, type MadeBot } from "../../accessCall";
import type { Actions } from "../../actions";
import { botThreads, rowBot } from "../../deskBots";
import { fromOutside } from "../../deskNow";
import { useInterfaceTranslation } from "../../i18n/client";
import { sentenceText } from "../../externalTools";
import { cn } from "../../lib/utils";
import { ConnectDialog, SentenceDialog, type ConnectBot } from "../../settings/ConnectDialog";
import type { AccessConnection, AccessInvite, DeskOutsidePlace, DeskThreadRow, DeskThreadsOpened, DeskThreadsSection } from "../../snapshot";
import { useShellStore } from "../../store";
import { ConnectionFace } from "../bot-mark";
import { Elapsed, useRemaining } from "../elapsed";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "../entry-menu";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import { GLANCE_ROW, GlanceGroup, GlanceMore } from "./glance-panel";

// The bot's talk from outside (contract B17, drawing 18; mission-168 frame 17, design.md settled 4). 개요's `바깥에서 온 대화`
// is one row per place it came from, its hotkey's first, then each connection, each program of this computer and a
// terminal, the one that moved last first: its count, its newest talk and when; a press lists that place's talk in the
// 스레드 tab, its `거르기` kept on that place, and `모두 n ›` all of it (`threads-list.tsx`). A live
// connection stands with no thread yet, its `⋯` and right-click holding `끊기`; a cut one stays while it has a thread. A
// code that waits for its AI, or ran out, is a row over `다른 곳과 연결하기` (PRD external-connections B1, B3, B5). What needs
// the operator also stands in 개요's 지금. Only this machine's own window makes, copies or disconnects (B38).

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

/** A place by the words it goes by: its name, else the hotkey's or a terminal's. */
export function placeName(place: Pick<DeskOutsidePlace, "place" | "name">, t: ReturnType<typeof useInterfaceTranslation>["t"]): string {
  return place.name ?? t(place.place === "terminal" ? "common.terminal" : "ask.source.hotkey");
}

/**
 * 개요's `바깥에서 온 대화` (frame 17): one row per place, `모두 n ›` at its head, the codes waiting for their AI, and
 * `다른 곳과 연결하기` under them; with no place yet, the way to connect alone.
 */
export function OutsideSources({ bot, rows, connections, invites, own, connectable, actions, onOpen }: {
  bot: ConnectBot;
  /** The window's rows of the bot's talk from outside (`outsideRows`), which name a place's newest talk on a core that sends none. */
  rows: readonly DeskThreadRow[];
  connections: readonly AccessConnection[];
  invites: readonly AccessInvite[];
  own: boolean;
  connectable: boolean;
  actions: Actions;
  /** Lists that talk in the 스레드 tab: one place's, or all of it. */
  onOpen: (opened: DeskThreadsOpened) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [making, setMaking] = useState(false);
  const [shown, setShown] = useState<MadeBot | null>(null);
  const held = useShellStore((s) => botThreads(s.deskThreads, bot.id));
  const groups = useMemo(() => places(held?.outside ?? [], held?.outside ? [] : rows, connections, false), [held?.outside, rows, connections]);
  // Past the places the core lists (`outside_more`, a count of places) there are more threads than these say: `n+`.
  const total = groups.reduce((sum, place) => sum + (place.threads ?? 0), 0);
  const past = (held?.outside_more ?? 0) > 0;
  const waiting = own ? invites : [];
  const title = t("desk.glance.outside");
  return (
    <GlanceGroup name={title} label={title} end={total > 0 || past ? <GlanceMore label={t(past ? "desk.glance.outsideAllPast" : "desk.glance.outsideAll", { count: total })} onOpen={() => onOpen({ kind: "outside" })} data-desk-outside-all={past ? `${total}+` : total} /> : null} data-desk-glance-part="outside">
      {groups.map((place) => {
        const from = rows.filter((row) => cameFrom(row, place));
        return <SourceRow key={`${place.place}:${place.id ?? place.name ?? ""}`} place={place} newest={from[0] ?? null} fresh={from.some((row) => row.unread)} own={own} actions={actions} onOpen={onOpen} />;
      })}
      {waiting.map((invite) => <InviteRow key={invite.id} invite={invite} botName={bot.face.name} actions={actions} onShow={setShown} />)}
      {own && connectable ? (
        <Button variant="text" size="inline" className="gap-sm self-start py-xs text-body font-normal text-subtle-foreground" aria-label={t("externalTools.overview.addLabel")} onClick={() => setMaking(true)} data-desk-outside-connect="true">
          <PlusIcon aria-hidden="true" className="size-(--size-icon)" />
          {t("desk.glance.outsideConnect")}
        </Button>
      ) : null}
      {making ? <ConnectDialog bot={bot} actions={actions} onClose={() => setMaking(false)} /> : null}
      {shown ? <SentenceDialog made={shown} botName={bot.face.name} actions={actions} onClose={() => setShown(null)} /> : null}
    </GlanceGroup>
  );
}

/**
 * One place in 개요: its face, its name, what it is (`단축키로 물은 것`, `연결됨`), how many threads came from it and `새 답`
 * while one of them has an answer not read, when it last talked, and its newest talk under it (`last_words`, else the newest row the window holds of it). A press lists
 * its talk in the 스레드 tab; a live connection's `⋯` and right-click hold `끊기`, which ends it at once.
 */
function SourceRow({ place, newest, fresh, own, actions, onOpen }: { place: Place; newest: DeskThreadRow | null; /** One of its threads has an answer not read yet: `새 답`. */ fresh: boolean; own: boolean; actions: Actions; onOpen: (opened: DeskThreadsOpened) => void }) {
  const { t } = useInterfaceTranslation();
  const [menu, setMenu] = useState(false);
  const name = placeName(place, t);
  const kind = place.place === "hotkey" ? t("desk.glance.outsideHotkey") : place.place === "connection" ? t(place.connection ? "desk.glance.outsideLive" : "desk.glance.outsideCut") : place.place === "program" ? t("desk.glance.outsideProgram") : null;
  const said = [kind, place.threads || null, fresh ? t("ask.overview.newReply") : null].filter((one) => one !== null).join(" · ");
  const words = place.last_words ?? newest?.title ?? null;
  const cut = place.connection && own ? place.connection.id : null;
  const label = t("externalTools.overview.menu", { name });
  const items: MenuEntry<"disconnect">[] = [{ id: "disconnect", label: t("externalTools.disconnect"), unavailable: null, destructive: true }];
  const row = (
    <div className={cn("group/place relative flex min-w-0 items-start rounded-xs py-xs hover:bg-accent", GLANCE_ROW)} data-desk-outside-place={place.place} data-desk-outside-connection={place.place === "connection" ? place.id : undefined}>
      <RowOverlayButton hover={false} aria-label={[name, said, words].filter(Boolean).join(", ")} onClick={() => onOpen({ kind: "place", place: place.place as Exclude<typeof place.place, "conversation">, ...(place.id === undefined ? {} : { id: place.id }), ...(place.name === undefined ? {} : { name: place.name }) })} data-desk-outside-open="true" />
      <span className="pointer-events-none relative flex h-(--size-sidebar-line) shrink-0 items-center">
        {place.place === "connection" ? <ConnectionFace name={name} size="row" /> : (
          <span aria-hidden="true" className="flex size-(--size-icon-lg) items-center justify-center rounded-sm bg-secondary text-muted-foreground">
            {place.place === "hotkey" ? <KeyboardIcon className="size-(--size-icon-sm)" /> : <TerminalIcon className="size-(--size-icon-sm)" />}
          </span>
        )}
      </span>
      <span className="pointer-events-none relative flex min-w-0 flex-1 flex-col">
        <span className="flex h-(--size-sidebar-line) min-w-0 items-center gap-xs">
          <span className="min-w-0 truncate text-body font-semibold text-foreground">{name}</span>
          {said ? <span className="shrink-0 text-caption tabular-nums text-muted-foreground">{said}</span> : null}
          <span className="min-w-0 flex-1" />
          {cut ? (
            <span className={cn("pointer-events-auto shrink-0 items-center", menu ? "flex" : "hidden group-hover/place:flex group-focus-within/place:flex hoverless:flex")}>
              <EntryDropdown label={label} items={items} onOpenChange={setMenu} onSelect={() => actions.revokeAccess(cut)} data-desk-outside-menu={cut} trigger={<Button variant="row-action" size="icon-xs" aria-label={label} data-desk-outside-more={cut}><EllipsisIcon /></Button>} />
            </span>
          ) : null}
          {place.last_at_unix_ms > 0 ? <Elapsed since={place.last_at_unix_ms} className={cn("shrink-0 text-caption text-muted-foreground", cut && (menu ? "hidden" : "group-hover/place:hidden group-focus-within/place:hidden hoverless:hidden"))} /> : null}
        </span>
        {words ? <span className="min-w-0 truncate text-caption text-subtle-foreground" data-desk-outside-words="true">{words}</span> : null}
      </span>
    </div>
  );
  return cut ? <EntryContextMenu asChild label={label} items={() => items} onSelect={() => actions.revokeAccess(cut)} data-desk-outside-context={cut}>{row}</EntryContextMenu> : row;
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
      <span className="flex h-(--size-sidebar-line) shrink-0 items-center"><ConnectionFace name={invite.name} size="row" className="opacity-(--opacity-dimmed)" /></span>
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
