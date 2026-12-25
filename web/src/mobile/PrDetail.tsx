// One pull request's page on the phone (PRD mobile-companion-ui B39-B45, D-12,
// D-13, doop final board F10): the page's one-line head (`PageHead`: back,
// the number, `branch → base`, the link out), then the title and state, the agent that
// holds it, the checks, the review, the changed files with their +/- lines, a
// link to the pull request's page on its host, and the two buttons: `머지`, which asks once and goes out on
// the head the page showed, and `에이전트에게 맡기기`, which opens the hand-over
// sheet. Why Merge is off, what a confirmation holds and which method it uses
// are the desktop card's own rules (`prCardModel.ts`, through `prModel.ts`);
// this draws them. A button the host does not offer is not drawn. The "머지 순서" line of the board is left out on purpose
// (D-12): there is no merge order on the phone.

import { pullHost, pullLabel, pullWords } from "../codeHost";
import type { ReactNode } from "react";
import { ChevronRightIcon, ExternalLinkIcon, Loader2Icon } from "lucide-react";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { PRESS_DIM, PRESS_FADE } from "../components/ui/press";
import { RowButton } from "../components/ui/row-button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "../components/ui/sheet";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { checkSummary, splitFiles } from "../prCardModel";
import { PR_LOOK } from "../prMark";
import { approvalCount, prReview } from "../prReview";
import { agentProductName } from "../agentAdapters";
import { askMerge, cancelMerge, confirmMerge, goBack, lookAgainPr, openDelegate, openDetail } from "./connection";
import { PageHead, SectionHead } from "./layout";
import { ConnectionLine } from "./OfflineText";
import { PrDelegateSheet } from "./PrDelegateSheet";
import { prActions, prGroupOf, prHostOf, prOf, settled } from "./prModel";
import { noticeText, type AgentKey, type PhonePr, type PhonePrProject } from "./protocol";
import { agentOf, openPrFile, outOfReach, usePhone } from "./store";

export function PrDetail() {
  const pr = usePhone((s) => prOf(s.prs?.items ?? null, s.prOpen));
  // A pull request that left the list while its page was open is gone with it; the store closes the page on the next frame.
  if (!pr) return null;
  return <Page pr={pr} />;
}

