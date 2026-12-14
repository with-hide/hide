import { EllipsisIcon, KeyboardIcon, MessagesSquareIcon, PlusIcon } from "lucide-react";
import { useState } from "react";
import { callAccess, type MadeBot } from "../../accessCall";
import type { Actions } from "../../actions";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { agoText, sentenceText } from "../../externalTools";
import { cn } from "../../lib/utils";
import { ConnectDialog, SentenceDialog, type ConnectBot } from "../../settings/ConnectDialog";
import type { AccessConnection, AccessInvite, DeskThreadRow, DeskThreadSource } from "../../snapshot";
import { ConnectionFace } from "../bot-mark";
import { useMinuteClock, useRemaining } from "../elapsed";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "../entry-menu";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { CountedName, GLANCE_ROW, GlanceEmpty, GlanceSlot, PartHead } from "./glance-panel";

// A bot's 개요 `다른 곳에서 온 대화` part (mission-156, E3, Doop frame ⑤; before it PRD external-connections B1, B3,
// B5, final3.html ①, Doop final ⑧), first after the top line (redesign ④) and drawn by the same parts (operator 2026-12-06):
// one row per place its talk comes from, `다른 곳에서 온 대화 n` counting them. First the bot's source conversations,
// its hotkey's (`단축키`, the keyboard in the icon's column, its last move at the right, the conversation's title under
// it with `· 새 답` while an answer waits to be read), a press opening that conversation at the room's right; then a row
// per outside connection (its letter face, its name bold, its last use at the right and `글 n개` under it), and a row
// per code that waits for its AI (the code's time left, Copy sentence and Cancel, or New code once it ran out), with
// `＋ 연결하기` always at the head, one quiet line while there is nothing.
// Only this machine's own window makes, copies or disconnects (B38).

export function GlanceConnections({ bot, sources = [], connections, invites, machine, own, connectable = true, actions }: {
  bot: ConnectBot;
  /** The bot's source conversations (`desk_threads.sources`, mission-156), one row each before the connections. */
  sources?: readonly DeskThreadRow[];
  connections: readonly AccessConnection[];
  invites: readonly AccessInvite[];
  /** The core's machine by its own name, which the sentence names. */
  machine: string;
  /** This machine's own window, which alone makes, copies and disconnects. */
  own: boolean;
  /** Connections can be made here: a core that keeps none (no `access` section) shows its sources alone. */
  connectable?: boolean;
  actions: Actions;
}) {
  const { t } = useInterfaceTranslation();
  const [making, setMaking] = useState(false);
  const [shown, setShown] = useState<MadeBot | null>(null);
  const count = sources.length + connections.length;
  const label = count > 0 ? t("ask.overview.title", { count }) : t("ask.overview.titleNone");
  const waiting = own ? invites : [];
  return (
    <section className="flex min-w-0 flex-col" aria-label={label} data-desk-glance-part="connections">
      <PartHead
        icon={<MessagesSquareIcon />}
        label={count > 0 ? <CountedName phrase={(options) => t("ask.overview.title", options)} count={count} /> : label}
        end={own && connectable ? (
          <Button variant="text" size="inline" className="gap-xxs text-caption font-normal text-subtle-foreground" aria-label={t("externalTools.overview.addLabel")} onClick={() => setMaking(true)} data-desk-glance-connection-new="true">
            <PlusIcon aria-hidden="true" className="size-(--size-icon-sm)" />
            {t("externalTools.overview.add")}
          </Button>
        ) : null}
      />
      {count + waiting.length === 0 ? <GlanceEmpty data-desk-glance-connections-empty="true">{t("externalTools.overview.empty")}</GlanceEmpty> : null}
      {sources.map((row) => <SourceRow key={row.number} row={row} onOpen={() => actions.openDeskThread(row.number, bot.id)} />)}
      {connections.map((connection) => <ConnectionRow key={connection.id} connection={connection} own={own} actions={actions} />)}
      {waiting.map((invite) => <InviteRow key={invite.id} invite={invite} botName={bot.face.name} machine={machine} actions={actions} onShow={setShown} />)}
      {making ? <ConnectDialog bot={bot} machine={machine} actions={actions} onClose={() => setMaking(false)} /> : null}
      {shown ? <SentenceDialog made={shown} botName={bot.face.name} machine={machine} actions={actions} onClose={() => setShown(null)} /> : null}
    </section>
  );
}

