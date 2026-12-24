// The window after an update and the update history (docs/UI_BEHAVIOR.md,
// What's new and Update history). The window opens once, on the first launch
// of a stable version whose release names main features, over the dimmed
// shell: a large drawing of the chosen feature (its own scene,
// `whats-new-scenes/`, else a practice card's move, `PracticePreview`), the features with their links out of the app
// (the phone apps' stores) where a feature has them, else a 체험하기 into the practice window
// where a chapter teaches one, else a 설정에서 보기 into the Settings page that holds it, the changes and fixes folded behind 더 보기,
// the history link and OK. The history lists every version the app knows up
// to the one in use, newest first. What decides and what is kept is
// `releases.ts` and the desktop host; this file draws it.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useShellStore } from "../store";
import { useInterfaceTranslation } from "../i18n/client";
import { formatDateTime } from "../i18n/format";
import { requireInterfaceLanguage, type InterfaceLanguage } from "../i18n/locale";
import { openPractice } from "../practice/channel";
import { CHAPTERS } from "../practice/chapters";
import type { PracticePreviewKind } from "../practice/chapter";
import { PracticePreview, PREVIEW_CSS } from "../practice/PracticePreview";
import { SCENES, type SceneName } from "./whats-new-scenes";
import { STAGE_SHAPE, useSceneTime } from "./whats-new-scenes/scene";
import { historyVersions, inLanguage, RELEASE_DRAWINGS, unseen, type ReleaseDrawing, whatsNewOffer, type Change, type Offer, type OfferHighlight, type RecordUpdate, type ReleaseEntry, type ReleaseLink, type WhatsNewRecord } from "../releases";
import { releaseNotesUrl } from "../updates";
import { chooseUpdateHistoryVersion, closeUpdateHistory, openUpdateHistory, saveWhatsNew, useUpdateHistory, useWhatsNewState } from "../whatsNew";
import type { Actions } from "../actions";
import { cn } from "../lib/utils";
import { settingsGroups, type SettingsTab } from "../settings";
import { useAskHotkey } from "../askHotkey";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from "./ui/dialog";
import { RowButton } from "./ui/row-button";

/** How long the window waits on a feature drawn by a practice move before it moves to the next, the move's own loop; a scene waits its own loop. */
const ADVANCE_MS = 6000;

// The release file's drawing names are exactly the scenes and the practice cards' moves.
type Drawn = PracticePreviewKind | SceneName;
type SameKinds = [Drawn] extends [ReleaseDrawing] ? ([ReleaseDrawing] extends [Drawn] ? true : false) : false;
const sameKinds: SameKinds = true;
void sameKinds;
const isDrawing = (name: string): name is ReleaseDrawing => (RELEASE_DRAWINGS as readonly string[]).includes(name);
const isScene = (name: string): name is SceneName => Object.hasOwn(SCENES, name);
const isMove = (name: string): name is PracticePreviewKind => isDrawing(name) && !isScene(name);
const advanceMs = (drawing: string) => (isScene(drawing) ? SCENES[drawing].loopMs : ADVANCE_MS);

function SceneDrawing({ name, playing }: { name: SceneName; playing: boolean }) {
  const scene = SCENES[name];
  const at = useSceneTime(scene, playing);
  return <scene.Draw at={at} />;
}

/** A highlight's drawing: its feature's scene, or the practice move it names; nothing for a name this app does not have. */
function Drawing({ drawing, playing }: { drawing: string; playing: boolean }) {
  if (isScene(drawing)) return <SceneDrawing name={drawing} playing={playing} />;
  return isMove(drawing) ? <PracticePreview kind={drawing} playing={playing} large /> : null;
}
const chapterKnown = (id: string | null): id is string => id !== null && CHAPTERS.some((chapter) => chapter.id === id);
/**
 * A Settings page a highlight names that this app has, Labs only where Settings lists it (`settingsGroups`); a feature
 * a chapter teaches offers 체험하기 instead.
 */
const settingsPage = (row: { chapter: string | null; settings: string | null }, labs: boolean): SettingsTab | null =>
  chapterKnown(row.chapter) || row.settings === null ? null : (settingsGroups(labs).flatMap((group) => group.tabs).find((tab) => tab === row.settings) ?? null);

