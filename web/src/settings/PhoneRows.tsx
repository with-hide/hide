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

import { MoreHorizontalIcon, SmartphoneIcon } from "lucide-react";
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
import { APP_STORE_URL, PLAY_STORE_URL, codeCountdown, lastSeen, phoneProblem, phoneRoad, type MobileState, type PhoneRow } from "../mobileSettings";
import { useShellStore } from "../store";
import { RenameDevice } from "./RenameDevice";
import { DeviceListRow } from "./DeviceListRow";
import { phoneRowLine } from "./rowLines";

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
  // With no phone that can connect the link may still run, for a bot connection or to tell a revoked phone so: its trouble is no phone's.
  const problem = mobile.phones.some((row) => !row.rescan) ? phoneProblem(mobile, t) : null;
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
        empty={mobile.phones.length === 0 ? <NoPhone onPair={onPair} /> : undefined}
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
 * One phone, drawn as every device is (`DeviceListRow`, mission-127): what
 * the operator would read about it (when it was last seen while away, its
 * notifications, the days until the seven-day revoke), its state, and ⋯.
 * The pairing record carries no system of its own, so none is shown
 * (design 10). A phone paired the old Tailscale way says instead, as a
 * warning, that it needs the QR scanned again, with the one button that
 * opens it.
 */
function PhoneRowView({ phone, now, language, onPair, onRename, onDetails, onRevoke }: { phone: PhoneRow; now: number; language: ReturnType<typeof requireInterfaceLanguage>; onPair: () => void; onRename: (id: string) => void; onDetails: (id: string) => void; onRevoke: (id: string) => void }) {
  const { t } = useInterfaceTranslation();
  // The daemon's clock decides "just now" and the revoke date; this only adds the time since its frame.
  const say = phoneRowLine(phone, now + useSinceFrame(phone, 30_000, true), t, language);
  return (
    <DeviceListRow
      data-mobile-phone-row={phone.id}
      data-mobile-phone={phone.id}
      data-mobile-phone-state={`${phone.id}:${phone.rescan ? "rescan" : phone.connected ? "connected" : "away"}`}
      icon={SmartphoneIcon}
      name={phone.name}
      say={say}
      action={phone.rescan ? <Button variant="secondary" size="sm" onClick={onPair} data-mobile-rescan-qr={phone.id}>{t("mobileSetup.showQr")}</Button> : undefined}
      menu={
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
      }
    />
  );
}

/** No phone yet: one dashed row that says so, whose 폰 연결 › opens the QR window at once (Doop ②). */
function NoPhone({ onPair }: { onPair: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex items-center justify-between gap-md rounded-md border border-dashed border-border px-md py-md" data-mobile-empty="true">
      <span className="break-keep text-body text-muted-foreground">{t("mobileSetup.empty")}</span>
      <Button variant="text" size="inline" className="shrink-0 text-body" onClick={onPair} data-mobile-empty-pair="true">{t("mobileSetup.emptyPair")} ›</Button>
    </div>
  );
}

/**
 * ⋯ › 연결 정보 (Doop ⑦): the road a connected phone came by, when it was
 * last seen, its notifications and, once the operator renamed it, the name
 * it paired with. The note under them says who can read what passes; on the
 * relay, or while no road is known, it adds that the same Tailscale would
 * connect the two without the relay.
 */
