import { EllipsisIcon, PlusIcon } from "lucide-react";
import { useState } from "react";
import type { MadeBot } from "../../accessCall";
import type { Actions } from "../../actions";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { agoText, leavesWork } from "../../externalTools";
import { cn } from "../../lib/utils";
import { ConnectDialog, SentenceDialog, type ConnectBot } from "../../settings/ConnectDialog";
import { InviteRow } from "../../settings/ExternalToolsTab";
import type { AccessConnection, AccessInvite } from "../../snapshot";
import { ConnectionFace } from "../bot-mark";
import { useMinuteClock } from "../elapsed";
import { EntryDropdown, type MenuEntry } from "../entry-menu";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";

// A bot's 개요 외부 연결 part (PRD external-connections B1, B3, B5; final3.html ①, Doop final ⑧), right under its
// automations and drawn as they are: `외부 연결 n` with `＋ 연결하기` always there, one quiet line while there is
// none, a row per connection (its letter face, its name bold, its last use at the right and `글 n개` under it), and a
// row per code that waits for its AI (the code's time left, Copy sentence and Cancel, or New code once it ran out).
// A connection row's press, and the first item of its `⋯`, open Settings › 외부 연결; the `⋯`'s red Disconnect acts at once. The rows are the core's
// `access` section; only this machine's own window makes, copies or disconnects (B38).

/** What a connection row's `⋯` does. */
type ConnectionAction = "settings" | "disconnect";

export function GlanceConnections({ bot, connections, invites, machine, own, actions }: {
  bot: ConnectBot;
  connections: readonly AccessConnection[];
  invites: readonly AccessInvite[];
  /** The core's machine by its own name, which the sentence names. */
  machine: string;
  /** This machine's own window, which alone makes, copies and disconnects. */
  own: boolean;
  actions: Actions;
}) {
  const { t } = useInterfaceTranslation();
  const [making, setMaking] = useState(false);
  const [shown, setShown] = useState<MadeBot | null>(null);
  const label = t("externalTools.overview.title", { n: connections.length });
  const waiting = own ? invites : [];
  return (
    <section aria-label={label} data-desk-glance-part="connections">
      <h3 className="flex items-center gap-xs px-xs pb-xxs text-caption text-muted-foreground">
        <span className="min-w-0 flex-1 truncate">{label}</span>
        {own ? (
          <Button variant="text" size="inline" className="gap-xxs text-caption text-subtle-foreground" aria-label={t("externalTools.overview.addLabel")} onClick={() => setMaking(true)} data-desk-glance-connection-new="true">
            <PlusIcon aria-hidden="true" className="size-(--size-icon-sm)" />
            {t("externalTools.overview.add")}
          </Button>
        ) : null}
      </h3>
      {connections.length + waiting.length === 0 ? <p className="px-xs pb-xxs text-caption text-muted-foreground" data-desk-glance-connections-empty="true">{t("externalTools.overview.empty")}</p> : null}
      {connections.map((connection) => <ConnectionRow key={connection.id} connection={connection} own={own} actions={actions} />)}
      {waiting.map((invite) => <InviteRow key={invite.id} invite={invite} botName={bot.face.name} machine={machine} actions={actions} onShow={setShown} size="glance" />)}
      {making ? <ConnectDialog bot={bot} machine={machine} actions={actions} onClose={() => setMaking(false)} /> : null}
      {shown ? <SentenceDialog made={shown} botName={bot.face.name} machine={machine} actions={actions} onClose={() => setShown(null)} /> : null}
    </section>
  );
}

function ConnectionRow({ connection, own, actions }: { connection: AccessConnection; own: boolean; actions: Actions }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const now = useMinuteClock();
  const [menu, setMenu] = useState(false);
  const menuLabel = t("externalTools.overview.menu", { name: connection.name });
  const items: MenuEntry<ConnectionAction>[] = [
    { id: "settings", label: t("externalTools.overview.inSettings"), unavailable: null },
    ...(own ? [{ id: "disconnect" as const, label: leavesWork(connection) ? `${t("externalTools.disconnect")} · ${t("externalTools.workWarning")}` : t("externalTools.disconnect"), unavailable: null, separated: true, destructive: true }] : []),
  ];
  const pick = (action: ConnectionAction) => {
    if (action === "settings") actions.openSettings("externalTools");
    else actions.revokeAccess(connection.id);
  };
  return (
    <div className="group/connection relative flex min-w-0 items-start gap-xs rounded-xs px-xs py-xs hover:bg-accent" data-desk-glance-connection={connection.id}>
      <RowOverlayButton aria-label={`${connection.name} · ${t("externalTools.overview.inSettings")}`} hover={false} onClick={() => pick("settings")} data-desk-glance-connection-open={connection.id} />
      <span className="pointer-events-none relative flex h-(--size-sidebar-line) shrink-0 items-center"><ConnectionFace name={connection.name} size="row" /></span>
      <span className="pointer-events-none relative flex min-w-0 flex-1 flex-col">
        <span className="flex min-w-0 items-center gap-xs">
          <span className="min-w-0 flex-1 truncate text-body font-semibold text-foreground">{connection.name}</span>
          <span className={cn("shrink-0 text-caption tabular-nums text-muted-foreground", menu ? "hidden" : "group-hover/connection:hidden group-focus-within/connection:hidden hoverless:hidden")}>{agoText(connection.last_used_ms, now, t, language)}</span>
          <span className={cn("pointer-events-auto shrink-0 items-center", menu ? "flex" : "hidden group-hover/connection:flex group-focus-within/connection:flex hoverless:flex")}>
            <EntryDropdown
              label={menuLabel}
              items={items}
              onOpenChange={setMenu}
              onSelect={pick}
              data-desk-glance-connection-menu={connection.id}
              trigger={<Button variant="row-action" size="icon-xs" aria-label={menuLabel} data-desk-glance-connection-more={connection.id}><EllipsisIcon /></Button>}
            />
          </span>
        </span>
        <span className="truncate text-caption text-subtle-foreground" data-desk-glance-connection-posts={connection.post_count}>{t("externalTools.posts", { count: connection.post_count })}</span>
      </span>
    </div>
  );
}
