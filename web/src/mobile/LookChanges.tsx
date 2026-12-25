// The changed files of a View and their lines (mission-177, frame ②): each file folds, the one the View was opened on open and brought
// into view, and an open file's lines are read when it opens (`openLookFile`), drawn by the desktop's reader of a diff (`patchLines`) in the desktop's diff colours, wrapped to
// the phone's width. A computer from before it sends no lines, so its list is names and counts alone (`looksCode`).

import { ChevronDownIcon, ChevronRightIcon, LaptopIcon, Loader2Icon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { openLookFile } from "./connection";
import { countState, diffRows, openedFile, splitPath, type DiffRow, type LookContent } from "./lookContent";
import { useOpensAgain } from "./Looks";
import type { LookFile } from "./protocol";
import { outOfReach, usePhone } from "./store";

type Changes = Extract<LookContent, { state: "changes" }>;

export function ChangesBody({ content }: { content: Changes }) {
  const { t } = useInterfaceTranslation();
  const sendsCode = usePhone((s) => s.looksCode);
  // Only a computer that said hello can be one from before the lines; one out of reach has said nothing yet.
  const connected = usePhone((s) => s.connected);
  // Of the list on screen, so one read again over a kept copy unfolds the file it says, not the copy's.
  const opened = openedFile(content);
  // What the reader folded or unfolded, by path, so a list read again keeps it wherever the file stands in the new one.
  const [pressed, setPressed] = useState<ReadonlyMap<string, boolean>>(new Map());
  const open = (path: string) => pressed.get(path) ?? path === opened?.file.path;
  const lines = opened ? content.code[opened.at]?.state : undefined;
  const { box, row } = useBroughtIntoView(content.list, opened !== null && !opened.file.binary && sendsCode && (lines === undefined || lines === "loading"));
  if (content.count === 0) {
    return (
      <div className="min-h-0 flex-1 bg-background px-lg py-md" data-phone-look-state="changes">
        <p role="status" className="py-xl text-center text-title text-muted-foreground" data-phone-look-empty="true">
          {t("mobile.look.noChanges")}
        </p>
      </div>
    );
  }
  const toggle = (path: string) => setPressed((now) => new Map(now).set(path, !open(path)));
  return (
    <div ref={box} className="min-h-0 flex-1 overflow-auto overscroll-contain [overflow-anchor:none] bg-background" data-phone-look-state="changes">
      <ul className="divide-y divide-border border-b border-border">
        {content.files.map((file, index) => {
          const code = content.code[index];
          const foldable = !file.binary && (sendsCode || code !== undefined);
          return (
            <li key={file.path} ref={file === opened?.file ? row : undefined} data-phone-look-file={file.path}>
              {foldable ? (
                <>
                  <h2>
                    <RowButton className="min-h-(--size-touch-target) items-start gap-sm rounded-none px-lg py-md hover:bg-transparent" aria-expanded={open(file.path)} data-phone-look-fold="true" onClick={() => toggle(file.path)}>
                      <span aria-hidden="true" className="flex h-lh shrink-0 items-center text-title text-muted-foreground">
                        {open(file.path) ? <ChevronDownIcon className="size-(--size-icon)" /> : <ChevronRightIcon className="size-(--size-icon)" />}
                      </span>
                      <FileName file={file} />
                    </RowButton>
                  </h2>
                  {open(file.path) ? <FileLines file={index} code={code} list={content.list} /> : null}
                </>
              ) : (
                <h2 className="flex min-h-(--size-touch-target) items-start gap-sm px-lg py-md"><FileName file={file} /></h2>
              )}
            </li>
          );
        })}
      </ul>
      {content.count > content.files.length ? (
        <p className="px-lg pt-sm pb-md text-body text-muted-foreground">{t("mobile.look.moreFiles", { count: content.count - content.files.length })}</p>
      ) : null}
      {!connected || sendsCode || Object.keys(content.code).length > 0 ? null : (
        <p className="m-lg flex items-start gap-sm rounded-md bg-card px-md py-md text-body leading-relaxed text-subtle-foreground" data-phone-look-code-on-mac="true">
          <LaptopIcon aria-hidden="true" className="mt-xxs size-(--size-icon) shrink-0" />
          <span className="min-w-0 break-keep">{t("mobile.look.codeOnMac")}</span>
        </p>
      )}
    </div>
  );
}

/**
 * The opened file's row at the top of the screen as its list comes, and again once its lines are in under it (`waits` ends): a row near
 * the end has no room under it to stand at the top before then. A list read again (`list`) places it anew, and a reader who scrolled
 * away from where it was placed is left there. The box holds no line of its own accord (`overflow-anchor`): as lines come in over the
 * one it held, the browser would scroll by itself, which reads here as the reader's scroll.
 */
function useBroughtIntoView(list: string, waits: boolean) {
  const box = useRef<HTMLDivElement>(null);
  const row = useRef<HTMLLIElement>(null);
  /** Where the row was last placed, and the list it needs no more placing in. */
  const placed = useRef<{ top: number; done: string | null }>({ top: 0, done: null });
  useLayoutEffect(() => {
    const element = box.current;
    if (!element || !row.current || placed.current.done === list) return;
    // A list shorter than the last one pulls the place up by itself, which is no reader's scroll.
    const left = Math.min(placed.current.top, element.scrollHeight - element.clientHeight);
    if (Math.abs(element.scrollTop - left) <= 1) {
      element.scrollTop += row.current.getBoundingClientRect().top - element.getBoundingClientRect().top;
      placed.current.top = element.scrollTop;
      if (waits) return;
    }
    placed.current.done = list;
  }, [list, waits]);
  return { box, row };
}

export function Counts({ added, removed }: { added: number; removed: number }) {
  return (
    <span className="font-mono whitespace-nowrap">
      <span className="text-diff-added">+{added}</span> <span className="text-diff-removed">−{removed}</span>
    </span>
  );
}

/** A changed file's name with its folder after it, wrapping under it where both do not fit, and its counts at the right. */
function FileName({ file }: { file: LookFile }) {
  const { t } = useInterfaceTranslation();
  const { name, folder } = splitPath(file.path);
  const created = file.status === "added" || file.status === "untracked";
  const counts = countState(file);
  return (
    <>
      <span className="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-xs">
        <span className="min-w-0 break-all text-title font-medium text-foreground">{name}</span>
        {folder ? <span className="min-w-0 break-all text-body text-muted-foreground">{folder}</span> : null}
        {created ? <span className="shrink-0 rounded-xs border border-success px-xs text-micro text-success">{t("mobile.look.newFile")}</span> : null}
      </span>
      {counts === "binary" ? <span className="shrink-0 text-body text-muted-foreground">{t("mobile.look.binary")}</span> : null}
      {counts === "counted" ? <span className="shrink-0 text-body"><Counts added={file.added ?? 0} removed={file.removed ?? 0} /></span> : null}
    </>
  );
}

/** The lines drawn at once; a longer file draws the next ones on a press, so a generated file never stalls the phone. */
export const LINES_AT_ONCE = 400;

/** An open file's lines, asked for as it opens and again when the list was read anew (`list`); or why there are none. */
function FileLines({ file, code, list }: { file: number; code: LookContent | undefined; list: string }) {
  const { t } = useInterfaceTranslation();
  const missing = code === undefined;
  useEffect(() => {
    if (missing) openLookFile(file);
  }, [missing, file, list]);
  return <ChangedLines code={code} rest={t("mobile.look.truncated")} retry={() => openLookFile(file)} />;
}

/** A changed file's lines, or why there are none, for a View's change and a pull request's file; `rest` stands under lines that were cut. */
export function ChangedLines({ code, rest, retry }: { code: LookContent | undefined; rest: ReactNode; retry: () => void }) {
  const { t } = useInterfaceTranslation();
  const away = usePhone(outOfReach);
  const again = useOpensAgain(code?.state === "budget_spent" ? code.opensAt : null);
  const note = (words: string, tag: string) => <p role="status" className="px-lg pb-md text-body break-keep text-muted-foreground" data-phone-look-lines={tag}>{words}</p>;
  switch (code?.state) {
    case "code":
      return <CodeLines code={code} rest={rest} />;
    case "binary":
      return note(t("mobile.look.binary"), "binary");
    case "budget_spent":
      return note([t("mobile.look.budgetSpent"), again].filter(Boolean).join(". "), "budget_spent");
    case "device_unreachable":
      return note(t("mobile.look.deviceUnreachable"), "device_unreachable");
    case undefined:
    case "loading":
    case "list_changed":
      return (
        <p role="status" className="flex items-center gap-sm px-lg pb-md text-body text-muted-foreground" data-phone-look-lines="loading">
          <Loader2Icon aria-hidden="true" className="size-(--size-icon) animate-spin" />
          {t("mobile.loading")}
        </p>
      );
    default:
      return (
        <div className="flex items-center justify-between gap-md px-lg pb-md" data-phone-look-lines="failed">
          <p role="alert" className="min-w-0 text-body text-muted-foreground">{t("mobile.look.failed")}</p>
          <Button variant="secondary" size="sm" className="min-h-(--size-touch-target) shrink-0" disabled={away} data-phone-look-lines-retry="true" onClick={retry}>{t("mobile.look.retry")}</Button>
        </div>
      );
  }
}

function CodeLines({ code, rest }: { code: Extract<LookContent, { state: "code" }>; rest: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const rows = useMemo(() => diffRows(code.lines), [code]);
  const [shown, setShown] = useState(LINES_AT_ONCE);
  // The number column is as wide as the file's longest number, so every line's words start at one place.
  const digits = useMemo(() => rows.reduce((most, row) => (row.kind === "line" ? Math.max(most, String(row.number).length) : most), 2), [rows]);
  const left = rows.length - shown;
  return (
    <div className="border-t border-border bg-card py-xs font-mono text-caption leading-relaxed" data-phone-look-lines="code">
      {rows.length === 0 ? <p className="px-lg py-xs font-sans text-muted-foreground">{t("mobile.look.noLines")}</p> : null}
      {rows.slice(0, shown).map((row, index) => <CodeLine key={index} row={row} digits={digits} />)}
      {left > 0 ? (
        <Button variant="text" className="min-h-(--size-touch-target) w-full px-lg text-body" data-phone-look-more-lines={left} onClick={() => setShown((now) => now + LINES_AT_ONCE)}>
          {t("mobile.look.moreLines", { count: left })}
        </Button>
      ) : code.cut ? <p className="px-lg py-xs font-sans text-muted-foreground" data-phone-look-truncated="true">{rest}</p> : null}
    </div>
  );
}

const BAND = { added: "bg-diff-added-fill", removed: "bg-diff-removed-fill", context: undefined } as const;
const SIGN = { added: "+", removed: "−", context: "" } as const;

function CodeLine({ row, digits }: { row: DiffRow; digits: number }) {
  const { t } = useInterfaceTranslation();
  const number = { width: `${digits}ch` };
  if (row.kind !== "line") {
    return (
      <p className="flex gap-sm px-lg text-muted-foreground" data-phone-look-gap={row.kind === "gap" ? row.count : undefined}>
        <span aria-hidden="true" className="shrink-0" style={number} />
        <span className="min-w-0 font-sans">{row.kind === "gap" ? t("mobile.look.unchanged", { count: row.count }) : t("mobile.look.noNewline")}</span>
      </p>
    );
  }
  return (
    <div className={cn("flex gap-sm px-lg", BAND[row.change])} data-phone-look-line={row.change}>
      <span className="shrink-0 text-right text-muted-foreground select-none" style={number}>{row.number}</span>
      <span aria-hidden="true" className="w-[1ch] shrink-0 select-none">{SIGN[row.change]}</span>
      {row.change === "context" ? null : <span className="sr-only">{t(row.change === "added" ? "mobile.look.lineAdded" : "mobile.look.lineRemoved")}</span>}
      <span className="min-w-0 flex-1 whitespace-pre-wrap wrap-anywhere text-foreground">{row.text}</span>
    </div>
  );
}