function PhoneDetails({ phone, state, language, onClose }: { phone: PhoneRow; state: MobileState; language: ReturnType<typeof requireInterfaceLanguage>; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const notifications = phone.notifications === "on" ? t("mobileSetup.notificationsOn") : phone.notifications === "off" ? t("mobileSetup.notificationsOff") : t("mobileSetup.details.unasked");
  const road = phoneRoad(phone, t);
  const direct = phone.connected && phone.road === "direct";
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent showCloseButton initialFocus="container" data-mobile-details-dialog={phone.id}>
        <DialogHeader>
          <DialogTitle>{t("mobileSetup.details.title", { name: phone.name })}</DialogTitle>
        </DialogHeader>
        <DialogBody className="space-y-md">
          <div className="divide-y divide-border rounded-md border border-border bg-card">
            {/* The road its session came by, only while it is connected (mission-127). */}
            {road ? <Row label={t("mobileSetup.details.road")}><Value mono={false} data-mobile-road={phone.road ?? ""}>{road}</Value></Row> : null}
            <Row label={t("mobileSetup.details.seen")}><Value mono={false}>{lastSeen(phone.last_seen_ms, state.now_ms, phone.connected, t, language)}</Value></Row>
            <Row label={t("mobileSetup.details.notifications")}><Value mono={false}>{notifications}</Value></Row>
            {/* Shown only once the operator renamed it, beside the name it paired with. */}
            {phone.own_name ? <Row label={t("mobileSetup.details.ownName")}><Value mono={false} data-mobile-own-name={phone.id}>{phone.own_name}</Value></Row> : null}
          </div>
          <Note data-mobile-details-note={direct ? "direct" : "relay"}>{t(direct ? "mobileSetup.relay.encrypted" : "mobileSetup.details.noteRelay")}</Note>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

/**
 * The QR window, which Add device › 폰, the dashed no-phone row and a
 * phone's 다시 찍기 row open (Doop ④): it asks for one five-minute code as it
 * opens, which brings the relay up for it, shows the relay's state until the
 * code comes, then the one QR every phone pairs with, how to scan it with the
 * Hide app (from the App Store or Google Play) or, without the app, with the
 * camera, and its countdown. An expired code offers a fresh one; a phone that
 * pairs closes the window, and closing it ends the code (PRD
 * settings-cleanup B58).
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
      <DialogContent showCloseButton className="w-(--size-dialog-wide)" data-mobile-pair-dialog="true">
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
                <span className="text-title font-semibold text-foreground">{t("mobileSetup.scan")}</span>
                <span className="break-keep text-subhead text-subtle-foreground" data-mobile-scan="app">{t("mobileSetup.scanApp")}</span>
                <StoreBadges />
                <span className="break-keep text-body text-muted-foreground" data-mobile-scan="camera">{t("mobileSetup.scanCamera")}</span>
                <span className="text-body text-muted-foreground tabular-nums" data-mobile-countdown={countdown ?? "expired"}>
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

/** Where to get the Hide app: each store's page, an outlined link with its mark. */
function StoreBadges() {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex flex-wrap gap-sm" data-mobile-stores="true">
      <Button asChild variant="outline">
        <a href={APP_STORE_URL} target="_blank" rel="noopener noreferrer" data-mobile-app-store="true">
          <StoreMark d={APPLE_MARK} />
          {t("mobileSetup.appStore")}
        </a>
      </Button>
      <Button asChild variant="outline">
        <a href={PLAY_STORE_URL} target="_blank" rel="noopener noreferrer" data-mobile-play-store="true">
          <StoreMark d={PLAY_MARK} />
          {t("mobileSetup.googlePlay")}
        </a>
      </Button>
    </span>
  );
}

// The two stores' marks, one path each on a 24-unit box (Material's apple and Simple Icons' Google Play).
const APPLE_MARK = "M17.05 20.28c-.98.95-2.05.8-3.08.35c-1.09-.46-2.09-.48-3.24 0c-1.44.62-2.2.44-3.06-.35C2.79 15.25 3.51 7.59 9.05 7.31c1.35.07 2.29.74 3.08.8c1.18-.24 2.31-.93 3.57-.84c1.51.12 2.65.72 3.4 1.8c-3.12 1.87-2.38 5.98.48 7.13c-.57 1.5-1.31 2.99-2.54 4.09zM12.03 7.25c-.15-2.23 1.66-4.07 3.74-4.25c.29 2.58-2.34 4.5-3.74 4.25";
const PLAY_MARK = "m22.018 13.298l-3.919 2.218l-3.515-3.493l3.543-3.521l3.891 2.202a1.49 1.49 0 0 1 0 2.594M1.337.924a1.5 1.5 0 0 0-.112.568v21.017c0 .217.045.419.124.6l11.155-11.087zm12.207 10.065l3.258-3.238L3.45.195a1.47 1.47 0 0 0-.946-.179zm0 2.067l-11 10.933c.298.036.612-.016.906-.183l13.324-7.54z";

function StoreMark({ d }: { d: string }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className="size-(--size-icon)">
      <path d={d} fill="currentColor" />
    </svg>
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

/** The pairing code as a QR, drawn in the QR's own two colours; the What's new devices scene draws it with an example code. */
export function QrCode({ text }: { text: string }) {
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