/** A drawing or chapter the release names that this app does not have: shown without it, and noted for the log (B14). */
function noteMissing(highlight: { drawing: string; chapter: string | null }): void {
  if (isDrawing(highlight.drawing) && (highlight.chapter === null || chapterKnown(highlight.chapter))) return;
  const note = useShellStore.getState().noteDiagnostic;
  if (!isDrawing(highlight.drawing)) note(`whats_new: no drawing ${highlight.drawing}`);
  if (highlight.chapter !== null && !chapterKnown(highlight.chapter)) note(`whats_new: no practice chapter ${highlight.chapter}`);
}

function releaseDate(language: InterfaceLanguage, date: string): string {
  return formatDateTime(language, Date.parse(`${date}T00:00:00Z`), { year: "numeric", month: "short", day: "numeric", timeZone: "UTC" });
}

/** "2 changes · 3 fixes", leaving out a kind with none. */
function useChangeCount() {
  const { t } = useInterfaceTranslation();
  return (changes: readonly Change[]) => {
    const changed = changes.filter((row) => row.kind === "change").length;
    const fixed = changes.length - changed;
    return [changed ? t("whatsNew.changes", { count: changed }) : null, fixed ? t("whatsNew.fixes", { count: fixed }) : null].filter(Boolean).join(" · ");
  };
}

function ChangeList({ changes, language }: { changes: readonly Change[]; language: InterfaceLanguage }) {
  const { t } = useInterfaceTranslation();
  return (
    <ul className="flex flex-col gap-xs" data-whats-new-changes>
      {changes.map((row, at) => (
        <li key={at} className="grid grid-cols-[auto_1fr] items-start gap-sm text-caption text-subtle-foreground" data-change-kind={row.kind}>
          <Badge variant={row.kind === "fix" ? "outline" : "secondary"} className="justify-center">{t(`whatsNew.kind.${row.kind}`)}</Badge>
          <span className="min-w-0 break-keep">{inLanguage(row.text, language)}</span>
        </li>
      ))}
    </ul>
  );
}

/** A version's summary line (`releases.ts`, `summary`): one line of words above its changes and fixes, with its version when the window shows several. */
function Summary({ text, version, ...data }: { text: string; version: string | null } & Record<`data-${string}`, string>) {
  return (
    <p className="break-keep py-xxs text-caption font-medium text-foreground" {...data}>
      {text}
      {version ? <span className="ml-xs font-mono text-micro font-normal text-muted-foreground">{version}</span> : null}
    </p>
  );
}

/** Where a feature's words start in its row (its padding, its number, the gap), so its action under them lines up. */
const WORDS_INSET = "pl-[calc(var(--spacing-sm)*2+var(--size-icon))]";
const WORDS_INSET_MARGIN = "ml-[calc(var(--spacing-sm)*2+var(--size-icon))]";

/** A feature's links out of the app (`links`), each a button the system browser opens; the window stays open. */
function Links({ links, language, onLink, className, ...data }: { links: readonly ReleaseLink[]; language: InterfaceLanguage; onLink: (url: string) => void; className?: string } & Record<`data-${string}`, string>) {
  return (
    <span className={cn("flex shrink-0 flex-wrap gap-xs", className)} {...data}>
      {links.map((row) => (
        <Button key={row.url} variant="secondary" size="sm" onClick={() => onLink(row.url)} data-whats-new-link={row.url}>
          {inLanguage(row.label, language)}
        </Button>
      ))}
    </span>
  );
}

/**
 * The picture's frame: the stage's shape (760 by 620, `STAGE_SHAPE`), a scene
 * that fills it drawn at the app's real size and one drawn 2:1 centred on the
 * picture's ground. In the window it takes its full width where the screen
 * has room and shrinks with a smaller screen, and in a history card it takes
 * the card's width; either way the drawing is scaled with the frame, so every
 * moment shows whole.
 */
