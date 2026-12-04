// The start page's screens that connect a computer: the first screen that says what to do, in order, with the QR scan as
// the one big button, and the settings reached from its corner; and 컴퓨터 추가, the add page, with a way back, the pasted
// link folded under the scan and one line for SSH servers. They are the loader's own and hold no store: the page with a computer keeps the list
// screen, and its Settings is the fourth tab of the phone app.

import { useState } from "react";
import { ChevronLeftIcon, PlayIcon, QrCodeIcon, SettingsIcon } from "lucide-react";
import type { TFunction } from "i18next";
import { decodeQr, type PairingQr } from "../../../hide-relay-protocol/web";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { appHost } from "./appHost";
import { relayReady } from "./relayRuntime";
import { isScannerFailure, isScanRefusal, scanInApp, WebScanner, type ScanError } from "./ScanQr";
import { AboutSection, DisplaySection, ROW_INSET, Section } from "./SettingsParts";

/** One numbered step: a bold title with an optional line under it, or, `plain`, one sentence in the body's weight. */
function Step({ n, title, plain, children }: { n: number; title: string; plain?: boolean; children?: React.ReactNode }) {
  return (
    <li className="flex gap-md">
      <span aria-hidden="true" className="grid size-(--size-icon-lg) shrink-0 place-items-center rounded-full bg-muted text-body font-semibold text-muted-foreground">{n}</span>
      <div className="flex min-w-0 flex-col">
        <b className={plain ? "break-keep text-subhead font-normal text-subtle-foreground wrap-anywhere" : "break-keep text-subhead font-semibold wrap-anywhere"}>{title}</b>
        {children ? <span className="break-keep text-body text-muted-foreground wrap-anywhere">{children}</span> : null}
      </div>
    </li>
  );
}

function Steps({ t }: { t: TFunction }) {
  return (
    <ol className="flex flex-col gap-lg pt-xl">
      <Step n={1} title={t("mobile.first.step1")}>{t("mobile.first.step1Body")} · <a className="underline underline-offset-4" href="https://withhide.dev" target="_blank" rel="noopener noreferrer">withhide.dev</a></Step>
      <Step n={2} title={t("mobile.first.step2")}>{t("mobile.first.step2Body")}</Step>
      <Step n={3} title={t("mobile.first.step3")} />
    </ol>
  );
}

/** What the start page says went wrong, each a `mobile.relay.*` line: a scan's, the saved computers' storage, the page's load, the browser's limit. */
export type StartError = ScanError | "storage" | "loadError" | "limit";

/**
 * The QR scan as the screen's one big button, with why the last try gave no pairing on one warning line above it (a
 * `mobile.relay.*` key); after a code was read and refused the button reads 다시 스캔. On a screen with the paste row
 * (`paste`), a scanner that did not open also says the link can be pasted there.
 */
function ScanButton({ t, error, onScan, paste }: { t: TFunction; error: StartError | null; onScan: () => void; paste?: boolean }) {
  return <>
    {error ? <p role="alert" className="break-keep pb-md text-center text-body text-warning wrap-anywhere" data-phone-scan-error={error}>
      {t(`mobile.relay.${error}`)}{paste && isScannerFailure(error) ? <> {t("mobile.relay.scannerPaste")}</> : null}
    </p> : null}
    <Button className="min-h-(--size-touch-target) gap-sm text-subhead" data-phone-scan="true" onClick={onScan}>
      <QrCodeIcon aria-hidden="true" className="size-(--size-icon)" />{t(isScanRefusal(error) ? "mobile.relay.scanAgain" : "mobile.relay.scan")}
    </Button>
  </>;
}

/** The first screen: what Hide is, the three steps, the QR scan as the big button with why the last try failed, and the demo under it. */
export function FirstScreen({ t, error, onScan, onDemo, onSettings }: { t: TFunction; error: StartError | null; onScan: () => void; onDemo: () => void; onSettings: () => void }) {
  return (
    <main className="phone-safe-top phone-safe-bottom flex min-h-full flex-col px-xl" data-phone-first="true">
      <header className="flex items-center justify-between pt-lg">
        <h1 className="text-headline font-semibold">hide</h1>
        <Button variant="ghost" size="icon" className="min-h-(--size-touch-target) min-w-(--size-touch-target) text-muted-foreground" aria-label={t("mobile.settings.title")} data-phone-first-settings="true" onClick={onSettings}>
          <SettingsIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
      </header>
      <h2 className="pt-xl text-headline font-semibold">{t("mobile.first.title")}</h2>
      <p className="pt-xs text-subhead text-subtle-foreground">{t("mobile.first.lead")}</p>
      <Steps t={t} />
      <div className="min-h-xl flex-1" />
      <ScanButton t={t} error={error} onScan={onScan} />
      <Button variant="ghost" className="mt-xs min-h-(--size-touch-target) gap-sm text-subhead" data-phone-demo-entry="true" onClick={onDemo}>
        <PlayIcon aria-hidden="true" className="size-(--size-icon)" />{t("mobile.demo.try")}
      </Button>
      <p className="pb-lg text-center text-body text-muted-foreground">{t("mobile.demo.tryHint")}</p>
    </main>
  );
}

