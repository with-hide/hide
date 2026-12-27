// The phone's PR tab (PRD mobile-companion-ui B28, B37, B38, B45, D-12, doop
// final board F9): the open pull requests of the registered projects in the
// four groups of `prModel.ts`, each row with its state mark, number, title and
// the one line the desktop list says for it (the core's reason and the
// approvals). While GitHub cannot be read the last list stays, dimmed, under
// one line; while the Mac cannot be reached it stays under the connection
// line. What the groups, the line and the reading are is `prModel.ts` and the
// desktop's own rules; this draws them.

import { pullLabel, pullWords } from "../codeHost";
import { ListMotion, motionKey } from "../components/list-motion";
import { RowButton } from "../components/ui/row-button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { PR_LOOK } from "../prMark";
import { ReasonLine } from "../prReason";
import { ApprovalCount } from "../PrReviewers";
import { approvalCount, prReview } from "../prReview";
import { ConnectionLine, ListConnectionLine } from "./OfflineText";
import { DeviceTag } from "./parts";
import { openCount, groupPrs, prsReading, prsStatusLines, type PrEntry, type PrGroup } from "./prModel";
import { blockedLines } from "../prWork";
import { openPrPage } from "./connection";
import { TabBar } from "./TabBar";
import { useKeptTop } from "./keptTop";
import { ScreenHead, SectionHead } from "./layout";
import { outOfReach, usePhone } from "./store";

export function PrsScreen() {
  const { t } = useInterfaceTranslation();
  const prs = usePhone((s) => s.prs);
  // The last list stays, dimmed, under the line (B45).
  const offline = usePhone(outOfReach);
  const groups = prs ? groupPrs(prs.items, prs.projects) : [];
  const reading = prs ? prsReading(prs.projects, Date.now()) : null;
  const count = openCount(groups);
  const blocked = reading?.state === "blocked" ? reading.category : null;
  // Each refused or failed host, in its own words (B38).
  const statusLines = reading ? prsStatusLines(reading, t) : [];
  // A failed read keeps the last list; the line says it is read again (B38).
  const stale = reading?.state === "stale";
  const dim = offline || stale;
  const screen = useKeptTop(`prs:${usePhone((s) => s.room) ?? ""}`, { whole: prs !== null });
  return (
    <main ref={screen} className="flex min-h-full flex-col" data-phone-list="prs" data-phone-prs="true">
      <ScreenHead title={t("mobile.prs.title")} />
      {statusLines.length === 0 ? <ListConnectionLine /> : offline ? <ConnectionLine /> : (
        <p role="status" className="px-xl py-sm text-body text-subtle-foreground" data-phone-prs-state={stale ? "stale" : "hosts"}>{statusLines.join(" · ")}</p>
      )}
      <div className={cn("flex-1", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {blocked ? (
          <p className="px-xl py-lg text-body text-muted-foreground" data-phone-prs-state="blocked" data-phone-prs-gh={blocked}>{reading?.state === "blocked" ? blockedLines(reading, t).join(" · ") : null}</p>
        ) : prs === null || (count === 0 && reading?.state === "reading") ? (
          <p role="status" className="px-xl py-lg text-body text-muted-foreground" data-phone-prs-state="reading">{t("work.reading")}</p>
        ) : count === 0 ? (
          <p className="px-xl py-xxl text-center text-title text-muted-foreground" data-phone-prs-state="empty">{t("mobile.prs.empty")}</p>
        ) : (
          <ListMotion root={screen}>{groups.map(({ group, entries }) => <Group key={group} group={group} entries={entries} showProject={prs.projects.length > 1} />)}</ListMotion>
        )}
        {prs && prs.omitted > 0 ? (
          <p className="px-xl py-md text-body text-muted-foreground" data-phone-prs-omitted={prs.omitted}>{t("mobile.prs.omitted", { count: prs.omitted })}</p>
        ) : null}
      </div>
      <TabBar active="prs" />
    </main>
  );
}

/**
 * One group (B37): its name and count, then its rows in the order the core listed them, set apart by spacing alone (Doop 17).
 * The group the operator can merge now leads in the warning colour, as 내 차례 leads the agent list; the rest are muted.
 */
function Group({ group, entries, showProject }: { group: PrGroup; entries: PrEntry[]; showProject: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <section className="px-xl pt-lg" aria-label={`${t(`mobile.prs.group.${group}`)} ${entries.length}`} data-phone-pr-group={group} data-phone-pr-group-count={entries.length}>
      <SectionHead title={t(`mobile.prs.group.${group}`)} count={entries.length} warning={group === "ready"} data-motion-key={motionKey("head", group)} />
      <ul>
        {entries.map((entry) => (
          <li key={entry.pr.key} data-motion-key={motionKey("pr", entry.pr.key)}>
            <Row entry={entry} showProject={showProject} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** A pull request's row: its mark, its number and title on two lines at most, then the core's reason and the approvals; a project away from the Mac names its device (B37). */
function Row({ entry, showProject }: { entry: PrEntry; showProject: boolean }) {
  const { t } = useInterfaceTranslation();
  const { pr, project } = entry;
  const { icon: Icon, tone } = PR_LOOK[pr.state];
  const review = prReview(pr);
  return (
    <RowButton
      aria-label={t("work.row.open", { ...pullWords(pr), title: pr.title })}
      data-phone-pr={pr.key}
      data-phone-pr-reason={pr.reason.kind}
      className="min-h-(--size-touch-target) flex-col items-stretch gap-xs rounded-none px-none py-md hover:bg-transparent"
      onClick={() => openPrPage(pr.key)}
    >
      <span className="flex w-full min-w-0 items-start gap-sm text-title">
        <span className="flex h-lh shrink-0 items-center"><Icon aria-hidden="true" className={cn("size-(--size-pr-icon)", tone)} /></span>
        <span className="line-clamp-2 min-w-0 flex-1 break-words font-medium text-foreground" data-phone-pr-title=""><span className="font-mono text-body font-normal text-subtle-foreground">{pullLabel(pr)}</span> {pr.title}</span>
      </span>
      <span className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs pl-[calc(var(--size-pr-icon)+var(--spacing-sm))] text-body">
        <ReasonLine
          reason={pr.reason}
          group={pr.group}
          approvals={review && approvalCount(review) ? <ApprovalCount review={review} /> : null}
          className="whitespace-normal break-keep text-body"
          data-phone-pr-line="true"
        />
        {showProject ? <span className="min-w-0 truncate text-muted-foreground">{project.label}</span> : null}
        {project.device_label ? <DeviceTag label={project.device_label} /> : null}
      </span>
    </RowButton>
  );
}