export function StageFrame({ name, fit, children }: { name: string; fit: "window" | "card"; children: ReactNode }) {
  const frame = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(1);
  useLayoutEffect(() => {
    const node = frame.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    const full = node.querySelector<HTMLElement>("[data-whats-new-stage-full]");
    const measure = () => {
      if (!full || full.offsetWidth === 0) return;
      const next = Math.min(1, node.clientWidth / full.offsetWidth);
      setScale((was) => (Math.abs(was - next) < 0.005 ? was : next));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  return (
    <div
      ref={frame}
      className={cn("relative shrink-0 overflow-hidden rounded-md border border-border bg-muted", STAGE_SHAPE, fit === "card" && "w-full")}
      // The window's picture: its full width, less where the screen is narrow or too short for it.
      style={fit === "window" ? { width: "min(var(--size-whats-new-stage-w), 62vw, calc((100dvh - var(--size-whats-new-chrome-h)) * 38 / 31))" } : undefined}
      data-whats-new-stage={name}
    >
      <div className="absolute top-0 left-0 flex w-(--size-whats-new-stage-w) items-center" style={{ zoom: scale }} data-whats-new-stage-full>
        <div className={cn("flex w-full items-center", STAGE_SHAPE)}><div className="w-full">{children}</div></div>
      </div>
    </div>
  );
}

function Stage({ drawing, playing }: { drawing: string; playing: boolean }) {
  return isDrawing(drawing) ? (
    <StageFrame name={drawing} fit="window">
      <Drawing drawing={drawing} playing={playing} />
    </StageFrame>
  ) : null;
}

/**
 * The window's words and actions for `offer`, from values a caller holds (the
 * gallery draws it this way). `auto` moves the drawing to the next feature
 * every loop until a feature is pressed.
 */
export function WhatsNewDialogBody({ offer, language, auto = true, open: openMore = false, onTry, onSettings, onLink, onHistory, onClose }: {
  offer: Offer;
  language: InterfaceLanguage;
  auto?: boolean;
  open?: boolean;
  onTry: (chapter: string) => void;
  onSettings: (tab: SettingsTab) => void;
  onLink: (url: string) => void;
  onHistory: () => void;
  onClose: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const count = useChangeCount();
  const labs = useAskHotkey() !== null;
  const [chosen, setChosen] = useState(0);
  const [advancing, setAdvancing] = useState(auto && offer.highlights.length > 1);
  const [more, setMore] = useState(openMore);
  const ok = useRef<HTMLButtonElement>(null);
  const titleId = useId();
  useEffect(() => {
    if (!advancing) return;
    const timer = window.setTimeout(() => setChosen((at) => (at + 1) % offer.highlights.length), advanceMs(offer.highlights[chosen]!.drawing));
    return () => window.clearTimeout(timer);
  }, [advancing, chosen, offer.highlights]);
  useEffect(() => {
    for (const row of offer.highlights) noteMissing(row);
  }, [offer.highlights]);
  const current = offer.highlights[chosen]!;
  const several = offer.from !== null;
  return (
    <DialogContent
      className="w-(--size-whats-new-dialog-w)"
      showCloseButton
      aria-labelledby={titleId}
      onOpenAutoFocus={(event) => { event.preventDefault(); ok.current?.focus(); }}
      data-whats-new={offer.to}
    >
      <div className="flex items-baseline gap-sm px-lg pt-lg pr-xxl">
        <DialogTitle id={titleId} className="text-subhead">{t("whatsNew.title")}</DialogTitle>
        <span className="font-mono text-caption text-muted-foreground" data-whats-new-range>{several ? `${offer.from} → ${offer.to}` : offer.to}</span>
      </div>
      <DialogDescription className="sr-only">{offer.highlights.map((row) => inLanguage(row.text, language).title).join(", ")}</DialogDescription>
      {/* The picture on the left; the features, the summary line and the count in a column beside it, which scrolls alone. */}
      <div className="flex min-h-0 flex-1 items-start gap-lg overflow-hidden px-lg pt-md">
        <style>{PREVIEW_CSS}</style>
        <Stage key={`${chosen}-${current.drawing}`} drawing={current.drawing} playing />
        {/* The column is as tall as the picture: its own content never makes the window taller. */}
        <div className="relative min-w-0 flex-1 self-stretch" data-whats-new-column>
        <div className="absolute inset-0 flex flex-col gap-sm overflow-auto">
        <ol className="flex flex-col gap-xxs" data-whats-new-features>
          {offer.highlights.map((row, at) => {
            const words = inLanguage(row.text, language);
            const tryable = chapterKnown(row.chapter);
            const page = settingsPage(row, labs);
            return (
              <li key={`${row.version}-${at}`} className={cn("flex flex-col rounded-md", at === chosen && "bg-accent")}>
                <RowButton
                  className="grid min-w-0 grid-cols-[auto_1fr] items-start gap-sm rounded-md px-sm py-xs"
                  aria-current={at === chosen ? "true" : undefined}
                  onClick={() => { setAdvancing(false); setChosen(at); }}
                  data-whats-new-feature={at}
                >
                  <span className={cn("mt-xxs flex size-(--size-icon) items-center justify-center rounded-full text-micro", at === chosen ? "bg-primary text-primary-foreground" : "bg-secondary text-subtle-foreground")}>{at + 1}</span>
                  <span className="flex min-w-0 flex-col">
                    <span className="text-body font-medium text-foreground">
                      {words.title}
                      {several ? <span className="ml-xs font-mono text-micro text-muted-foreground">{row.version}</span> : null}
                    </span>
                    <span className="break-keep text-caption text-muted-foreground">{words.line}</span>
                  </span>
                </RowButton>
                {/* Its action stands under its words, set in to them. */}
                {row.links.length ? (
                  <Links links={row.links} language={language} onLink={onLink} className={cn("pb-xs", WORDS_INSET)} data-whats-new-links={String(row.links.length)} />
                ) : tryable ? (
                  <Button variant="practice" size="sm" className={cn("mb-xs self-start", WORDS_INSET_MARGIN)} onClick={() => onTry(row.chapter!)} data-whats-new-try={row.chapter}>
                    {t("whatsNew.try")}
                  </Button>
                ) : page ? (
                  <Button variant="secondary" size="sm" className={cn("mb-xs self-start", WORDS_INSET_MARGIN)} onClick={() => onSettings(page)} data-whats-new-settings={page}>
                    {t("whatsNew.settings")}
                  </Button>
                ) : null}
              </li>
            );
          })}
        </ol>
        {offer.changes.length || offer.summaries.length ? (
          <div className="border-t border-border pt-xs" data-whats-new-more={more}>
            {offer.summaries.map((row) => (
              <Summary key={row.version} text={inLanguage(row.text, language)} version={several ? row.version : null} data-whats-new-summary={row.version} />
            ))}
            {offer.changes.length ? (
              <div className="flex items-center gap-sm py-xxs text-caption text-subtle-foreground">
                <span>{count(offer.changes)}</span>
                <Button variant="text" size="inline" className="ml-auto text-caption" aria-expanded={more} onClick={() => setMore((was) => !was)} data-whats-new-more-toggle>
                  {t(more ? "whatsNew.less" : "whatsNew.more")}
                </Button>
              </div>
            ) : null}
            {more ? <div className="pb-sm"><ChangeList changes={offer.changes} language={language} /></div> : null}
          </div>
        ) : null}
        </div>
        </div>
      </div>
      <DialogFooter className="justify-between pt-md">
        <Button variant="text-link" size="inline" className="text-caption" onClick={onHistory} data-whats-new-history>{t("whatsNew.history")}</Button>
        <Button ref={ok} onClick={onClose} data-whats-new-ok>{t("whatsNew.ok")}</Button>
      </DialogFooter>
    </DialogContent>
  );
}

type HistoryRow = ReleaseEntry & { isNew: boolean };

/**
 * The history's words and actions, from values a caller holds (the gallery
 * draws it this way): the versions newest first on the left, the chosen
 * one's features and its changes and fixes on the right.
 */
export function UpdateHistoryBody({ rows, appVersion, chosen, language, onChoose, onTry, onSettings, onLink }: {
  rows: readonly HistoryRow[];
  appVersion: string;
  chosen: string | null;
  language: InterfaceLanguage;
  onChoose: (version: string) => void;
  onTry: (chapter: string) => void;
  onSettings: (tab: SettingsTab) => void;
  onLink: (url: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const count = useChangeCount();
  const labs = useAskHotkey() !== null;
  const list = useRef<(HTMLButtonElement | null)[]>([]);
  const entry = rows.find((row) => row.version === chosen) ?? rows[0] ?? null;
  const at = entry ? rows.indexOf(entry) : -1;
  useEffect(() => {
    for (const row of entry?.highlights ?? []) noteMissing(row);
  }, [entry]);
  if (rows.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-md p-xl text-center" data-update-history-empty>
        <DialogTitle className="text-body font-normal">{t("whatsNew.empty")}</DialogTitle>
        <Button variant="text-link" size="inline" onClick={() => onLink("https://github.com/with-hide/hide/releases")}>{t("whatsNew.viewOnGithub")}</Button>
      </div>
    );
  }
  return (
    <div className="grid h-full min-h-0 grid-cols-[var(--size-settings-nav-w)_1fr]" data-update-history>
      <nav aria-label={t("whatsNew.versions")} className="flex min-h-0 flex-col gap-xxs overflow-auto border-r border-border bg-card p-sm">
        <DialogTitle className="px-xs pb-xs text-body">{t("whatsNew.history")}</DialogTitle>
        {rows.map((row, index) => {
          const major = row.highlights.length > 0;
          return (
            <RowButton
              key={row.version}
              ref={(node) => { list.current[index] = node; }}
              className={cn("grid grid-cols-[auto_1fr] items-start gap-sm rounded-md px-xs py-xs", index === at && "bg-accent")}
              aria-current={index === at ? "true" : undefined}
              onClick={() => onChoose(row.version)}
              onKeyDown={(event) => {
                const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
                if (!step) return;
                event.preventDefault();
                const next = rows[Math.max(0, Math.min(rows.length - 1, index + step))]!;
                onChoose(next.version);
                list.current[rows.indexOf(next)]?.focus();
              }}
              data-update-history-version={row.version}
              data-major={major}
            >
              <span className="mt-xxs flex size-sm items-center justify-center">
                <span className={cn("rounded-full", major ? "size-sm" : "size-xs", index === at ? "bg-primary" : "bg-muted-foreground")} />
              </span>
              <span className="flex min-w-0 flex-col">
                <span className="flex items-center gap-xs font-mono text-caption text-foreground">
                  {row.version}
                  {row.isNew ? <Badge variant="default" className="font-sans" data-update-history-new>{t("whatsNew.new")}</Badge> : null}
                </span>
                <span className="text-micro text-muted-foreground">
                  {releaseDate(language, row.date)} · {major ? t("whatsNew.features", { count: row.highlights.length }) : count(row.changes)}
                </span>
              </span>
            </RowButton>
          );
        })}
      </nav>
      {entry ? (
        <section className="flex min-h-0 flex-col gap-md overflow-auto p-lg" data-update-history-entry={entry.version}>
          <style>{PREVIEW_CSS}</style>
          <div className="flex items-baseline gap-sm pr-xl">
            <h3 className="font-mono text-title text-foreground">{entry.version}</h3>
            <span className="text-caption text-muted-foreground">
              {releaseDate(language, entry.date)}
              {entry.version === appVersion ? ` · ${t("whatsNew.current")}` : ""}
            </span>
          </div>
          {entry.highlights.length ? (
            <ul className="grid grid-cols-[repeat(auto-fill,minmax(var(--size-picker-popover),1fr))] gap-md">
              {entry.highlights.map((row, index) => {
                const words = inLanguage(row.text, language);
                const page = settingsPage(row, labs);
                return (
                  <li key={index} className="flex flex-col overflow-hidden rounded-lg border border-border" data-update-history-feature={index}>
                    {isDrawing(row.drawing) ? <StageFrame name={row.drawing} fit="card"><Drawing drawing={row.drawing} playing /></StageFrame> : null}
                    <div className="flex flex-1 flex-col gap-xxs p-sm">
                      <span className="text-body font-medium text-foreground">{words.title}</span>
                      <span className="flex-1 break-keep text-caption text-muted-foreground">{words.line}</span>
                      {row.links.length ? (
                        <Links links={row.links} language={language} onLink={onLink} className="mt-xs" data-update-history-links={String(row.links.length)} />
                      ) : chapterKnown(row.chapter) ? (
                        <Button variant="practice" size="sm" className="mt-xs self-start" onClick={() => onTry(row.chapter!)} data-update-history-try={row.chapter}>{t("whatsNew.try")}</Button>
                      ) : page ? (
                        <Button variant="secondary" size="sm" className="mt-xs self-start" onClick={() => onSettings(page)} data-update-history-settings={page}>{t("whatsNew.settings")}</Button>
                      ) : null}
                    </div>
                  </li>
                );
              })}
            </ul>
          ) : null}
          {entry.changes.length || entry.summary ? (
            <div className="flex flex-col gap-sm">
              <h4 className="text-caption text-muted-foreground">{t("whatsNew.listHead")}</h4>
              {entry.summary ? <Summary text={inLanguage(entry.summary, language)} version={null} data-update-history-summary={entry.version} /> : null}
              {entry.changes.length ? <ChangeList changes={entry.changes} language={language} /> : null}
            </div>
          ) : null}
          <Button variant="text-link" size="inline" className="self-start text-caption" onClick={() => onLink(releaseNotesUrl(entry.version))} data-update-history-github>{t("whatsNew.github")}</Button>
        </section>
      ) : null}
    </div>
  );
}

/** The history rows, each marked NEW until its version is opened. */
export function historyRows(entries: readonly ReleaseEntry[], record: WhatsNewRecord | null): HistoryRow[] {
  return entries.map((row) => ({ ...row, isNew: unseen(row.version, record) }));
}

/**
 * The window after an update and the history, connected to the host. The
 * decision is taken once per launch, when the host's state and the core's
 * snapshot are both in.
 */
export function WhatsNewHost({ actions }: { actions: Actions }) {
  const { i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const state = useWhatsNewState();
  const restIn = useShellStore((s) => s.rest !== null);
  const history = useUpdateHistory();
  const [offer, setOffer] = useState<{ offer: Offer; save: RecordUpdate } | null>(null);
  const decided = useRef(false);

  useEffect(() => {
    if (decided.current || !state || !restIn) return;
    const result = whatsNewOffer(state.feed, state.appVersion, state.record);
    if (result.kind === "none") return;
    decided.current = true;
    if (result.kind === "quiet") saveWhatsNew(result.save);
    else setOffer({ offer: result.offer, save: result.save });
  }, [state, restIn]);

  const close = () => {
    if (!offer) return;
    saveWhatsNew(offer.save);
    setOffer(null);
  };
  const tryChapter = (chapter: string) => {
    close();
    closeUpdateHistory();
    openPractice(chapter, true);
  };
  const showSettings = (tab: SettingsTab) => {
    close();
    closeUpdateHistory();
    actions.openSettings(tab);
  };

  const rows = useMemo(() => (state ? historyRows(historyVersions(state.feed, state.appVersion), state.record) : []), [state]);
  const chosen = history.version ?? rows.find((row) => row.version === state?.appVersion)?.version ?? rows[0]?.version ?? null;
  // Opening a version in the history is what takes its NEW mark away (B17).
  const shownVersion = rows.find((row) => row.version === chosen) ?? null;
  useEffect(() => {
    if (history.open && shownVersion && shownVersion.isNew) saveWhatsNew({ opened: shownVersion.version });
  }, [history.open, shownVersion]);

  return (
    <>
      <Dialog open={offer !== null} onOpenChange={(next) => { if (!next) close(); }}>
        {offer ? (
          <WhatsNewDialogBody
            offer={offer.offer}
            language={language}
            onTry={tryChapter}
            onSettings={showSettings}
            onLink={(url) => actions.openLink(url, true)}
            onHistory={() => { close(); openUpdateHistory(); }}
            onClose={close}
          />
        ) : null}
      </Dialog>
      <Dialog open={history.open} onOpenChange={(next) => { if (!next) closeUpdateHistory(); }}>
        {history.open && state ? (
          <DialogContent className="h-(--size-settings-sheet-h) w-(--size-settings-sheet-w) p-0" showCloseButton data-update-history-dialog>
            <DialogDescription className="sr-only">{state.appVersion}</DialogDescription>
            <UpdateHistoryBody
              rows={rows}
              appVersion={state.appVersion}
              chosen={chosen}
              language={language}
              onChoose={chooseUpdateHistoryVersion}
              onTry={tryChapter}
              onSettings={showSettings}
              onLink={(url) => actions.openLink(url, true)}
            />
          </DialogContent>
        ) : null}
      </Dialog>
    </>
  );
}

export type { HistoryRow, OfferHighlight };
