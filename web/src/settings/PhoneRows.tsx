// Settings › Devices' phone group (PRD mobile-companion B10, B14, B15, B29,
// B39; settings-cleanup B58-B59; operator review 2026-11-23; mission-127): a
// phone is one more device. Each paired phone is one row as a computer is
// (its name, one state, ⋯ with 이름 바꾸기, 연결 정보 and 연결 해제), a phone
// paired the old Tailscale way says to scan the QR again with one button
// that opens it, and a relay that is down or refused says why in one line
// over the rows, only then. A phone pairs only from Add device, which opens
// the QR window here. A paired machine's view of this one draws the same
// group (PRD device-connect-iroh D-70, D-76). Every value is the daemon's
// `mobile` frame; every control sends one `mobile_*` event.

import { ExternalLinkIcon, MoreHorizontalIcon } from "lucide-react";
import qrcode from "qrcode-generator";
import { useEffect, useMemo, useRef, useState } from "react";
import type { Actions } from "../actions";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "../components/ui/alert-dialog";
import { Button } from "../components/ui/button";
import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../components/ui/dropdown-menu";
import { Group, Note, Row, Status, Value } from "../components/settings-rows";
import { useInterfaceTranslation } from "../i18n/client";
import { requireInterfaceLanguage } from "../i18n/locale";
import { APP_STORE_URL, codeCountdown, lastSeen, phoneLine, phoneProblem, phoneRoad, type MobileState, type PhoneRow } from "../mobileSettings";
import { useShellStore } from "../store";
import { RenameDevice } from "./RenameDevice";

/**
 * The phone group, the same on this machine's own window and on a paired
 * machine's view of it, either of which pairs, renames and removes a phone
 * (D-70, D-76). `pairing`: the QR window is open, which the Devices tab opens
 * from Add device and a phone's 다시 찍기 row asks for with `onPair`.
 */
