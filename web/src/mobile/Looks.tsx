// The phone's 볼 것 (PRD mobile-companion-ui B10-B19, B23-B27, D-06..D-10; mission-177): the Views the agent opened that are open now,
// split into not seen and seen, as rows under the words of the turn that opened them (`LookCards`), and one View opened full screen
// (`LookScreen`) as a change list, a document, an image, a PDF or the words that say why there is nothing to draw, its head paging
// through the others. The phone holds no path: a row is a View id, and hided finds the file (D-16).

import { StatusMark } from "../components/status-mark";
import { AppWindowIcon, ChevronDownIcon, ChevronRightIcon, ChevronUpIcon, FileDiffIcon, FileIcon, FileKeyIcon, FileLockIcon, FileTextIcon, FileWarningIcon, FileXIcon, GlobeIcon, ImageIcon, LaptopIcon, Loader2Icon, MonitorOffIcon, RefreshCwIcon } from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { Elapsed, useElapsed } from "../components/elapsed";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { formatBytes, formatDateTime } from "../i18n/format";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useInterfaceTranslation } from "../i18n/translator";
import { clampOffset, zoomBy, type LookContent } from "./lookContent";
import { closeLook, openPublic, pageLook, pressLook, refreshLook, retryLook } from "./connection";
import { ChangesBody, Counts } from "./LookChanges";
import { lookPlace, type LookPlace } from "./lookPages";
import { OfflineText } from "./OfflineText";
import { useKeptTop } from "./keptTop";
import { ViewsChipFace } from "../components/desk/output-shelf";
import { PageHead } from "./layout";
import { PhoneChip } from "./parts";
import { renderMarkdown } from "./markdown";
import { deviceNameOf, splitLooks, type LookKind, type LookRow } from "./protocol";
import { outOfReach, quietRetry, usePhone, type LookCopy, type Looks, type Viewing } from "./store";
import type { DeskOutput, DeskOutputKind } from "../snapshot";
import { closeSentFile, openSentFile } from "./stills";

/** The PDF reader, loaded with the first PDF opened. */
const PdfBody = lazy(() => import("./LookPdf").then((module) => ({ default: module.PdfBody })));

const KIND_ICON: Record<LookKind, typeof FileIcon> = { changes: FileDiffIcon, doc: FileTextIcon, image: ImageIcon, page: GlobeIcon, html: AppWindowIcon, pdf: FileTextIcon, other: FileIcon };
/** Why a View cannot be read, under its icon, with nothing to retry: a checkout file gone or outside every project folder, an outside file the desktop app no longer holds an opening for, that became a link or a folder, or that no open desktop app can read, and a computer that turned the read away. */
const FILE_REASON = {
  not_found: { Icon: FileXIcon, title: "mobile.look.notFound", reason: "mobile.look.notFoundReason" },
  outside_roots: { Icon: FileLockIcon, title: "mobile.look.outsideRoots", reason: "mobile.look.outsideRootsReason" },
  grant_expired: { Icon: FileKeyIcon, title: "mobile.look.grantExpired", reason: "mobile.look.grantExpiredReason" },
  file_replaced: { Icon: FileWarningIcon, title: "mobile.look.fileReplaced", reason: "mobile.look.fileReplacedReason" },
  no_window: { Icon: MonitorOffIcon, title: "mobile.look.noWindow", reason: "mobile.look.noWindowReason" },
  refused: { Icon: LaptopIcon, title: "mobile.look.refused", reason: "mobile.look.refusedReason" },
} as const;
/** The sentence for a page whose screen cannot be taken, when hided says why. */
const PAGE_REASON = { no_window: "mobile.look.pageNoWindow", window_elsewhere: "mobile.look.pageElsewhere", not_drawn: "mobile.look.pageNotDrawn" } as const;

/** What a View is, as every row and the viewer's head say it (B12): its kind, and that it is outside the project when it is. */
export function useKindWord() {
  const { t } = useInterfaceTranslation();
  return (row: Pick<LookRow, "kind" | "public" | "outside">) =>
    [t(row.public ? "mobile.look.kind.web" : `mobile.look.kind.${row.kind}`), row.outside ? t("mobile.look.outside") : null].filter(Boolean).join(" · ");
}

/** Where the viewer's back goes: its name for a screen reader, and the mark tests press it by. */
export type LookBack = { label: string; tag: string };