function Page({ pr }: { pr: PhonePr }) {
  const { t } = useInterfaceTranslation();
  const projects = usePhone((s) => s.prs?.projects ?? []);
  const dim = usePhone(outOfReach);
  const project = projects.find((candidate) => candidate.id === pr.project) ?? null;
  const base = pr.base_branch ?? "";
  return (
    <main className="flex h-full flex-col" data-phone-pr-page={pr.key} data-phone-pr-head={pr.card?.head ?? undefined}>
      <PageHead
        back={{ label: t("mobile.prs.title"), onClick: goBack, tag: "prs" }}
        title={<span data-phone-pr-number="true">{pullLabel(pr)}</span>}
        line={
          <span className="min-w-0 font-mono wrap-anywhere" data-phone-pr-branch="true">
            {pr.head_branch ?? ""}
            {base ? <> <span aria-hidden="true">→</span> {base}</> : null}
          </span>
        }
        action={
          <a
            href={pr.url}
            target="_blank"
            rel="noopener noreferrer"
            aria-label={t("work.card.github", pullWords(pr))}
            data-phone-pr-github="true"
            className={cn("-mr-md inline-flex size-(--size-touch-target) items-center justify-center text-foreground", PRESS_FADE, PRESS_DIM)}
          >
            <ExternalLinkIcon aria-hidden="true" className="size-(--size-icon-lg)" />
          </a>
        }
      />
      <ConnectionLine className="px-lg" />
      <div className={cn("min-h-0 flex-1 overflow-auto overscroll-contain px-lg pb-lg", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        <h2 className="pt-lg break-keep text-headline font-semibold text-foreground" data-phone-pr-title="true">{pr.title}</h2>
        <StatePill pr={pr} />
        {project && (project.device_label || projects.length > 1) ? (
          <p className="mt-xs text-body text-muted-foreground">{project.device_label ? `${project.device_label} · ${project.label}` : project.label}</p>
        ) : null}
        <Agents pr={pr} />
        {/* The checks, the review and the changed files read as one table of ruled rows across the page (Doop 18). */}
        <div className="-mx-lg mt-lg border-t border-border" data-phone-pr-table="true">
          <Checks pr={pr} />
          <Review pr={pr} />
          <Files pr={pr} />
        </div>
      </div>
      <Buttons pr={pr} projects={projects} reachable={!dim} />
      <MergeSheet />
      <PrDelegateSheet />
    </main>
  );
}

/** The pull request's state under its title, in words alone (Doop 18): what it can do now for an open one (the phone's group), its own word once settled. */
function StatePill({ pr }: { pr: PhonePr }) {
  const { t } = useInterfaceTranslation();
  const open = !settled(pr);
  const group = open ? prGroupOf(pr.reason.kind) : null;
  const { tone } = PR_LOOK[pr.state];
  return (
    <span className={cn("mt-md inline-flex rounded-md bg-secondary px-sm py-xxs text-caption font-semibold", tone)} data-phone-pr-pill={pr.state}>
      {group ? t(`mobile.prs.group.${group}`) : t(PR_LOOK[pr.state].word)}
    </span>
  );
}

/** One ruled row of the page's table: its name at the left, its value at the right (Doop 18). */
function TableRow({ name, value, mark, className }: { name: ReactNode; value: ReactNode; mark?: Record<string, string | number>; className?: string }) {
  return (
    <div className={cn("flex min-h-(--size-touch-target) items-center justify-between gap-md border-b border-border px-lg py-sm text-body", className)} {...mark}>
      <span className="min-w-0 break-keep text-muted-foreground">{name}</span>
      <span className="min-w-0 break-keep text-right">{value}</span>
    </div>
  );
}

/** The agent that holds the pull request, opening to its detail (B39). */
function Agents({ pr }: { pr: PhonePr }) {
  const { t } = useInterfaceTranslation();
  const groups = usePhone((s) => s.groups);
  const folded = usePhone((s) => s.folded);
  const rows = pr.agents.flatMap((key) => {
    const agent = agentOf(groups, key, folded);
    return agent ? [agent] : [];
  });
  if (rows.length === 0) return null;
  return (
    <section className="pt-lg" data-phone-pr-agents={rows.length}>
      <SectionHead title={t("mobile.prs.agents")} count={null} />
      <ul className="divide-y divide-border border-b border-border">
        {rows.map((agent) => (
          <li key={`${agent.device_id}|${agent.pane_id}`}>
            <AgentLine agentKey={{ device_id: agent.device_id, pane_id: agent.pane_id }} mark={agent.mark} title={agent.title} kind={agent.agent_kind} read={agent.read === true} />
          </li>
        ))}
      </ul>
    </section>
  );
}

function AgentLine({ agentKey, mark, title, kind, read }: { agentKey: AgentKey; mark: Parameters<typeof StatusMark>[0]["mark"]; title: string; kind: string; read: boolean }) {
  return (
    <RowButton
      aria-label={`${title}, ${agentProductName(kind)}`}
      data-phone-pr-agent={`${agentKey.device_id}|${agentKey.pane_id}`}
      className="min-h-(--size-touch-target) gap-sm rounded-none px-none py-md hover:bg-transparent"
      onClick={() => openDetail(agentKey)}
    >
      {read ? <StatusMark mark="turn" read /> : <StatusMark mark={mark} />}
      <span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{title}</span>
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
    </RowButton>
  );
}

/** The checks: the summary the desktop card says, and each failed one by name (B39). */
function Checks({ pr }: { pr: PhonePr }) {
  const { t } = useInterfaceTranslation();
  if (settled(pr)) return null;
  const summary = checkSummary(pr);
  const failed = pr.work?.failed_checks ?? [];
  return (
    <section data-phone-pr-checks={pr.checks ?? "unknown"}>
      <TableRow name={t("mobile.prs.checks")} value={<span className="text-foreground">{t(summary.key, summary.values)}</span>} />
      {failed.length > 0 ? (
        <ul>
          {failed.map((check, index) => (
            <li key={`${check.name ?? ""}:${index}`} className="flex min-h-(--size-touch-target) items-center border-b border-border px-lg py-sm text-body text-pr-failed" data-phone-pr-failed-check={check.name ?? ""}>
              <span className="min-w-0 break-all">{check.name ?? t("githubReason.unnamedCheck")}</span>
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}

/**
 * The review in one row (B39, Doop 18): the approvals out of what the base requires when GitHub said so, then the reviewers on
 * the same line, `승인 1/1 · reviewer`. A reviewer's state follows the name unless the count already says it, an approval.
 */
function Review({ pr }: { pr: PhonePr }) {
  const { t } = useInterfaceTranslation();
  const review = prReview(pr);
  if (!review) return null;
  const count = approvalCount(review);
  const parts: ReactNode[] = [];
  if (count) parts.push(<span key="count" className={count.approved ? "text-pr-mergeable" : "text-pr-pending"}>{t("work.review.count", count)}</span>);
  for (const reviewer of review.reviewers) {
    const name = reviewer.team ? t("work.review.team", { name: reviewer.login }) : reviewer.login;
    const state = count && reviewer.state === "approved" ? null : t(`work.review.state.${reviewer.state}`);
    parts.push(
      <span key={`${reviewer.team}:${reviewer.login}`} className="text-subtle-foreground" data-phone-pr-reviewer={reviewer.login} data-phone-pr-reviewer-state={reviewer.state}>
        {state ? `${name} ${state}` : name}
      </span>,
    );
  }
  if (review.more > 0) parts.push(<span key="more" className="text-subtle-foreground">{t("work.review.more", { count: review.more })}</span>);
  if (review.reviewers.length === 0 && review.nobodyAsked) parts.push(<span key="nobody" className="text-subtle-foreground">{t("work.review.nobodyAsked")}</span>);
  return (
    <TableRow
      name={t("work.review.title")}
      mark={{ "data-phone-pr-review": review.decision ?? "none" }}
      value={parts.flatMap((part, index) => (index === 0 ? [part] : [<span key={`dot${index}`} aria-hidden="true" className="text-subtle-foreground"> · </span>, part]))}
    />
  );
}

/** The changed files with their +/- lines, generated ones folded into a line; what the card read in part says so (B39). */
function Files({ pr }: { pr: PhonePr }) {
  const { t } = useInterfaceTranslation();
  const card = pr.card;
  if (!card) return null;
  if (card.files === null) {
    return card.reading || card.failed.includes("files") ? (
      <section data-phone-pr-files="pending">
        <TableRow name={t("work.card.changedFiles")} value={<span className="text-subtle-foreground">{t(card.reading ? "work.card.part.pending" : "work.card.part.failed")}</span>} />
      </section>
    ) : null;
  }
  const { shown, generated } = splitFiles(card.files);
  // The total of +/- is told only when every file is here; a card cut at its cap says how many are left.
  const complete = card.files.length === card.files_total;
  const additions = card.files.reduce((sum, file) => sum + file.additions, 0);
  const deletions = card.files.reduce((sum, file) => sum + file.deletions, 0);
  return (
    <section data-phone-pr-files={card.files_total}>
      <TableRow name={t("work.card.filesCount", { count: card.files_total })} value={complete ? <Lines additions={additions} deletions={deletions} /> : null} />
      <ul>
        {shown.map((file) => (
          <li key={file.path} className="border-b border-border" data-phone-pr-file={file.path}>
            <FileRow file={file} />
          </li>
        ))}
      </ul>
      {generated > 0 ? <p className="px-lg pt-sm text-body text-subtle-foreground">{t("work.card.generated", { count: generated })}</p> : null}
      {!complete ? <p className="px-lg pt-sm text-body text-subtle-foreground" data-phone-pr-files-more="true">{t("work.card.filesMore", { total: card.files_total, shown: card.files.length, host: pullHost(pr).name })}</p> : null}
    </section>
  );
}

/** One changed file: a press that opens its lines, or its name and counts alone from a computer that sends none (`prFiles`). */
export function FileRow({ file }: { file: ReturnType<typeof splitFiles>["shown"][number] }) {
  const opens = usePhone((s) => s.prFiles);
  const row = "min-h-(--size-touch-target) items-center justify-between gap-md px-lg py-sm text-body";
  const said = (
    <>
      <span className="min-w-0 break-all font-mono text-foreground">{file.path}</span>
      <Lines additions={file.additions} deletions={file.deletions} />
    </>
  );
  if (!opens) return <div className={cn("flex", row)}>{said}</div>;
  return <RowButton className={cn(row, "rounded-none hover:bg-transparent")} data-phone-pr-file-open={file.path} onClick={() => openPrFile(file.path)}>{said}</RowButton>;
}

export function Lines({ additions, deletions }: { additions: number; deletions: number }) {
  return (
    <span className="inline-flex shrink-0 gap-sm font-mono text-body" data-phone-pr-lines={`+${additions} -${deletions}`}>
      <span className="text-pr-mergeable">+{additions}</span>
      <span className="text-pr-failed">−{deletions}</span>
    </span>
  );
}

/**
 * Merge and hand-over (B40-B44): Merge is off with its reason beside it while
 * the desktop card would not allow it, and while the phone cannot reach the
 * Mac; what the last merge did stands under the buttons.
 */
function Buttons({ pr, projects, reachable }: { pr: PhonePr; projects: readonly PhonePrProject[]; reachable: boolean }) {
  const { t } = useInterfaceTranslation();
  const pending = usePhone((s) => s.prPending?.key === pr.key);
  const notice = usePhone((s) => (s.prNotice?.key === pr.key ? s.prNotice.notice : null));
  const delegated = usePhone((s) => s.prDelegated === pr.key);
  const view = prActions(pr, prHostOf(pr, projects));
  if (!view.open || (!view.mergeShown && !view.handover)) return null;
  const why = view.why;
  const canAsk = reachable && view.head !== null && !view.working && !view.repeats && !pending;
  const showWhy = why !== null && !(why.key === "ci" && pr.work?.check_counts);
  return (
    <footer className="phone-safe-bottom shrink-0 border-t border-border bg-background px-lg pt-sm">
      <div className="flex flex-col gap-sm">
        {showWhy ? (
          <p className="text-body text-muted-foreground" data-phone-pr-merge-why={why.key}>{t(`work.card.why.${why.key}`, { count: why.count, base: why.base, host: pullHost(pr).name })}</p>
        ) : null}
        <WriteLine pr={pr} reachable={reachable} />
        {notice ? <p role="alert" className="text-body text-warning" data-phone-pr-notice="true">{noticeText(t, notice, { noun: t(pullHost(pr).noun) })}</p> : null}
        {delegated ? <p role="status" className="text-body text-pr-mergeable" data-phone-pr-delegated="true">{t("mobile.prs.delegated")}</p> : null}
        <div className="flex gap-sm">
          {view.mergeShown ? (
            <Button
              disabled={!canAsk || why !== null}
              onClick={askMerge}
              className="h-(--size-touch-target) flex-1 rounded-lg text-title font-semibold"
              data-phone-pr-merge={view.queue ? "queue" : "merge"}
            >
              {pending || view.working ? <Loader2Icon aria-hidden="true" className="size-(--size-icon-lg) animate-spin" /> : null}
              {view.queue ? t("work.card.mergeQueue") : t("work.card.merge")}
            </Button>
          ) : null}
          {view.handover ? (
            <Button
              variant="secondary"
              disabled={!reachable}
              onClick={() => openDelegate(pr.key)}
              className="h-(--size-touch-target) flex-1 rounded-lg text-title"
              data-phone-pr-delegate="true"
            >
              {t("work.card.assign")}
            </Button>
          ) : null}
        </div>
      </div>
    </footer>
  );
}

/** What the last merge did, in one line under the reason, as the desktop card says it (B42, B43). */
function WriteLine({ pr, reachable }: { pr: PhonePr; reachable: boolean }) {
  const { t } = useInterfaceTranslation();
  const write = pr.card?.write ?? null;
  if (!write) return null;
  if (write.phase === "working") return <p role="status" className="text-body text-muted-foreground" data-phone-pr-write="working">{t("work.card.writing")}</p>;
  if (write.phase === "done") {
    const queued = write.action === "merge" && write.method === null && pr.card?.merge?.queue === true;
    return <p role="status" className="text-body text-pr-mergeable" data-phone-pr-write="done">{t(queued ? "mobile.prs.queued" : write.action === "merge" ? "work.card.written.merge" : "work.card.written.update")}</p>;
  }
  const reason = write.reason ?? "failed";
  return (
    <p role="alert" className="flex flex-wrap items-center gap-sm text-body text-warning" data-phone-pr-write="failed" data-phone-pr-write-reason={reason}>
      <span className="min-w-0 break-keep">{t(`work.card.fail.${reason}`, { base: pr.base_branch ?? "", host: pullHost(pr).name })}</span>
      <Button size="sm" variant="secondary" className="min-h-(--size-touch-target)" disabled={!reachable || pr.card?.reading === true} onClick={lookAgainPr} data-phone-pr-look-again="true">
        {t("work.card.lookAgain")}
      </Button>
    </p>
  );
}

/**
 * The one confirmation (B41): which pull request, into which branch, by which
 * method and for which head; nothing in it is preselected and neither button
 * has the keyboard, so nothing goes out on a stray key.
 */
function MergeSheet() {
  const { t } = useInterfaceTranslation();
  const confirm = usePhone((s) => s.prConfirm);
  const pr = usePhone((s) => (s.prConfirm ? prOf(s.prs?.items ?? null, s.prConfirm.key) : null));
  const away = usePhone(outOfReach);
  const open = confirm !== null && pr !== null;
  const base = pr?.base_branch ?? "";
  const words = pullWords(pr ?? { number: 0 });
  // A host that merges by its own settings' method takes none from Hide: the sheet names none.
  const named = confirm && !confirm.queue && confirm.method && pr?.card?.merge?.host_sets_method !== true ? confirm.method : null;
  const detail = confirm ? [named ? t(`work.card.method.${named}`) : null, confirm.head.slice(0, 7)].filter(Boolean).join(" · ") : "";
  return (
    <Sheet open={open} onOpenChange={(next) => !next && cancelMerge()}>
      <SheetContent
        side="bottom"
        className="gap-md"
        data-phone-pr-confirm={confirm?.queue ? "queue" : "merge"}
        onOpenAutoFocus={(event) => event.preventDefault()}
      >
        <SheetHeader>
          <SheetTitle className="break-keep">{t(confirm?.queue ? "mobile.prs.confirm.queue" : "mobile.prs.confirm.merge", { ...words, base })}</SheetTitle>
        </SheetHeader>
        <SheetDescription className="font-mono text-body text-muted-foreground">{detail}</SheetDescription>
        <div className="flex flex-col gap-sm">
          <Button disabled={away} onClick={confirmMerge} className="h-(--size-touch-target) w-full rounded-lg text-title font-semibold" data-phone-pr-confirm-yes="true">
            {t(confirm?.queue ? "work.card.confirm.doQueue" : "work.card.confirm.doMerge", words)}
          </Button>
          <Button variant="secondary" onClick={cancelMerge} className="h-(--size-touch-target) w-full rounded-lg text-title" data-phone-pr-confirm-no="true">
            {t("common.cancel")}
          </Button>
        </div>
      </SheetContent>
    </Sheet>
  );
}