export function PhoneGroup({ actions, pairing, onPair, onPairingClose }: { actions: Actions; pairing: boolean; onPair: () => void; onPairingClose: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const mobile = useShellStore((s) => s.mobile);
  const [details, setDetails] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [revoking, setRevoking] = useState<string | null>(null);
  if (!mobile) {
    return (
      <Group title={t("mobileSetup.group")} data-device-section="phones">
        <Row label={<Note tone="pending">{t("mobileSetup.connecting")}</Note>} />
      </Group>
    );
  }
  const problem = phoneProblem(mobile, t);
  const phone = (id: string | null) => (id === null ? null : (mobile.phones.find((row) => row.id === id) ?? null));
  const renamed = phone(renaming);
  const shown = phone(details);
  const revoked = phone(revoking);
  return (
    <>
      <Group
        title={t("mobileSetup.group")}
        data-device-section="phones"
        data-mobile-tab="true"
        data-mobile-phones={String(mobile.phones.length)}
      >
        {problem ? (
          <Row data-mobile-problem={mobile.relay.state} label={<Note tone="warn">{problem.text}</Note>}>
            {problem.action === "update" ? (
              <Button variant="secondary" size="sm" onClick={() => actions.openSettings("about")}>{t("mobileSetup.relay.update")}</Button>
            ) : problem.action === "retry" ? (
              <Button variant="secondary" size="sm" onClick={() => actions.retryMobile()} data-mobile-retry="true">{t("mobileSetup.relay.retry")}</Button>
            ) : null}
          </Row>
        ) : null}
        {mobile.phones.map((row) => (
          <PhoneRowView key={row.id} phone={row} now={mobile.now_ms} language={language} onPair={onPair} onRename={setRenaming} onDetails={setDetails} onRevoke={setRevoking} />
        ))}
        {mobile.phones.length === 0 ? <Row data-mobile-empty="true" label={<Note>{t("mobileSetup.empty")}</Note>} /> : null}
      </Group>
      {pairing ? <PairDialog state={mobile} actions={actions} onClose={onPairingClose} /> : null}
      {shown ? <PhoneDetails phone={shown} state={mobile} language={language} onClose={() => setDetails(null)} /> : null}
      {renamed ? (
        <RenameDevice
          id={renamed.id}
          current={renamed.name}
          chosen={renamed.own_name != null}
          description={t("mobileSetup.renameDescription")}
          onSave={(name) => actions.renamePhone(renamed.id, name)}
          onClose={() => setRenaming(null)}
        />
      ) : null}
      {revoked ? (
        <AlertDialog open onOpenChange={(next) => { if (!next) setRevoking(null); }}>
          <AlertDialogContent data-mobile-revoke-confirm={revoked.id}>
            <AlertDialogHeader>
              <AlertDialogTitle>{t("mobileSetup.revokeTitle", { name: revoked.name })}</AlertDialogTitle>
              <AlertDialogDescription>{t("mobileSetup.revokeDescription")}</AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
              <AlertDialogAction variant="destructive" onClick={() => actions.revokePhone(revoked.id)} data-mobile-revoke={revoked.id}>
                {t("mobileSetup.revoke")}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      ) : null}
    </>
  );
}

/**
 * One phone, drawn as a computer's row is: its name, what the operator
 * would read about it (when it was last seen while away, its notifications,
 * the days until the seven-day revoke), one state, and ⋯. The pairing
 * record carries no system of its own, so none is shown (design 10). A phone
 * paired the old Tailscale way says instead, as a device row's reason does,
 * that it needs the QR scanned again, with the one button that opens it.
 */
function PhoneRowView({ phone, now, language, onPair, onRename, onDetails, onRevoke }: { phone: PhoneRow; now: number; language: ReturnType<typeof requireInterfaceLanguage>; onPair: () => void; onRename: (id: string) => void; onDetails: (id: string) => void; onRevoke: (id: string) => void }) {
  const { t } = useInterfaceTranslation();
  // The daemon's clock decides "just now" and the revoke date; this only adds the time since its frame.
  const line = phoneLine(phone, now + useSinceFrame(phone, 30_000, true), t, language);
  return (
    <Row
      data-mobile-phone-row={phone.id}
      label={
        <span className="flex min-w-0 flex-col" data-mobile-phone={phone.id}>
          <span className="break-words font-semibold">{phone.name}</span>
          {phone.rescan ? <Note tone="warn" data-mobile-rescan={phone.id}>{t("mobileSetup.rescan")}</Note>
            : line ? <span className="break-words text-caption text-muted-foreground" data-mobile-phone-line={phone.id}>{line}</span> : null}
        </span>
      }
    >
      {phone.rescan ? <Button variant="secondary" size="sm" onClick={onPair} data-mobile-rescan-qr={phone.id}>{t("mobileSetup.showQr")}</Button> : null}
      <Status tone={phone.connected ? "live" : "muted"} data-mobile-phone-state={`${phone.id}:${phone.connected ? "connected" : "away"}`}>
        {t(phone.connected ? "devices.line.ready" : "devices.state.unavailable")}
      </Status>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon-sm" aria-label={t("mobileSetup.moreAria", { name: phone.name })} data-mobile-phone-menu={phone.id}>
            <MoreHorizontalIcon aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" data-mobile-phone-menu-content={phone.id}>
          <DropdownMenuItem onSelect={() => onRename(phone.id)} data-mobile-rename={phone.id}>{t("devices.renameMenu")}</DropdownMenuItem>
          <DropdownMenuItem onSelect={() => onDetails(phone.id)} data-mobile-details={phone.id}>{t("devices.detailsMenu")}</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem variant="destructive" onSelect={() => onRevoke(phone.id)} data-mobile-revoke-menu={phone.id}>{t("mobileSetup.revokeMenu")}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </Row>
  );
}

/** ⋯ › 연결 정보: what the row leaves out, each from the pairing record or the frame. */
function PhoneDetails({ phone, state, language, onClose }: { phone: PhoneRow; state: MobileState; language: ReturnType<typeof requireInterfaceLanguage>; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const notifications = phone.notifications === "on" ? t("mobileSetup.notificationsOn") : phone.notifications === "off" ? t("mobileSetup.notificationsOff") : t("mobileSetup.details.unasked");
  const road = phoneRoad(phone, t);
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent data-mobile-details-dialog={phone.id}>
        <DialogHeader>
          <DialogTitle>{t("mobileSetup.details.title", { name: phone.name })}</DialogTitle>
        </DialogHeader>
        <DialogBody className="space-y-md">
          <div className="divide-y divide-border rounded-md border border-border bg-card">
            {/* Shown only once the operator renamed it, beside the name it paired with. */}
            {phone.own_name ? <Row label={t("mobileSetup.details.ownName")}><Value mono={false} data-mobile-own-name={phone.id}>{phone.own_name}</Value></Row> : null}
            {/* The road its session came by, only while it is connected (mission-127). */}
            {road ? <Row label={t("mobileSetup.details.road")}><Value mono={false} data-mobile-road={phone.road ?? ""}>{road}</Value></Row> : null}
            <Row label={t("mobileSetup.details.seen")}><Value mono={false}>{lastSeen(phone.last_seen_ms, state.now_ms, phone.connected, t, language)}</Value></Row>
            <Row label={t("mobileSetup.details.notifications")}><Value mono={false}>{notifications}</Value></Row>
          </div>
          <Note>{t("mobileSetup.relay.encrypted")}</Note>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

/**
 * The QR window, which Add device › 폰 and a phone's 다시 찍기 row open: it
 * asks for one five-minute code as it opens, which brings the relay up for it,
 * shows the relay's state until the code comes, then the QR, where it opens
 * and its countdown. An expired code offers a fresh one; a phone that pairs
 * closes the window, and closing it ends the code (PRD settings-cleanup B58).
 */
function PairDialog({ state, actions, onClose }: { state: MobileState; actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const phones = useRef(state.phones.length);
  // As the window opens it asks for a code, and as it closes it takes the
  // code it showed with it; a window mounted again (React runs a mount twice
  // in development) asks again.
  const opened = useRef(actions);
  useEffect(() => {
    const atOpen = opened.current;
    atOpen.showMobileCode();
    return () => atOpen.hideMobileCode();
  }, []);
  // The code was spent: the phone it paired is in the list behind the window.
  useEffect(() => {
    if (state.phones.length > phones.current) onClose();
    phones.current = state.phones.length;
  }, [state.phones.length, onClose]);
  const since = useSinceFrame(state, 1000, state.code_expires_at_ms !== null);
  const countdown = codeCountdown(state.code_expires_at_ms, state.now_ms, since);
  // A code this window showed and lost (it ran out, which also ends the
  // relay's reason to run for it) offers a fresh one; before the first code
  // the relay's state shows.
  const shown = useRef(false);
  if (state.qr) shown.current = true;
  const expired = shown.current && (state.qr === null || countdown === null);
  const ready = state.qr !== null && !expired;
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent showCloseButton data-mobile-pair-dialog="true">
        <DialogHeader>
          <DialogTitle>{t("mobileSetup.pair")}</DialogTitle>
        </DialogHeader>
        <DialogBody className="space-y-md">
          {!ready && !expired ? (
            <div className="divide-y divide-border rounded-md border border-border bg-card">
              <RelayConnection state={state} actions={actions} />
            </div>
          ) : null}
          {ready && state.qr ? (
            <div className="flex flex-wrap items-center gap-xl" data-mobile-pairing="ready">
              <QrCode text={state.qr} />
              <div className="flex min-w-0 flex-1 flex-col gap-sm">
                <span className="text-headline font-semibold text-foreground">{t("mobileSetup.scan")}</span>
                <span className="text-subhead text-muted-foreground" data-mobile-scan="iphone">
                  {t("mobileSetup.scanIphone")}{" "}
                  <a href={APP_STORE_URL} target="_blank" rel="noopener noreferrer" className="inline-flex items-center gap-xs text-primary outline-none focus-visible:ring-1 focus-visible:ring-ring" data-mobile-app-store="true">
                    {t("mobileSetup.appStore")}
                    <ExternalLinkIcon aria-hidden="true" className="size-(--size-icon)" />
                  </a>
                </span>
                <span className="text-subhead text-muted-foreground" data-mobile-scan="other">{t("mobileSetup.scanOther")}</span>
                <span className="break-all font-mono text-subhead text-subtle-foreground" data-mobile-url={state.url ?? ""}>{state.url}</span>
                <span className="font-mono text-subhead text-muted-foreground" data-mobile-countdown={countdown ?? "expired"}>
                  {countdown ? t("mobileSetup.codeExpires", { time: countdown }) : t("mobileSetup.codeExpired")}
                </span>
              </div>
            </div>
          ) : null}
          {expired ? (
            <Row data-mobile-pairing="expired" label={<Note>{t("mobileSetup.codeExpired")}</Note>}>
              <Button variant="secondary" size="sm" onClick={() => actions.showMobileCode()} data-mobile-show-code="true">{t("mobileSetup.showQr")}</Button>
            </Row>
          ) : null}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

/** The relay's one row, including refusals. It never opens an alert. */
function RelayConnection({ state, actions }: { state: MobileState; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const status = state.relay.state;
  const problem = phoneProblem(state, t);
  const text = problem ? problem.text : status === "connected" ? t("mobileSetup.relay.connected") : t("mobileSetup.relay.connecting");
  return (
    <Row data-mobile-connection={status} label={<Status tone={problem ? "warn" : status === "connected" ? "live" : "pending"}>{text}</Status>}
      detail={<span className="text-body text-muted-foreground">{t("mobileSetup.relay.encrypted")}</span>}>
      {problem?.action === "update" ? <Button variant="secondary" size="sm" onClick={() => actions.openSettings("about")}>{t("mobileSetup.relay.update")}</Button>
        : problem?.action === "retry" ? <Button variant="secondary" size="sm" onClick={() => actions.retryMobile()}>{t("mobileSetup.relay.retry")}</Button> : null}
    </Row>
  );
}

/** The ms since `frame` arrived, ticking every `tickMs` while `live`. */
function useSinceFrame(frame: object, tickMs: number, live: boolean): number {
  const [arrived, setArrived] = useState(() => Date.now());
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const at = Date.now();
    setArrived(at);
    setNow(at);
  }, [frame]);
  useEffect(() => {
    if (!live) return;
    const timer = window.setInterval(() => setNow(Date.now()), tickMs);
    return () => window.clearInterval(timer);
  }, [tickMs, live]);
  return Math.max(0, now - arrived);
}

function QrCode({ text }: { text: string }) {
  const { t } = useInterfaceTranslation();
  const cells = useMemo(() => {
    const code = qrcode(0, "M");
    code.addData(text, "Byte");
    code.make();
    const count = code.getModuleCount();
    const dark: string[] = [];
    for (let row = 0; row < count; row += 1) {
      for (let col = 0; col < count; col += 1) {
        if (code.isDark(row, col)) dark.push(`M${col} ${row}h1v1h-1z`);
      }
    }
    return { count, path: dark.join("") };
  }, [text]);
  const quiet = 4;
  return (
    <svg
      role="img"
      aria-label={t("mobileSetup.qr")}
      viewBox={`${-quiet} ${-quiet} ${cells.count + quiet * 2} ${cells.count + quiet * 2}`}
      className="size-(--size-mobile-qr) shrink-0 rounded-lg"
      data-mobile-qr={text}
      shapeRendering="crispEdges"
    >
      <rect x={-quiet} y={-quiet} width={cells.count + quiet * 2} height={cells.count + quiet * 2} className="fill-qr-background" />
      <path d={cells.path} className="fill-qr-foreground" />
    </svg>
  );
}