/** Which page of a PDF is on screen, and of how many. */
export type PdfPage = { at: number; total: number };

/**
 * A View full screen (mission-177, frames ② to ⑦), one viewer wherever it was pressed: its head with its name, what it is and
 * `⌃ 2/4 ⌄` through the others of its list, a line saying how old the copy on screen is when it is not the computer's own now, then
 * its content. `children` stand between the head and the content.
 */
export function LookScreen({ look, rows, back, children }: { look: Viewing; rows: readonly LookRow[]; back: LookBack; children?: ReactNode }) {
  // With the View it is of, so the next one's first drawing never wears the last one's page.
  const [page, setPage] = useState<{ of: string; page: PdfPage | null } | null>(null);
  const id = look.row.id;
  const onPage = useCallback((next: PdfPage | null) => setPage({ of: id, page: next }), [id]);
  const place = lookPlace(look.row.id, look.order, rows);
  return (
    <>
      <PageHead
        back={{ ...back, onClick: closeLook }}
        title={<ViewingTitle row={look.row} />}
        line={<ViewingFacts row={look.row} content={look.content} page={page?.of === id ? page.page : null} />}
        action={place ? <Pager place={place} /> : null}
        data-phone-viewing={look.row.name}
      />
      {children}
      <CopyLine copy={look.copy} renewing={look.refreshing} />
      {/* Another View is another viewer, so no zoom, fold or page number of the last one stays. */}
      <LookViewer key={look.row.id} row={look.row} content={look.content} refreshing={look.refreshing} onPage={onPage} />
    </>
  );
}

/**
 * The head's title: the View's name, and for a change what it is before the file it was opened on (frame ②), since its second line says
 * how much changed and not that it is a change. A narrow phone wraps it, so the kind never cuts the file's name away.
 */
function ViewingTitle({ row }: { row: LookRow }) {
  const word = useKindWord()(row);
  if (row.kind !== "changes") return row.name;
  return <span className="line-clamp-3 break-keep whitespace-normal">{word} · {row.name}</span>;
}

/** The head's second line: how much a change list changed, which page of a PDF is on screen, else what the View is. */
function ViewingFacts({ row, content, page }: { row: Pick<LookRow, "kind" | "public" | "outside">; content: LookContent; page: PdfPage | null }) {
  const { t } = useInterfaceTranslation();
  const word = useKindWord()(row);
  if (content.state === "changes" && content.count > 0) {
    return (
      <>
        <span data-phone-look-files={content.count}>{t("mobile.look.fileCount", { count: content.count })}</span>
        <span aria-hidden="true">·</span>
        <Counts added={content.added} removed={content.removed} />
      </>
    );
  }
  return (
    <>
      <span>{word}</span>
      {content.state === "pdf" && page ? (
        <>
          <span aria-hidden="true">·</span>
          <span data-phone-look-pdf-page={page.at}>{t("mobile.look.pdfPage", { page: page.at, total: page.total })}</span>
        </>
      ) : null}
    </>
  );
}

/**
 * `⌃ 2/4 ⌄`: the View before and after in the order it was pressed in, off at each end, in a track of its own as a mail reader pages
 * its letters: up and down, never a second `‹` beside the page's back. Never a swipe, which a wide page and a PDF take.
 */
function Pager({ place }: { place: LookPlace }) {
  const { t } = useInterfaceTranslation();
  const step = (row: LookRow | null, label: string, Icon: typeof ChevronUpIcon, tag: string) => (
    <Button variant="ghost" size="icon" className="size-(--size-touch-target) rounded-full text-foreground" aria-label={label} disabled={row === null} data-phone-look-page={tag} onClick={() => row && pageLook(row)}>
      <Icon aria-hidden="true" className="size-(--size-icon-lg)" />
    </Button>
  );
  return (
    <div className="ml-sm flex items-center rounded-full bg-secondary" data-phone-look-pager={`${place.at}/${place.total}`}>
      {step(place.previous, t("mobile.look.previous"), ChevronUpIcon, "previous")}
      <span role="status" className="font-mono text-body text-muted-foreground">
        <span aria-hidden="true">{place.at}/{place.total}</span>
        <span className="sr-only">{t("mobile.look.place", { at: place.at, total: place.total })}</span>
      </span>
      {step(place.next, t("mobile.look.next"), ChevronDownIcon, "next")}
    </div>
  );
}

