// The phone's hand-over of a pull request to an agent (PRD mobile-companion-ui
// B44, D-13, doop final board F10): the branch, the first instruction the
// desktop card would start with (`prDelegate.ts`, called and never copied),
// editable, and under it the start sheet's own row, who starts it and the
// round send (operator 2026-12-24), its choices on the same page. A hand-over made
// here starts the agent where the desktop would start it and leaves the
// desktop's screen and keyboard where they are. The prompt and the choice
// stay until an agent started, so a refusal or a lost connection never costs
// what was edited.

import { pullHost, pullWords } from "../codeHost";
import { GitBranchIcon } from "lucide-react";
import { useEffect } from "react";
import { Button } from "../components/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "../components/ui/sheet";
import { Textarea } from "../components/ui/textarea";
import { useInterfaceTranslation } from "../i18n/translator";
import { delegatePrompt } from "../prDelegate";
import { closeDelegate, editDelegate, fillDelegatePrompt, readFeedbackAgain, submitDelegate } from "./connection";
import { AgentPage, AgentRow } from "./AgentChoice";
import { ConnectionLine } from "./OfflineText";
import { prOf } from "./prModel";
import { noticeText } from "./protocol";
import { SheetPages } from "./SheetPages";
import { NO_CHOICE, delegateSelection, startFailure, startProblem } from "./start";
import { outOfReach, usePhone } from "./store";

export function PrDelegateSheet() {
  const { t } = useInterfaceTranslation();
  const sheet = usePhone((s) => s.prDelegate);
  const pr = usePhone((s) => (s.prDelegate ? prOf(s.prs?.items ?? null, s.prDelegate.key) : null));
  const feedback = usePhone((s) => s.prs?.feedback ?? null);
  const catalog = usePhone((s) => s.startCatalog);
  const away = usePhone(outOfReach);
  // The read this sheet asked for, not an older one the core still holds.
  const read = sheet && feedback && sheet.feedbackId === feedback.request_id ? feedback : null;
  const number = pr?.number ?? 0;
  const title = pr?.title ?? "";
  const branch = pr?.head_branch ?? "";
  const reference = pr?.reference ?? null;
  useEffect(() => {
    if (read?.phase !== "ready") return;
    fillDelegatePrompt(delegatePrompt({ number, reference, title, branch }, read, t));
  }, [read, number, reference, title, branch, t]);
  const open = sheet !== null && pr !== null;
  const choice = sheet?.choice ?? NO_CHOICE;
  const selection = delegateSelection(catalog, choice, pr?.project ?? "");
  const problem = startProblem(sheet?.prompt ?? "");
  const tooLong = problem === "too_long";
  const shown = tooLong ? startFailure("too_long") : (sheet?.error ?? null);
  const pending = sheet?.pending != null;
  const ready = !away && !pending && catalog !== null && problem === null;
  const reading = read === null ? sheet?.feedbackId !== null : read.phase === "reading";
  return (
    <Sheet open={open} onOpenChange={(next) => !next && closeDelegate()}>
      <SheetContent side="bottom" data-phone-pr-delegate-sheet={pr?.key} onOpenAutoFocus={(event) => event.preventDefault()}>
        <SheetPages<"agent">
          page={(_, back) => <AgentPage selection={selection} choice={choice} onChange={(next) => editDelegate({ choice: next })} onBack={back} name="pr-delegate" />}
          words={(turn) => (
            <div className="flex flex-col gap-md">
              <SheetHeader>
                <SheetTitle>{t("prWork.delegateTitle", pullWords({ number, reference }))}</SheetTitle>
                <SheetDescription className="line-clamp-2 break-words text-muted-foreground">{title}</SheetDescription>
              </SheetHeader>
              <ConnectionLine box />
              <p className="flex min-w-0 items-center gap-xs text-title text-foreground" aria-label={`${t("issue.worktreeBranch")}: ${branch}`} data-phone-pr-delegate-branch="true">
                <GitBranchIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
                <span className="min-w-0 truncate">{branch}</span>
              </p>
              {pr && !pr.checkout ? <p className="text-body text-muted-foreground" data-phone-pr-delegate-new-worktree="true">{t("prWork.newWorktree")}</p> : null}
              <Textarea
                bare
                value={sheet?.prompt ?? ""}
                onChange={(event) => editDelegate({ prompt: event.target.value })}
                rows={6}
                disabled={pending}
                placeholder={t("issue.firstPrompt")}
                aria-label={t("issue.firstPrompt")}
                autoCorrect="off"
                data-phone-pr-delegate-prompt="true"
                aria-invalid={tooLong || undefined}
                className="shrink-0 px-none py-xs text-headline"
              />
              {read?.phase === "failed" ? (
                <p role="status" className="flex flex-wrap items-center gap-sm text-body text-warning" data-phone-pr-delegate-read-failed="true">
                  <span className="min-w-0 break-keep">{t("githubReason.feedbackReadFailed")}</span>
                  <Button variant="secondary" size="sm" className="min-h-(--size-touch-target)" disabled={away} onClick={readFeedbackAgain}>{t("prWork.readAgain")}</Button>
                </p>
              ) : (
                <p className="text-body text-muted-foreground" data-phone-pr-delegate-read={reading ? "reading" : "ready"}>{t(reading ? "prWork.readingFeedback" : "prWork.feedbackPrefilled")}</p>
              )}
              <p className="text-body text-muted-foreground" data-phone-pr-delegate-stays="true">{t("mobile.prs.delegate.stays")}</p>
              {shown ? <p role="alert" className="text-body text-destructive" data-phone-pr-delegate-error="true">{noticeText(t, shown, { noun: t(pullHost({ number, reference }).noun) })}</p> : null}
              <AgentRow selection={selection} pending={pending} ready={ready} onOpen={() => turn("agent")} onSend={() => submitDelegate()} send={t("mobile.prs.delegate.submit")} name="pr-delegate" />
            </div>
          )}
        />
      </SheetContent>
    </Sheet>
  );
}
