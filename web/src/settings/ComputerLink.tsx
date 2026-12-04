// Add device › Hide가 있는 컴퓨터 (mission-127, Doop ⑤; PRD device-connect-iroh
// B1, B2, B50): the two ways two Hides pair, on one screen. The first card
// opens another computer by the link its Hide shared; the second lets
// another computer open this one, by a one-time link this card makes when
// 공유하기 is pressed. Either way the four words are compared in the window
// a pairing opens wherever the operator is (`PairingDialogs`): this window
// closes once the daemon took a pasted link, or once a machine pasted this
// computer's. The link lives nine minutes and works once (hided owns both),
// and closing this window keeps it.

import { ArrowRightIcon, InfoIcon, LaptopIcon, MonitorIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import type { Actions } from "../actions";
import { DeviceTile } from "../components/device-tile";
import { Note, Status } from "../components/settings-rows";
import { Button } from "../components/ui/button";
import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { Input } from "../components/ui/input";
import { useInterfaceTranslation } from "../i18n/client";
import { isPairLink, refusalKey, timeLeft } from "../pairing";
import { useShellStore } from "../store";
import { askForFirewallOnce } from "./firewall";
import { useNow } from "./PairingRows";

export function ComputerLinkDialog({ actions, onClose }: { actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  // A machine that pasted this computer's link is asked in the allow window, which this one makes way for.
  const pasted = useShellStore((s) => s.pairing?.asks.some((ask) => ask.kind === "link") ?? false);
  useEffect(() => {
    if (pasted) onClose();
  }, [pasted, onClose]);
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent showCloseButton className="w-(--size-dialog-wide)" data-add-computer="true">
        <DialogHeader>
          <DialogTitle>{t("devices.addKind.hide")}</DialogTitle>
        </DialogHeader>
        <DialogBody className="space-y-md">
          <WayCard from={LaptopIcon} to={MonitorIcon} lit="from" title={t("pairing.add.openTitle")} line={t("pairing.add.linkDescription")} data-add-computer-way="open">
            <AddByLink actions={actions} onStarted={onClose} />
          </WayCard>
          <WayCard from={MonitorIcon} to={LaptopIcon} lit="to" title={t("pairing.share.title")} line={t("pairing.share.caption")} data-add-computer-way="share">
            <ShareLink actions={actions} />
          </WayCard>
          <p className="flex items-start gap-xs break-keep text-body text-muted-foreground" data-add-computer-words="true">
            <InfoIcon aria-hidden="true" className="mt-xxs size-(--size-icon) shrink-0" />
            {t("pairing.add.wordsNote")}
          </p>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

/** One way two Hides pair: which computer opens which (the lit one is this computer), what to do, and its field. */
function WayCard({ from, to, lit, title, line, children, ...data }: { from: typeof LaptopIcon; to: typeof LaptopIcon; lit: "from" | "to"; title: string; line: string; children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <section className="flex items-start gap-lg rounded-md border border-border p-md" {...data}>
      <span className="flex shrink-0 items-center gap-xs" aria-hidden="true">
        <DeviceTile icon={from} lit={lit === "from"} />
        <ArrowRightIcon className="size-(--size-icon) text-muted-foreground" />
        <DeviceTile icon={to} lit={lit === "to"} />
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-sm">
        <div className="flex flex-col gap-xxs">
          <h3 className="text-subhead font-semibold text-foreground">{title}</h3>
          <p className="break-keep text-body text-muted-foreground">{line}</p>
        </div>
        {children}
      </div>
    </section>
  );
}

/**
 * Open another computer by the link its Hide shared (B2): the field takes
 * the whole link, and Connect starts the pairing, whose words and outcome
 * the pairing window shows wherever the operator is.
 */
export function AddByLink({ actions, onStarted }: { actions: Actions; onStarted: () => void }) {
  const { t } = useInterfaceTranslation();
  const [link, setLink] = useState("");
  const [sentAt, setSentAt] = useState<string | null>(null);
  const result = useShellStore((s) => (s.pairingResult?.verb === "join" && s.pairingResult.request_id === sentAt ? s.pairingResult : null));
  const refused = result && !result.ok ? (refusalKey(result.reason) ?? "pairing.failed.ended") : null;
  // The pairing window takes over once the daemon took the link.
  useEffect(() => {
    if (result?.ok) onStarted();
  }, [result, onStarted]);
  const submit = () => {
    if (!isPairLink(link)) return;
    const request = `join-${Date.now()}`;
    setSentAt(request);
    actions.pairing("join", { link: link.trim(), request_id: request });
  };
  return (
    <div className="space-y-xs" data-add-by-link="true">
      <div className="flex items-center gap-sm">
        <Input
          aria-label={t("pairing.add.linkAria")}
          value={link}
          placeholder={t("pairing.add.linkPlaceholder")}
          spellCheck={false}
          autoComplete="off"
          className="font-mono"
          data-add-link-input="true"
          onChange={(event) => setLink(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") submit();
          }}
        />
        <Button variant="secondary" disabled={!isPairLink(link)} data-add-link-go="true" onClick={submit}>{t("pairing.add.connect")}</Button>
      </div>
      {refused ? <Note tone="warn" data-add-link-refused={result?.reason ?? ""}>{t(refused)}</Note> : null}
    </div>
  );
}

/**
 * This computer's one-time link (B1, B50): made when 공유하기 is pressed,
 * unless one is already shared, which shows again; then the link with
 * 복사, how long it has left counted down each second, and that it works
 * once, with 링크 끝내기. A link that ran out offers a new one.
 */
function ShareLink({ actions }: { actions: Actions }) {
  const { t, i18n } = useInterfaceTranslation();
  const offer = useShellStore((s) => s.pairing?.offer ?? null);
  const refused = useShellStore((s) => (s.pairingResult?.verb === "share" && !s.pairingResult.ok ? refusalKey(s.pairingResult.reason) : null));
  const now = useNow(offer !== null);
  // Whether this card asked for a link: one that then ends says so, rather than offering 공유하기 again.
  const [asked, setAsked] = useState(false);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    if (offer) setSeen(true);
  }, [offer]);
  const make = () => {
    setAsked(true);
    setSeen(false);
    actions.pairing("share", { language: i18n.language });
    void askForFirewallOnce();
  };
  if (offer) {
    return (
      <div className="space-y-xs" data-pair-share="link">
        <div className="flex items-center gap-sm">
          <Input readOnly value={offer.link} aria-label={t("pairing.share.linkAria")} className="font-mono" onFocus={(event) => event.currentTarget.select()} data-pair-link="true" />
          <Button variant="secondary" data-pair-copy="true" onClick={() => void actions.copyText(offer.link, "pairing link")}>{t("pairing.share.copy")}</Button>
        </div>
        <Note data-pair-left="true">
          {t("pairing.share.left", { time: timeLeft(offer.expires_unix_ms, now) })}
          {" · "}
          <Button variant="text" size="inline" data-pair-share-end="true" onClick={() => actions.pairing("end_share")}>{t("pairing.share.end")}</Button>
        </Note>
      </div>
    );
  }
  if (asked && !seen && refused) return <Note tone="warn" data-pair-share="refused">{t(refused)}</Note>;
  if (asked && !seen) return <Status tone="pending" data-pair-share="making">{t("pairing.share.making")}</Status>;
  return (
    <div className="flex flex-wrap items-center gap-sm" data-pair-share={seen ? "ended" : "none"}>
      {seen ? <Note>{t("pairing.share.ended")}</Note> : null}
      <Button variant="secondary" data-pair-share-make="true" onClick={make}>{seen ? t("pairing.share.again") : t("devices.share")}</Button>
    </div>
  );
}