/**
 * Why the content may be old, over it (frame ⑥): the computer is out of reach, or it could not send a newer one than the copy this
 * phone kept; and how long ago the copy came. Nothing while what is on screen is the computer's own now.
 */
function CopyLine({ copy, renewing }: { copy: LookCopy; renewing: boolean }) {
  const { t } = useInterfaceTranslation();
  const offline = usePhone(outOfReach);
  // A kept copy opened before the connection is up again is read anew the moment it is.
  const retrying = usePhone(quietRetry);
  const elapsed = useElapsed(copy.receivedAt);
  if (!offline && (!copy.kept || renewing || retrying)) return null;
  return (
    <div className="flex shrink-0 items-start gap-sm bg-secondary px-lg py-sm text-subhead text-subtle-foreground" data-phone-look-copy={copy.kept ? "kept" : "read"} data-phone-unreachable={offline ? "true" : undefined}>
      <span aria-hidden="true" className="flex h-lh shrink-0 items-center"><span className="size-(--spacing-sm) rounded-full bg-warning" /></span>
      <p className="min-w-0 break-keep">
        {offline ? <span role="status"><OfflineText /></span> : null}
        {offline && elapsed ? " · " : null}
        {elapsed ? <span>{t("mobile.look.received", { elapsed })}</span> : null}
      </p>
    </div>
  );
}

/** `뷰 N` on a head's second line, an agent's and a bot's thread's: the desktop's face in the phone's chip, opening the 볼 것 list; `on` while that list stands under this very head. */
export function LooksChip({ count, unseen, on, onPress, ...data }: { count: number; unseen: boolean; on?: boolean; onPress: () => void } & Record<`data-${string}`, string | number | undefined>) {
  const { t } = useInterfaceTranslation();
  const name = t("desk.views.chip", { count });
  return (
    <Button variant="ghost" className="-my-sm h-auto min-h-(--size-touch-target) shrink-0 px-none py-none font-normal hover:bg-transparent" aria-label={unseen ? `${name}, ${t("desk.outputs.unseen")}` : name} aria-pressed={on} onClick={onPress} {...data}>
      <PhoneChip className={on ? "bg-selected text-foreground" : "text-subtle-foreground"}>
        <ViewsChipFace count={count} unseen={unseen} icon="size-(--size-icon) shrink-0" />
      </PhoneChip>
    </Button>
  );
}

/**
 * The Views a turn opened, under its words (frame ①): each as the 볼 것 list has it now, its kind's mark, its name and what it is, with
 * the 볼 것 dot while it is not looked at.
 */
export function LookCards({ rows, onPress }: { rows: readonly LookRow[]; onPress: (row: LookRow) => void }) {
  const { t } = useInterfaceTranslation();
  const kindWord = useKindWord();
  if (rows.length === 0) return null;
  return (
    <ul className="flex min-w-0 flex-col gap-sm py-xs" data-phone-turn-looks={rows.length}>
      {rows.map((row) => {
        const Icon = KIND_ICON[row.kind];
        const word = kindWord(row);
        return (
          <li key={row.id}>
            <RowButton
              className="min-h-(--size-touch-target) gap-md rounded-lg border border-border bg-card px-md py-sm active:bg-accent"
              aria-label={lookLabel(t, row, word)}
              data-phone-turn-look={row.id}
              data-phone-look-unseen={row.unseen ? "true" : "false"}
              onClick={() => onPress(row)}
            >
              <Icon aria-hidden="true" className="size-(--size-icon-lg) shrink-0 text-muted-foreground" />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="line-clamp-2 wrap-anywhere text-title font-medium text-foreground">{row.name}</span>
                <span className="text-body text-muted-foreground">{word}</span>
              </span>
              {row.unseen ? <StatusMark mark="look" className="shrink-0" data-phone-look-dot="true" /> : null}
              <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-lg) shrink-0 text-muted-foreground" />
            </RowButton>
          </li>
        );
      })}
    </ul>
  );
}

/** A View's row read aloud: whether it is still to look at, its name and what it is. */
function lookLabel(t: ReturnType<typeof useInterfaceTranslation>["t"], row: LookRow, word: string): string {
  return [row.unseen ? t("mobile.look.notSeen") : null, row.name, word].filter(Boolean).join(", ");
}

