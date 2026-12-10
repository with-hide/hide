// Settings › 외부 연결 (External connections; PRD external-connections B20,
// B23, B24, B26, B27, B30, B38; final3.html ⑤): every way a program outside
// Hide reaches it, on one page. One line on top says that anyone who can talk
// to a connected AI can move Hide; while Hide Bot is off one more says bot
// connections wait for it, with the way to Settings › 봇. Then the requests a
// program put up, each naming what it asks for in the one warning colour and
// answered with Approve or Refuse only (drawn only while one waits); the full
// connections with New full connection; and the bot connections, each
// `Hermes → 강의준비` with the bot's face, its way to the bot's overview and
// Disconnect. Every value is the core's `access` section, every press one
// `access_*` event or, for a code, one `access_call` (`accessCall.ts`). Only
// this machine's own window makes, approves or disconnects (B38); another
// machine's view lists the connections under the same names.

import { ChevronRightIcon, PlusIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { callAccess, type MadeBot } from "../accessCall";
import type { Actions } from "../actions";
import { BotFace, ConnectionFace } from "../components/bot-mark";
import { GLANCE_ROW, GlanceSlot } from "../components/desk/glance-panel";
import { useMinuteClock, useRemaining } from "../components/elapsed";
import { Group, Note } from "../components/settings-rows";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { deskOn } from "../desk";
import { botsOf } from "../deskBots";
import { agoText, connectionBot, fullConnectionLine, leavesWork, ofKind, pressOutcome, requestLine, sentenceText, type RequestPress } from "../externalTools";
import { useInterfaceTranslation } from "../i18n/client";
import { requireInterfaceLanguage } from "../i18n/locale";
import { cn } from "../lib/utils";
import { ownWindow } from "../pairing";
import { coreMachineOwnName } from "../screenMachine";
import type { AccessConnection, AccessInvite, AccessPending, AccessSection, DeskBot } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { ConnectDialog, SentenceDialog } from "./ConnectDialog";

export function ExternalToolsTab({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const access = useShellStore((s) => s.access);
  const bots = useShellStore((s) => botsOf(s.desk));
  const botOn = useShellStore((s) => deskOn(s.desk));
  const now = useMinuteClock();
  // Only this machine's own window makes, approves or disconnects (PRD device-connect-iroh B52, external-connections B38).
  const own = useShellStore((s) => ownWindow(s.pairing));
  // The sentence names the machine by its own name: the AI that reads it calls no machine This Mac.
  const machine = useShellStore((s) => coreMachineOwnName(s.rest?.navigator?.devices, t));
  const [creating, setCreating] = useState(false);
  const [shown, setShown] = useState<MadeBot | null>(null);
  const changed = useChangedRequest(access);
  if (!access) return <Note tone="pending">{t("externalTools.connecting")}</Note>;
  const botName = (id: string) => bots.find((bot) => bot.id === id)?.name ?? null;
  const fulls = ofKind(access.connections, "full");
  const botLinks = ofKind(access.connections, "bot");
  const fullInvites = own ? ofKind(access.invites, "full") : [];
  const botInvites = own ? ofKind(access.invites, "bot") : [];
  return (
    <div className="flex flex-col" data-external-tools="true">
      <p className="break-keep pb-sm text-body text-muted-foreground" data-access-lead="true">{t("externalTools.lead")}</p>
      {!botOn ? (
        <p className="flex flex-wrap items-center gap-x-xs pb-sm text-body text-muted-foreground" data-access-bot-off="true">
          <span>{t("externalTools.botOff")}</span>
          <span aria-hidden="true">·</span>
          <Button variant="text-link" size="inline" onClick={() => actions.openSettings("bots")} data-access-bot-settings="true">{t("externalTools.botOff.open")}</Button>
        </p>
      ) : null}
      {own && (access.pending.length > 0 || changed.gone) ? (
        <Group title={t("externalTools.pending.title")} caption={t("externalTools.pending.caption")} data-access-pending-count={String(access.pending.length)}>
          {access.pending.map((request) => {
            const asked = connectionBot(request.mode);
            return <RequestRow key={request.id} request={request} botName={asked ? botName(asked) : null} bot={asked ? (bots.find((bot) => bot.id === asked) ?? null) : null} now={now} changed={changed.replaced === request.id} onPress={(press) => { changed.press(press); if (press.verb === "approve") actions.approveAccess(press.id); else actions.refuseAccess(press.id); }} />;
          })}
          {changed.gone ? <p className="px-md py-sm text-body text-warning" role="status" data-access-request-changed="gone">{t("externalTools.pending.changed")}</p> : null}
        </Group>
      ) : null}
      <Group
        title={t("externalTools.full.title")}
        action={own ? (
          <Button variant="secondary" size="sm" onClick={() => setCreating(true)} data-access-create="full">
            <PlusIcon aria-hidden="true" />
            {t("externalTools.full.create")}
          </Button>
        ) : undefined}
        data-access-connections="full"
        data-access-connection-count={String(fulls.length)}
      >
        {fullInvites.map((invite) => <InviteRow key={invite.id} invite={invite} botName={null} machine={machine} actions={actions} onShow={setShown} />)}
        {fulls.map((connection) => <FullRow key={connection.id} connection={connection} now={now} actions={own ? actions : null} />)}
        {fulls.length + fullInvites.length === 0 ? <Empty kind="full" /> : null}
      </Group>
      <Group title={t("externalTools.bot.title")} data-access-connections="bot" data-access-connection-count={String(botLinks.length)}>
        {botInvites.map((invite) => <InviteRow key={invite.id} invite={invite} botName={botName(connectionBot(invite.mode) ?? "")} machine={machine} actions={actions} onShow={setShown} />)}
        {botLinks.map((connection) => <BotLinkRow key={connection.id} connection={connection} bots={bots} botOn={botOn} now={now} actions={actions} own={own} />)}
        {botLinks.length + botInvites.length === 0 ? <Empty kind="bot" /> : null}
      </Group>
      {creating ? <ConnectDialog bot={null} machine={machine} actions={actions} onClose={() => setCreating(false)} /> : null}
      {shown ? <SentenceDialog made={shown} botName={botName(connectionBot(shown.mode) ?? "")} machine={machine} actions={actions} onClose={() => setShown(null)} /> : null}
    </div>
  );
}

/**
 * The request the operator last answered, and whether it changed under them
 * (B23, `pressOutcome`): a new request of the same name that took its place
 * says so on its row; one that was gone before an approval says so where the
 * requests stand. The words stay until the next press.
 */
function useChangedRequest(access: AccessSection | null): { press: (press: RequestPress) => void; replaced: string | null; gone: boolean } {
  const [press, setPress] = useState<RequestPress | null>(null);
  const [outcome, setOutcome] = useState<{ replaced: string | null; gone: boolean }>({ replaced: null, gone: false });
  useEffect(() => {
    if (!press || !access) return;
    const read = pressOutcome(press, access);
    if (read.kind === "waiting") return;
    setOutcome(read.kind === "changed" ? { replaced: read.replaced, gone: read.replaced === null } : { replaced: null, gone: false });
    setPress(null);
  }, [press, access]);
  return {
    press: (next) => {
      setOutcome({ replaced: null, gone: false });
      setPress(next);
    },
    replaced: outcome.replaced,
    gone: outcome.gone,
  };
}

function Empty({ kind }: { kind: "full" | "bot" }) {
  const { t } = useInterfaceTranslation();
  return <p className="px-md py-sm text-body text-muted-foreground" data-access-empty={kind}>{t(`externalTools.${kind}.empty`)}</p>;
}

/** The name of a connection, then `→`, the bot's face and its name, for a bot connection (B26, `Hermes → 강의준비`). */
function NameToBot({ name, bot, botName, kind }: { name: string; bot: DeskBot | null; botName: string | null; kind: "bot" | "full" }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs">
      <span className="break-all text-subhead font-medium text-foreground">{name}</span>
      {kind === "bot" ? (
        <span className="flex min-w-0 items-center gap-xs" aria-label={t("externalTools.bot.to", { bot: botName ?? "" })}>
          <span aria-hidden="true" className="text-muted-foreground">→</span>
          {bot ? <BotFace bot={bot} size="line" /> : null}
          <span aria-hidden="true" className="min-w-0 truncate text-subhead font-medium text-foreground">{botName}</span>
        </span>
      ) : (
        <Badge variant="warning" data-access-mode-pill="full">{t("externalTools.mode.full")}</Badge>
      )}
    </span>
  );
}

/**
 * One request (B20): the face it will get, its name with what it asks for,
 * its line in the warning colour (the same for both kinds, D-28), and Refuse
 * beside Approve, nothing to choose. A request that took the place of one
 * the operator just pressed says so (B23).
 */
function RequestRow({ request, bot, botName, now, changed, onPress }: { request: AccessPending; bot: DeskBot | null; botName: string | null; now: number; changed: boolean; onPress: (press: RequestPress) => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const press = (verb: RequestPress["verb"]) => onPress({ id: request.id, name: request.name, verb });
  return (
    <div className="flex flex-wrap items-center gap-x-md gap-y-xs bg-warning/10 px-md py-sm" data-access-pending={request.id} data-access-pending-kind={request.mode.kind}>
      <ConnectionFace name={request.name} size="tile" />
      <span className="flex min-w-[min(100%,var(--size-settings-control-w))] flex-1 flex-col gap-xxs">
        <NameToBot name={request.name} bot={bot} botName={botName} kind={request.mode.kind} />
        <span className="break-keep text-body text-warning" data-access-pending-line={request.id}>{requestLine(request, botName, now, t, language)}</span>
        {changed ? <span role="status" className="text-body text-warning" data-access-request-changed={request.id}>{t("externalTools.pending.changed")}</span> : null}
      </span>
      <span className="ml-auto flex items-center gap-sm">
        <Button variant="text" size="sm" onClick={() => press("refuse")} data-access-refuse={request.id}>{t("externalTools.refuse")}</Button>
        <Button variant="ask" size="sm" onClick={() => press("approve")} data-access-approve={request.id}>{t("externalTools.approve")}</Button>
      </span>
    </div>
  );
}

/** Disconnect, which acts at once (B27); its name says whose. */
function Disconnect({ connection, actions }: { connection: AccessConnection; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="text" size="sm" className="text-destructive" aria-label={t("externalTools.disconnectOf", { name: connection.name })} onClick={() => actions.revokeAccess(connection.id)} data-access-revoke={connection.id}>
      {t("externalTools.disconnect")}
    </Button>
  );
}

/**
 * One full connection (B26, B27): its face and name, the agents and missions
 * it started and its last use, the warning that its work stays the
 * operator's when it started any, and Disconnect.
 */
function FullRow({ connection, now, actions }: { connection: AccessConnection; now: number; actions: Actions | null }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return (
    <div className="flex flex-wrap items-center gap-x-md gap-y-xs px-md py-sm" data-access-connection={connection.id} data-access-mode="full">
      <ConnectionFace name={connection.name} size="tile" />
      <span className="flex min-w-[min(100%,var(--size-settings-control-w))] flex-1 flex-col gap-xxs">
        <span className="break-all text-subhead font-medium text-foreground">{connection.name}</span>
        <span className="break-words text-body text-muted-foreground" data-access-line={connection.id}>
          {fullConnectionLine(connection, now, t, language).map((piece, index) => (
            <span key={index}>{index > 0 ? " · " : ""}<span className="whitespace-nowrap">{piece}</span></span>
          ))}
        </span>
        {leavesWork(connection) ? <span className="mt-xxs" data-access-warning={connection.id}><Note tone="warn">{t("externalTools.workWarning")}</Note></span> : null}
      </span>
      {actions ? <span className="ml-auto flex items-center"><Disconnect connection={connection} actions={actions} /></span> : null}
    </div>
  );
}

/**
 * One bot connection (B26): `Hermes → 강의준비` with the bot's face, its
 * posts and last use, `봇 개요 ›`, which opens the bot's overview, and
 * Disconnect, which is here even while Hide Bot is off (B30).
 */
function BotLinkRow({ connection, bots, botOn, now, actions, own }: { connection: AccessConnection; bots: readonly DeskBot[]; botOn: boolean; now: number; actions: Actions; own: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const id = connectionBot(connection.mode);
  const bot = bots.find((one) => one.id === id) ?? null;
  return (
    <div className="flex flex-wrap items-center gap-x-md gap-y-xs px-md py-sm" data-access-connection={connection.id} data-access-mode="bot">
      <ConnectionFace name={connection.name} size="tile" />
      <span className="flex min-w-[min(100%,var(--size-settings-control-w))] flex-1 flex-col gap-xxs">
        <NameToBot name={connection.name} bot={bot} botName={bot?.name ?? null} kind="bot" />
        <span className="break-words text-body text-muted-foreground" data-access-line={connection.id}>
          {t("externalTools.posts", { count: connection.post_count })} · {agoText(connection.last_used_ms, now, t, language)}
        </span>
      </span>
      <span className="ml-auto flex items-center gap-sm">
        {bot && botOn ? (
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              useUiStore.getState().closeOverlay("settings");
              actions.openDeskBot(bot.id);
            }}
            data-access-bot-overview={connection.id}
          >
            {t("externalTools.bot.overview")}
            <ChevronRightIcon aria-hidden="true" />
          </Button>
        ) : null}
        {own ? <Disconnect connection={connection} actions={actions} /> : null}
      </span>
    </div>
  );
}

/**
 * A made connection that waits for its AI (B3): the face dimmed, `연결 기다리는
 * 중` and the time its code has left, Copy sentence and Cancel; once the code
 * ran out, Code expired, New code and Cancel. Copy reads the live code again
 * from the core, which only this window gets; New code opens the sentence
 * with the new one. A bot's overview draws the same row (`InviteRow`).
 */
export function InviteRow({ invite, botName, machine, actions, onShow, size = "settings" }: { invite: AccessInvite; botName: string | null; machine: string; actions: Actions; onShow: (made: MadeBot) => void; size?: "settings" | "glance" }) {
  const { t } = useInterfaceTranslation();
  const remaining = useRemaining(invite.expires_ms, invite.created_ms);
  const expired = remaining === "past";
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    const answer = await callAccess({ call: "code", id: invite.id });
    if (answer.ok) setCopied(await actions.copyText(sentenceText(answer.value.mode, botName, machine, answer.value.code, t), "bot sentence"));
  };
  const renew = async () => {
    const answer = await callAccess({ call: "renew", id: invite.id });
    if (answer.ok) onShow(answer.value);
  };
  const glance = size === "glance";
  const left = expired ? t("externalTools.invites.expired") : remaining ? t("externalTools.invites.left", { left: remaining.text }) : null;
  const buttonSize = glance ? "inline" : "sm";
  const presses = (
    <>
      {expired ? (
        <Button variant="text" size={buttonSize} className={glance ? "text-caption" : undefined} onClick={() => void renew()} data-access-invite-renew={invite.id}>{t("externalTools.invites.renew")}</Button>
      ) : (
        <Button variant="text" size={buttonSize} className={glance ? "text-caption" : undefined} onClick={() => void copy()} data-access-invite-copy={invite.id}>
          {copied ? t("externalTools.sentence.copied") : t("externalTools.invites.copy")}
        </Button>
      )}
      {glance ? <span aria-hidden="true">·</span> : null}
      <Button variant="text" size={buttonSize} className={glance ? "text-caption text-destructive" : "text-destructive"} onClick={() => actions.cancelAccessInvite(invite.id)} data-access-invite-cancel={invite.id}>
        {t("externalTools.invites.cancel")}
      </Button>
    </>
  );
  // A bot's overview draws final3.html ①'s row: `연결 기다리는 중`, then the name, the time left and the presses on one line.
  if (glance) {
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
  return (
    <div className="flex flex-wrap items-center gap-x-md gap-y-xs px-md py-sm" data-access-invite={invite.id} data-access-invite-expired={String(expired)}>
      <ConnectionFace name={invite.name} size="tile" className="opacity-(--opacity-dimmed)" />
      <span className="flex min-w-[min(100%,var(--size-settings-control-w))] flex-1 flex-col gap-xxs">
        <span className="break-all text-subhead font-medium text-foreground">{invite.name}</span>
        <span className="text-body text-muted-foreground" data-access-invite-line={invite.id}>{t("externalTools.invites.waiting")}{left ? ` · ${left}` : ""}</span>
      </span>
      <span className="ml-auto flex flex-wrap items-center justify-end gap-sm">{presses}</span>
    </div>
  );
}