/**
 * 컴퓨터 추가, the add page every 기기 추가 opens (`/?add=1`): a back arrow and the title, the three steps that start at the
 * computer's 설정 › 기기 › 기기 추가 › 폰, the QR scan as the big button, the pasted link as one small row under it that opens a
 * field and 연결 in place, and one quiet line saying an SSH server is added in the computer's Hide and shows under it by itself.
 * In the app the scan is the app's own camera; in a browser it is the browser's camera, drawn like it. A browser that keeps
 * as many computers as it can says so before anything is scanned.
 */
export function AddScreen({ t, full, onBack, onPair }: { t: TFunction; full: boolean; onBack: () => void; onPair: (pair: PairingQr) => void }) {
  const [camera, setCamera] = useState(false);
  const [pasting, setPasting] = useState(false);
  const [link, setLink] = useState("");
  const [error, setError] = useState<ScanError | null>(null);
  const paste = () => void relayReady().then(() => { const pair = decodeQr(link.trim()); setLink(""); onPair(pair); }).catch(() => setError("qrError"));
  if (camera) return <WebScanner t={t} onPair={(pair) => { setCamera(false); onPair(pair); }} onRefused={(why) => { setCamera(false); setError(why); }} onClose={() => setCamera(false)}
    onPaste={() => { setCamera(false); setPasting(true); }} />;
  return (
    <main className="phone-safe-top phone-safe-bottom flex min-h-full flex-col px-xl" data-phone-add-screen="true">
      <header className="-ml-sm flex items-center gap-xs pt-lg">
        <Button variant="ghost" size="icon" className="min-h-(--size-touch-target) min-w-(--size-touch-target) text-muted-foreground" aria-label={t("common.back")} data-phone-add-back="true" data-phone-back="add" onClick={onBack}>
          <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
        <h1 className="text-headline font-semibold">{t("mobile.add.title")}</h1>
      </header>
      <ol className="flex flex-col gap-lg pt-xl">
        <Step n={1} plain title={t("mobile.add.step1")} />
        <Step n={2} plain title={t("mobile.add.step2")} />
        <Step n={3} plain title={t("mobile.add.step3")} />
      </ol>
      <div className="min-h-xl flex-1" />
      {full ? <p role="status" className="break-keep pb-md text-body text-muted-foreground wrap-anywhere" data-phone-add-full="true">{t("mobile.relay.limit")}</p> : null}
      <ScanButton t={t} error={error} paste onScan={() => {
        setError(null);
        if (appHost()) void scanInApp(t, onPair, setError);
        else setCamera(true);
      }} />
      {pasting ? (
        <form className="flex gap-sm pt-md" onSubmit={(event) => { event.preventDefault(); setError(null); paste(); }}>
          <Input autoFocus aria-label={t("mobile.relay.paste")} placeholder={t("mobile.relay.paste")} value={link} autoComplete="off" maxLength={1024}
            className="h-(--size-touch-target) flex-1 text-subhead" onChange={(event) => setLink(event.target.value)} />
          <Button type="submit" variant="secondary" disabled={!link.trim()} className="min-h-(--size-touch-target) shrink-0 px-lg text-subhead" data-phone-paste-connect="true">{t("mobile.relay.connect")}</Button>
        </form>
      ) : (
        <Button variant="text" className="mt-xs min-h-(--size-touch-target) self-center text-body" data-phone-paste-open="true" onClick={() => setPasting(true)}>
          {t("mobile.relay.paste")}
        </Button>
      )}
      <p className="break-keep pt-sm pb-lg text-center text-caption text-muted-foreground wrap-anywhere" data-phone-add-server="true">{t("mobile.add.server")}</p>
    </main>
  );
}

/** Settings with no computer: the computers section is the empty line, and display and about are the tab's own. */
export function StartSettings({ t, onBack }: { t: TFunction; onBack: () => void }) {
  return (
    <main className="phone-safe-top phone-safe-bottom flex min-h-full flex-col" data-phone-settings="true">
      <header className="flex items-center gap-xs px-lg">
        <Button variant="ghost" size="icon" className="min-h-(--size-touch-target) min-w-(--size-touch-target) text-muted-foreground" aria-label={t("common.back")} data-phone-settings-back="true" data-phone-back="settings" onClick={onBack}>
          <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
        <h1 className="text-headline font-semibold">{t("mobile.settings.title")}</h1>
      </header>
      <Section title={t("mobile.settings.computers")} data-phone-settings-section="computers">
        <p className={`break-keep py-sm text-body text-muted-foreground wrap-anywhere ${ROW_INSET}`}>{t("mobile.first.noComputers")}</p>
      </Section>
      <DisplaySection t={t} follows="phone" />
      <AboutSection t={t} />
    </main>
  );
}