/** The list: 안 본 것 and 본 것, each with its rows; nothing is drawn until hided has listed the Views (B12). */
export function LooksList({ looks, scrollKey }: { looks: Looks | null; /** Whose list it is, by which its scroll place is kept while one of its Views is open. */ scrollKey: string }) {
  const { t } = useInterfaceTranslation();
  const box = useKeptTop<HTMLDivElement>(`looks:${scrollKey}`, { whole: looks !== null });
  const parts = useMemo(() => splitLooks(looks?.rows ?? []), [looks]);
  return (
    <div ref={box} className="min-h-0 flex-1 overflow-auto overscroll-contain bg-background px-lg pb-md" data-phone-scroller="" data-phone-looks={looks ? looks.rows.length : "loading"}>
      {!looks ? <p className="pt-md text-body text-muted-foreground">{t("mobile.loading")}</p> : null}
      <LookGroup id="unseen" title={t("mobile.look.unseen", { count: parts.unseen.length })} rows={parts.unseen} />
      <LookGroup id="seen" title={t("mobile.look.seen", { count: parts.seen.length })} rows={parts.seen} />
      {looks && looks.omitted > 0 ? (
        <p className="pt-md text-body text-muted-foreground" data-phone-looks-omitted={looks.omitted}>
          {t("mobile.look.omitted", { count: looks.omitted })}
        </p>
      ) : null}
    </div>
  );
}

