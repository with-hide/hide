// The changed lines of one file of a pull request (mission-186 E), slid in over the pull request's page: the file's name, its counts and its
// place among the changed files over its lines, drawn as a View's change draws them (`ChangedLines`), and the way to the next file in the
// head and under the last line. The lines are of the head commit the card shows (`prFileRead.ts`); a renamed, deleted or generated file
// says so over them, and one with no lines to show says why, with the way to the pull request's files on its host.

import { ChevronRightIcon } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { pullHost, pullLabel } from "../codeHost";
import { Button } from "../components/ui/button";
import { PRESS_DIM, PRESS_FADE } from "../components/ui/press";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { splitFiles } from "../prCardModel";
import { goBack, lookAgainPr } from "./connection";
import { PageHead } from "./layout";
import { ChangedLines, Counts } from "./LookChanges";
import { splitPath } from "./lookContent";
import { ConnectionLine } from "./OfflineText";
import { FileRow } from "./PrDetail";
import { answered, readPrFile } from "./prFileRead";
import { prOf } from "./prModel";
import type { PhonePr } from "./protocol";
import { openPrFile, outOfReach, usePhone, type PrFileRead } from "./store";

export function PrFilePage() {
  const pr = usePhone((s) => prOf(s.prs?.items ?? null, s.prOpen));
  const path = usePhone((s) => s.prFile);
  return pr && path !== null ? <Page pr={pr} path={path} /> : null;
}

function Page({ pr, path }: { pr: PhonePr; path: string }) {
  const { t } = useInterfaceTranslation();
  const connected = usePhone((s) => s.connected);
  const dim = usePhone(outOfReach);
  const last = usePhone((s) => s.prRead);
  const files = pr.card?.files ?? null;
  const head = pr.card?.head ?? null;
  const listed = files?.some((one) => one.path === path) ?? false;
  const { shown } = splitFiles(files);
  const at = shown.findIndex((one) => one.path === path);
  const next = at < 0 ? undefined : shown[at + 1];
  const read = last?.key === pr.key && last.path === path && last.head === head ? last : null;
  const ask = () => { if (head !== null && listed) readPrFile({ key: pr.key, head, path }); };
  // Asked as the file comes on view, as its pull request's head moves and as the computer is back, unless its answer stands.
  useEffect(() => {
    if (connected && !(read && answered(read))) ask();
  }, [connected, pr.key, head, path, listed]);
  // The card and the file are two reads of the host: the head may have moved only for one of them, so both are asked again.
  const lookAgain = () => { lookAgainPr(); ask(); };
  const unread = !pr.card?.reading && (files === null || head === null);
  const { name, folder } = splitPath(path);
  const change = read?.change ?? null;
  const facts = [
    change?.status === "added" ? t("mobile.look.newFile") : null,
    change?.status === "deleted" ? t("mobile.prFile.deleted") : null,
    change?.previous ? t("mobile.prFile.renamed", { path: change.previous }) : null,
    change?.generated ? t("mobile.prFile.generated") : null,
  ].filter((fact) => fact !== null);
  return (
    <main className="flex h-full flex-col" data-phone-pr-file-page={path} data-phone-pr-file-head={read?.head}>
      <PageHead
        back={{ label: pullLabel(pr), onClick: goBack, tag: "pr" }}
        title={name}
        line={at < 0 ? null : (
          <>
            <Counts added={shown[at]!.additions} removed={shown[at]!.deletions} />
            <span aria-hidden="true">·</span>
            <span className="sr-only">{t("mobile.look.place", { at: at + 1, total: shown.length })}</span>
            <span aria-hidden="true" data-phone-pr-file-place="true">{at + 1}/{shown.length}</span>
          </>
        )}
        action={next ? (
          <Button variant="ghost" size="icon" aria-label={t("mobile.prFile.next")} className="-mr-md size-(--size-touch-target) text-foreground" data-phone-pr-file-next="true" onClick={() => openPrFile(next.path)}>
            <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-lg)" />
          </Button>
        ) : undefined}
      />
      <ConnectionLine className="px-lg" />
      {/* Each file starts at its top. */}
      <div key={path} className={cn("min-h-0 flex-1 overflow-auto overscroll-contain bg-background", dim && "opacity-(--opacity-dimmed)")} data-phone-scroller="" aria-busy={dim}>
        {folder || facts.length > 0 ? (
          <div className="px-lg py-sm text-body text-muted-foreground">
            {folder ? <p className="font-mono break-all" data-phone-pr-file-folder="true">{folder}</p> : null}
            {facts.length > 0 ? <p className="break-words" data-phone-pr-file-facts={change?.status}>{facts.join(" · ")}</p> : null}
          </div>
        ) : null}
        {read?.moved ? <p role="status" className="px-lg pb-sm text-body text-warning" data-phone-pr-file-moved="true">{t("mobile.prFile.headMoved")}</p> : null}
        <Body pr={pr} read={read} gone={files !== null && !listed} failed={unread || (!connected && !read)} lookAgain={lookAgain} ask={unread ? lookAgain : ask} />
        {/* Under the lines once they are here, so it does not move from under a finger. */}
        {next && read && read.content.state !== "loading" ? (
          <section className="pt-lg pb-lg" data-phone-pr-file-after="true">
            <h2 className="px-lg pb-xs text-body text-muted-foreground">{t("mobile.prFile.next")}</h2>
            <div className="border-y border-border"><FileRow file={next} /></div>
          </section>
        ) : null}
      </div>
    </main>
  );
}

/** The file's lines, or the one line that says why there are none. */
function Body({ pr, read, gone, failed, lookAgain, ask }: { pr: PhonePr; read: PrFileRead | null; gone: boolean; failed: boolean; lookAgain: () => void; ask: () => void }) {
  const { t } = useInterfaceTranslation();
  const said = (words: string, tag: string, end?: ReactNode) => (
    <div className="flex flex-wrap items-center justify-between gap-x-md px-lg pb-md" data-phone-look-lines={tag}>
      <p role="status" className="min-w-0 text-body break-keep text-muted-foreground">{words}</p>
      {end}
    </div>
  );
  const files = pr.reference?.files_url || pr.url;
  const onHost = (
    <a href={files} target="_blank" rel="noopener noreferrer" className={cn("inline-flex min-h-(--size-touch-target) items-center text-body text-foreground underline", PRESS_FADE, PRESS_DIM)} data-phone-pr-file-host="true">
      {t("work.card.github", { host: pullHost(pr).name })}
    </a>
  );
  const content = read?.content;
  if (gone || content?.state === "not_found") return said(t("mobile.prFile.gone"), "gone");
  switch (content?.state) {
    case "head_moved":
      return said(t("mobile.prFile.headMoved"), "head_moved", <Button variant="secondary" size="sm" className="min-h-(--size-touch-target)" data-phone-pr-file-look-again="true" onClick={lookAgain}>{t("work.card.lookAgain")}</Button>);
    case "too_large":
      return said(t("mobile.prFile.tooLarge"), "too_large", onHost);
    case "binary":
      return said(t("mobile.prFile.binary"), "binary", onHost);
    case "code":
      if (content.lines.length > 0) break;
      // A host says of a renamed file only that it has no lines to send, not that its content is the same.
      return read?.change?.status === "added" || read?.change?.status === "deleted" ? said(t("mobile.prFile.empty"), "empty") : said(t("mobile.prFile.noLines"), "no_lines");
  }
  return <ChangedLines code={failed ? { state: "failed" } : content} rest={<span className="flex flex-wrap items-center gap-x-sm">{t("mobile.prFile.cut")}{onHost}</span>} retry={ask} />;
}