/** The words a source conversation's row is named by (`단축키`). */
const SOURCE_NAME: Record<DeskThreadSource, "ask.source.hotkey"> = { hotkey: "ask.source.hotkey" };

/**
 * One source conversation of the bot (mission-156, E3; Doop frames ⑤ and ⑨): where it comes from, when it last moved,
 * its title and `새 답` while an answer waits to be read; a press opens it, at the room's right in 개요 and as the
 * thread on the phone, whose rows (`size="phone"`) are a finger's height with their words a step larger.
 */
export function SourceRow({ row, size = "desktop", onOpen }: { row: Pick<DeskThreadRow, "number" | "source" | "title" | "unread" | "last_at_unix_ms">; size?: "desktop" | "phone"; onOpen: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const now = useMinuteClock();
  const name = t(SOURCE_NAME[row.source ?? "hotkey"]);
  const phone = size === "phone";
  return (
    <RowButton className={cn("items-start rounded-xs py-xs", phone ? "min-h-(--size-touch-target) px-lg" : GLANCE_ROW)} aria-label={t("ask.overview.open", { name })} onClick={onOpen} data-desk-glance-source={row.source} data-desk-glance-source-thread={row.number}>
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
        <span className={cn("min-w-0 truncate text-subtle-foreground", phone ? "text-body" : "text-caption")}>{row.title}</span>
      </span>
    </RowButton>
  );
}

function ConnectionRow({ connection, own, actions }: { connection: AccessConnection; own: boolean; actions: Actions }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const now = useMinuteClock();
  const [menu, setMenu] = useState(false);
  const menuLabel = t("externalTools.overview.menu", { name: connection.name });
  const items: MenuEntry<"disconnect">[] = [
    { id: "disconnect", label: t("externalTools.disconnect"), unavailable: null, destructive: true },
  ];
  const disconnect = () => actions.revokeAccess(connection.id);
  const row = (
    <div className={cn("flex min-w-0 items-start rounded-xs py-xs", GLANCE_ROW, own && "group/connection hover:bg-accent")} data-desk-glance-connection={connection.id}>
      <GlanceSlot className="h-(--size-sidebar-line)"><ConnectionFace name={connection.name} size="row" /></GlanceSlot>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex min-w-0 items-center gap-xs">
          <span className="min-w-0 flex-1 truncate text-body font-semibold text-foreground">{connection.name}</span>
          <span className={cn("shrink-0 text-caption tabular-nums text-muted-foreground", own && (menu ? "hidden" : "group-hover/connection:hidden group-focus-within/connection:hidden hoverless:hidden"))}>{agoText(connection.last_used_ms, now, t, language)}</span>
          {own ? (
            <span className={cn("shrink-0", !menu && "sr-only group-hover/connection:not-sr-only group-focus-within/connection:not-sr-only hoverless:not-sr-only")}>
              <EntryDropdown
                label={menuLabel}
                items={items}
                onOpenChange={setMenu}
                onSelect={disconnect}
                data-desk-glance-connection-menu={connection.id}
                trigger={<Button variant="row-action" size="icon-xs" aria-label={menuLabel} data-desk-glance-connection-more={connection.id}><EllipsisIcon /></Button>}
              />
            </span>
          ) : null}
        </span>
        <span className="truncate text-caption text-subtle-foreground" data-desk-glance-connection-posts={connection.post_count}>{t("externalTools.posts", { count: connection.post_count })}</span>
      </span>
    </div>
  );
  return own ? (
    <EntryContextMenu asChild label={menuLabel} items={() => items} onSelect={disconnect} data-desk-glance-connection-context={connection.id}>
      {row}
    </EntryContextMenu>
  ) : row;
}

function InviteRow({ invite, botName, machine, actions, onShow }: { invite: AccessInvite; botName: string; machine: string; actions: Actions; onShow: (made: MadeBot) => void }) {
  const { t } = useInterfaceTranslation();
  const remaining = useRemaining(invite.expires_ms, invite.created_ms);
  const expired = remaining === "past";
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    const answer = await callAccess({ call: "code", id: invite.id });
    if (answer.ok) setCopied(await actions.copyText(sentenceText(botName, machine, answer.value.code, t), "bot sentence"));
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