function LookGroup({ id, title, rows }: { id: "unseen" | "seen"; title: string; rows: LookRow[] }) {
  if (rows.length === 0) return null;
  return (
    <section className="pt-lg" data-phone-look-group={id}>
      <h2 className="pb-xs text-body text-muted-foreground">{title}</h2>
      <ul className="divide-y divide-border border-b border-border">
        {rows.map((row) => (
          <li key={row.id}>
            <LookItem row={row} onPress={() => pressLook(row)} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** One View of a list; a press works with no connection too, on the copy this phone kept. */
export function LookItem({ row, onPress }: { row: LookRow; onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  const word = useKindWord()(row);
  return (
    <RowButton
      aria-label={lookLabel(t, row, word)}
      data-phone-look={row.id}
      data-phone-look-unseen={row.unseen ? "true" : "false"}
      className="min-h-(--size-touch-target) gap-md rounded-none px-none py-md hover:bg-transparent active:bg-accent"
      onClick={onPress}
    >
      <Tile row={row} />
      <span className="flex min-w-0 flex-1 flex-col gap-xxs">
        <span className={`line-clamp-2 break-all text-title font-medium ${row.unseen ? "text-foreground" : "text-subtle-foreground"}`}>{row.name}</span>
        <span className="flex min-w-0 gap-xs text-body text-muted-foreground">
          <span className="truncate">{word}</span>
          <span aria-hidden="true">·</span>
          <Elapsed since={row.at} className="shrink-0 font-mono" />
        </span>
      </span>
    </RowButton>
  );
}

/** The preview slot: the kind's icon, with the dot of a View not seen yet (B12). */
function Tile({ row }: { row: LookRow }) {
  const Icon = KIND_ICON[row.kind];
  return (
    <span aria-hidden="true" className="relative flex size-(--size-touch-target) shrink-0 items-center justify-center overflow-hidden rounded-md bg-card text-muted-foreground">
      <Icon className="size-(--size-icon-lg)" />
      {row.unseen ? <StatusMark mark="look" className="absolute left-xxs top-xxs" data-phone-look-dot="true" /> : null}
    </span>
  );
}

/**
 * The viewer's body for the View on screen (B14-B23, B26, B27); `refreshing` is a page's screen being taken again. `onRetry` is
 * what 다시 asks again, the View's own read when not given (a sent file's is its own, `openSentFile`); `onPage` is told which page of a
 * PDF is on screen.
 */
export function LookViewer({ row, content, refreshing, onRetry = retryLook, onPage }: { row: Pick<LookRow, "name" | "kind" | "url" | "public" | "outside">; content: LookContent; refreshing: boolean; onRetry?: () => void; onPage?: (page: PdfPage | null) => void }) {
  const { t } = useInterfaceTranslation();
  const word = useKindWord()(row);
  const away = usePhone(outOfReach);
  switch (content.state) {
    case "loading":
      return <Loading />;
    case "text":
      return <TextBody content={content} />;
    case "image":
      return <ImageBody name={row.name} content={content} />;
    case "changes":
      return <ChangesBody content={content} />;
    case "pdf":
      return (
        <Suspense fallback={<Loading />}>
          <PdfBody name={row.name} bytes={content.bytes} loading={<Loading />} failed={<PdfFailed />} onPage={onPage} />
        </Suspense>
      );
    case "web":
      return <WebBody name={row.name} content={content} />;
    case "shot":
      return <ShotBody name={row.name} content={content} refreshing={refreshing} />;
    case "html":
      return <HtmlBody name={row.name} content={content} />;
    case "page":
      // The address and the one sentence, with the refresh still there (B21): why, when the operator can act on it (no desktop
      // app open, the window on another computer, a page the app has not drawn); any other reason is the desktop's log.
      return (
        <div className="flex min-h-0 flex-1 flex-col bg-background px-lg py-md" data-phone-look-state="page">
          <PageAddress address={content.url || row.url || row.name} refreshing={refreshing} />
          <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-sm text-center">
            <GlobeIcon aria-hidden="true" className="size-(--size-icon-lg) text-muted-foreground" />
            <p role="status" className="text-title text-foreground">
              {t(content.reason ? PAGE_REASON[content.reason] : "mobile.look.pageUnavailable")}
            </p>
          </div>
        </div>
      );
    case "other":
      return (
        <Centered state="other">
          <p className="max-w-full break-all text-title font-medium text-foreground">{row.name}</p>
          <p className="text-body text-muted-foreground">{word}</p>
          <p className="text-body text-muted-foreground">{t("mobile.look.openOnMac")}</p>
        </Centered>
      );
    case "too_large":
      return (
        <Centered state="too_large">
          <p className="max-w-full break-all text-title font-medium text-foreground">{row.name}</p>
          <p className="text-body text-muted-foreground">{t(row.kind === "html" ? "mobile.look.htmlTooLarge" : row.kind === "image" ? "mobile.look.imageTooLarge" : "mobile.look.fileTooLarge")}</p>
        </Centered>
      );
    case "closed":
      return (
        <Centered state="closed">
          <p role="status" className="text-title text-foreground">
            {t("mobile.look.closed")}
          </p>
        </Centered>
      );
    case "device_unreachable":
      return (
        <Centered state="device_unreachable">
          <p role="status" className="text-title text-foreground">
            {t("mobile.look.deviceUnreachable")}
          </p>
        </Centered>
      );
    case "not_found":
    case "outside_roots":
    case "grant_expired":
    case "file_replaced":
    case "no_window":
    case "refused": {
      // Why it cannot be read, and no retry: reading it again would only fail again.
      const { Icon, title, reason } = FILE_REASON[content.state];
      // Updating the computer helps only an older Hide's refusal; this build's own has no line to add.
      const why = content.state === "refused" && !content.update ? null : reason;
      return (
        <Centered state={content.state}>
          <Icon aria-hidden="true" className="size-(--size-icon-lg) text-muted-foreground" />
          <p role="status" className="text-title text-foreground">
            {t(title)}
          </p>
          {why ? <p className="text-body text-muted-foreground">{t(why)}</p> : null}
        </Centered>
      );
    }
    case "budget_spent":
      return <BudgetSpent opensAt={content.opensAt} />;
    // A changed file's own answers, which its list draws and no View has.
    case "code":
    case "binary":
    case "list_changed":
    case "failed":
      // The one state with 다시: a read the lost connection cut off, or one the computer could not answer now (B23).
      return (
        <Centered state="failed">
          <p role="alert" className="text-title text-foreground">
            {t("mobile.look.failed")}
          </p>
          <Button variant="secondary" className="h-(--size-touch-target) px-lg text-title" data-phone-look-retry="true" disabled={away} onClick={onRetry}>
            {t("mobile.look.retry")}
          </Button>
        </Centered>
      );
  }
}

function Loading() {
  const { t } = useInterfaceTranslation();
  return (
    <Centered state="loading">
      <Loader2Icon aria-hidden="true" className="size-(--size-icon-lg) animate-spin text-muted-foreground" />
      <p role="status" className="text-body text-muted-foreground">
        {t("mobile.loading")}
      </p>
    </Centered>
  );
}

/** A PDF this phone's reader cannot draw: reading it again would bring the same bytes, so there is no 다시. */
function PdfFailed() {
  const { t } = useInterfaceTranslation();
  return (
    <Centered state="pdf_failed">
      <FileWarningIcon aria-hidden="true" className="size-(--size-icon-lg) text-muted-foreground" />
      <p role="status" className="text-title text-foreground">{t("mobile.look.pdfFailed")}</p>
      <p className="text-body text-muted-foreground">{t("mobile.look.openOnMac")}</p>
    </Centered>
  );
}

/** A page on the internet reached by paging to it: what it is and the press that opens it as a press on its row does. */
function WebBody({ name, content }: { name: string; content: Extract<LookContent, { state: "web" }> }) {
  const { t } = useInterfaceTranslation();
  return (
    <Centered state="web">
      <GlobeIcon aria-hidden="true" className="size-(--size-icon-lg) text-muted-foreground" />
      <p className="max-w-full wrap-anywhere text-title font-medium text-foreground">{name}</p>
      <p className="line-clamp-3 max-w-full break-all font-mono text-body text-muted-foreground" data-phone-look-address="true">{content.url}</p>
      <Button variant="secondary" className="mt-xs h-(--size-touch-target) px-lg text-title" data-phone-look-web="true" onClick={() => openPublic(content.viewId, content.url)}>
        {t("mobile.look.openWeb")}
      </Button>
    </Centered>
  );
}

/** The computer's share of the day for Views is spent (frame ⑦): when it opens again, in this phone's own clock, and that the conversation goes on. */
function BudgetSpent({ opensAt }: { opensAt: number | null }) {
  const { t } = useInterfaceTranslation();
  const when = useOpensAgain(opensAt);
  return (
    <Centered state="budget_spent">
      <FileIcon aria-hidden="true" className="size-(--size-icon-lg) text-muted-foreground" />
      <p role="status" className="break-keep text-title text-foreground">{t("mobile.look.budgetSpent")}</p>
      <p className="break-keep text-body text-muted-foreground">{[when, t("mobile.look.talkGoesOn")].filter(Boolean).join(" ")}</p>
    </Centered>
  );
}

/** When Views open again, as words: today or tomorrow at its time on this phone, else its date; null when the computer named no time. */
export function useOpensAgain(opensAt: number | null): string | null {
  const { t, i18n } = useInterfaceTranslation();
  if (opensAt === null) return null;
  const language = requireInterfaceLanguage(i18n.language);
  const time = formatDateTime(language, opensAt, { hour: "numeric", minute: "2-digit" });
  const day = (at: number) => new Date(at).toDateString();
  const tomorrow = new Date();
  tomorrow.setDate(tomorrow.getDate() + 1);
  if (day(opensAt) === day(Date.now())) return t("mobile.look.opensToday", { time });
  if (day(opensAt) === tomorrow.toDateString()) return t("mobile.look.opensTomorrow", { time });
  return t("mobile.look.opensOn", { time: formatDateTime(language, opensAt, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }) });
}

/** A page's address with the button that takes its screen again; the button waits for a connection and for the screen in flight (B20, B45). */
function PageAddress({ address, refreshing }: { address: string; refreshing: boolean }) {
  const { t } = useInterfaceTranslation();
  const away = usePhone(outOfReach);
  return (
    <div className="flex shrink-0 items-center gap-sm pb-sm">
      <span className="flex min-h-(--size-touch-target) min-w-0 flex-1 items-center rounded-md bg-secondary px-md" data-phone-look-address="true">
        <span className="break-all font-mono text-body text-subtle-foreground line-clamp-2">{address}</span>
      </span>
      <Button
        variant="secondary"
        size="icon"
        className="size-(--size-touch-target) shrink-0"
        aria-label={t("mobile.look.refresh")}
        aria-busy={refreshing}
        data-phone-look-refresh="true"
        disabled={away || refreshing}
        onClick={refreshLook}
      >
        {refreshing ? <Loader2Icon aria-hidden="true" className="size-(--size-icon) animate-spin" /> : <RefreshCwIcon aria-hidden="true" className="size-(--size-icon)" />}
      </Button>
    </div>
  );
}

/** A page's screen as the desktop app showed it, with who took it and how long ago under it (B20). */
function ShotBody({ name, content, refreshing }: { name: string; content: Extract<LookContent, { state: "shot" }>; refreshing: boolean }) {
  const { t } = useInterfaceTranslation();
  const devices = usePhone((s) => s.devices);
  const macName = usePhone((s) => s.macName);
  const elapsed = useElapsed(content.takenAt);
  return (
    <div className="flex min-h-0 flex-1 flex-col bg-background px-lg py-md" data-phone-look-state="shot">
      <PageAddress address={content.address} refreshing={refreshing} />
      <div className="min-h-0 overflow-auto overscroll-contain rounded-md border border-border bg-card">
        <img src={content.url} alt={name} draggable={false} className="block h-auto w-full select-none" data-phone-look-shot="true" />
      </div>
      <p className="shrink-0 pt-sm text-body text-muted-foreground" data-phone-look-taken={content.takenBy}>
        {t("mobile.look.shotTaken", { device: deviceNameOf(devices, content.takenBy, macName), elapsed: elapsed ?? "" })}
      </p>
    </div>
  );
}

/** The page the frame announces itself with, and the message that hands it its document. */
export const LOOK_FRAME_READY = "hide-look-ready";
export const LOOK_FRAME_DOCUMENT = "hide-look-document";

/**
 * An HTML file drawn as a page, in a frame of its own (look-frame.html): sandboxed without `allow-same-origin`, so its
 * scripts run in an origin of their own and reach none of this app's storage, credentials or connection, under the
 * frame's own content policy rather than this page's. The frame says it is ready, and only then is it handed the document.
 */
function HtmlBody({ name, content }: { name: string; content: Extract<LookContent, { state: "html" }> }) {
  const frame = useRef<HTMLIFrameElement>(null);
  // Each document is a new frame, so nothing of the last one stays; the same document read again keeps its frame (`sameContent`).
  const drawn = useRef({ document: content.document, frame: 0 });
  if (drawn.current.document !== content.document) drawn.current = { document: content.document, frame: drawn.current.frame + 1 };
  useEffect(() => {
    const hand = (event: MessageEvent) => {
      const target = frame.current?.contentWindow;
      if (!target || event.source !== target || event.data !== LOOK_FRAME_READY) return;
      // The frame's origin is opaque, so no narrower target than "*" can name it; the document is only ever sent to it.
      target.postMessage({ type: LOOK_FRAME_DOCUMENT, html: content.document }, "*");
    };
    window.addEventListener("message", hand);
    return () => window.removeEventListener("message", hand);
  }, [content]);
  return (
    <div className="flex min-h-0 flex-1 flex-col bg-background" data-phone-look-state="html">
      <iframe
        ref={frame}
        key={drawn.current.frame}
        src="look-frame.html"
        sandbox="allow-scripts"
        referrerPolicy="no-referrer"
        title={name}
        className="min-h-0 w-full flex-1 border-none bg-(--page-canvas)"
        data-phone-look-html="true"
      />
    </div>
  );
}

function Centered({ state, children }: { state: string; children: ReactNode }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-sm bg-background px-lg text-center" data-phone-look-state={state}>
      {children}
    </div>
  );
}

/** A Markdown document drawn, any other text in fixed-width letters wrapped to the phone's width; a cut one says so at its end (B16, B17). */
function TextBody({ content }: { content: Extract<LookContent, { state: "text" }> }) {
  const { t } = useInterfaceTranslation();
  const body = useMemo(() => (content.markdown ? renderMarkdown(content.text) : null), [content]);
  return (
    <div className="min-h-0 flex-1 overflow-auto overscroll-contain bg-background px-lg py-md" data-phone-look-state={content.markdown ? "markdown" : "text"}>
      {body ? (
        <div className="space-y-sm wrap-anywhere text-body leading-normal text-foreground">{body}</div>
      ) : (
        <pre className="m-none whitespace-pre-wrap wrap-anywhere font-mono text-body leading-normal text-foreground">{content.text}</pre>
      )}
      {content.truncated ? (
        <p className="pt-md text-body text-muted-foreground" data-phone-look-truncated="true">
          {t("mobile.look.truncated")}
        </p>
      ) : null}
    </div>
  );
}

/** An image to the phone's width, zoomed and moved with two fingers, its size and pixels under it (B18). */
function ImageBody({ name, content }: { name: string; content: Extract<LookContent, { state: "image" }> }) {
  const { t, i18n } = useInterfaceTranslation();
  const [pixels, setPixels] = useState<{ width: number; height: number } | null>(null);
  const frame = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ scale: 1, x: 0, y: 0 });
  const touches = useRef(new Map<number, { x: number; y: number }>());
  const size = formatBytes(requireInterfaceLanguage(i18n.language), content.size);

  const box = () => {
    const rect = frame.current?.getBoundingClientRect();
    return { width: rect?.width ?? 0, height: rect?.height ?? 0 };
  };
  const spread = () => {
    const [a, b] = [...touches.current.values()];
    return a && b ? Math.hypot(a.x - b.x, a.y - b.y) : 0;
  };
  const down = (event: PointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    touches.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
  };
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const before = touches.current.get(event.pointerId);
    if (!before) return;
    const was = spread();
    touches.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    const { width, height } = box();
    setView((current) => {
      const scale = touches.current.size === 2 && was > 0 ? zoomBy(current.scale, spread() / was) : current.scale;
      // One finger moves a zoomed image; two fingers move it by the first finger's step too.
      const x = clampOffset(current.x + (event.clientX - before.x), scale, width);
      const y = clampOffset(current.y + (event.clientY - before.y), scale, height);
      return scale === 1 ? { scale, x: 0, y: 0 } : { scale, x, y };
    });
  };
  const up = (event: PointerEvent<HTMLDivElement>) => {
    touches.current.delete(event.pointerId);
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col bg-background" data-phone-look-state="image">
      <div
        ref={frame}
        className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden px-lg"
        style={{ touchAction: "none" }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={up}
        onDoubleClick={() => setView((current) => (current.scale > 1 ? { scale: 1, x: 0, y: 0 } : { scale: 2.5, x: 0, y: 0 }))}
      >
        <img
          src={content.url}
          alt={name}
          draggable={false}
          className="max-h-full max-w-full rounded-md bg-card object-contain select-none"
          style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.scale})` }}
          data-phone-look-zoom={view.scale}
          onLoad={(event) => setPixels({ width: event.currentTarget.naturalWidth, height: event.currentTarget.naturalHeight })}
        />
      </div>
      <p className="flex shrink-0 justify-between gap-md px-lg py-sm text-body text-muted-foreground">
        <span className="font-mono" data-phone-look-info="true">
          {pixels ? t("mobile.look.imageInfo", { width: String(pixels.width), height: String(pixels.height), size }) : size}
        </span>
        <span>{t("mobile.look.zoomHint")}</span>
      </p>
    </div>
  );
}

/**
 * A file the operator sent, opened full screen from its chip in a conversation (mission-135 tray-phone): the same head and viewer as
 * a View, its back to the conversation; a picture is its picture, a document its text or Markdown, anything else its name and why.
 */
export function SentFileViewer() {
  const { t } = useInterfaceTranslation();
  const shown = usePhone((s) => s.sentLook);
  if (!shown) return null;
  const row = { name: shown.name, kind: shown.picture ? ("image" as const) : ("doc" as const) };
  return (
    <main className="fixed inset-0 z-50 flex flex-col bg-background" data-phone-sent-file={shown.stored}>
      <PageHead back={{ label: t("mobile.tab.conversation"), onClick: closeSentFile, tag: "sent" }} title={row.name} line={<ViewingFacts row={row} content={shown.content} page={null} />} data-phone-viewing={row.name} />
      <LookViewer row={row} content={shown.content} refreshing={false} onRetry={() => openSentFile(shown)} />
    </main>
  );
}

/**
 * The Views a list holds as the desktop's outputs, by id, name and whether they were looked at, so the tray over a conversation's
 * box lists them as the desktop's does (`outputTrayViews`); the phone holds no path, page or device of one. An agent's (`LookRow`)
 * and a Hide Bot thread's (`PhoneThreadMade`) alike.
 */
export function lookOutputs(rows: readonly { id: string; kind: LookKind | DeskOutputKind; name?: string; label?: string; unseen?: boolean; seen?: boolean }[]): DeskOutput[] {
  return rows.map((row) => ({
    id: row.id,
    kind: row.kind === "image" ? "image" : row.kind === "page" || row.kind === "html" ? "page" : "doc",
    label: row.name ?? row.label ?? "",
    thumb: null,
    seen: row.seen ?? !row.unseen,
    pr_state: null,
    device_id: null,
    checkout: null,
    path: null,
    url: null,
  }));
}
