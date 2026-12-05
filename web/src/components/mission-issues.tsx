import { CircleDotIcon } from "lucide-react";
import { holdsCommandKey } from "../host";
import { useInterfaceTranslation } from "../i18n/client";
import type { MissionIssue } from "../snapshot";
import { Button } from "./ui/button";

// The issues a mission node works on (issue 3466), as their hosts'
// units named them (`MissionIssue`): a quiet line under a card's title, a row
// of its hover, and links in its panel's head. Nothing here spells a label or
// a page; another repository's issue is its repository's path and the label.

/** The issues a card shows before `+N`. */
export const CARD_ISSUES = 3;

/** An issue's whole name: the label alone for the project's own, after its repository's path for another's (`with-hide/ui#12`). */
export function issueName(issue: MissionIssue): string {
  return `${issue.repository ?? ""}${issue.label}`;
}

/** The last part of another repository's path, which the card shows before the label (`ui#12`). */
function shortRepository(path: string): string {
  return path.split("/").at(-1) ?? path;
}

/** An issue as a card or a phone step's line names it: the label, after the last part of another repository's path (`ui#12`). */
export function shortIssueName(issue: MissionIssue): string {
  return `${issue.repository ? shortRepository(issue.repository) : ""}${issue.label}`;
}

/**
 * A card's issue line, under its title: the issue mark, then up to
 * `CARD_ISSUES` labels and `+N` for the rest, one line that clips at its end;
 * another repository's issue shows its repository's last name in grey before
 * the label, and its whole name on hover. The card itself is one button, so
 * nothing here is pressed: the panel opens them.
 */
export function NodeIssueLine({ issues }: { issues: readonly MissionIssue[] }) {
  if (issues.length === 0) return null;
  const shown = issues.slice(0, CARD_ISSUES);
  const more = issues.length - shown.length;
  return (
    <span className="flex min-w-0 items-center gap-xxs text-caption" data-node-issues={issues.length}>
      <CircleDotIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
      <span className="flex min-w-0 items-center gap-x-sm overflow-hidden whitespace-nowrap">
        {shown.map((issue) => (
          <span key={issueName(issue)} className="shrink-0 tabular-nums" title={issue.repository ? issueName(issue) : undefined} data-node-issue={issueName(issue)}>
            {issue.repository ? <span className="text-muted-foreground">{shortRepository(issue.repository)}</span> : null}
            <span className="text-subtle-foreground">{issue.label}</span>
          </span>
        ))}
        {more > 0 ? <span className="shrink-0 text-muted-foreground" data-node-issues-more={more}>+{more}</span> : null}
      </span>
    </span>
  );
}

/**
 * A node's issues in its panel's head: the issue mark and each whole name, a
 * link that opens its page as a clicked page link does (`openClickedLink`:
 * Settings' link choice, the other way with ⌘ or Ctrl); an issue Hide has no
 * page for stays a name.
 */
export function NodeIssueLinks({ issues, onOpen }: { issues: readonly MissionIssue[]; onOpen: (url: string, modifier: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  if (issues.length === 0) return null;
  return (
    <span className="flex min-w-0 items-center gap-xxs" data-panel-issues={issues.length}>
      <CircleDotIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="flex min-w-0 flex-wrap items-center gap-x-sm">
        {issues.map((issue) => {
          const name = issueName(issue);
          const url = issue.url;
          return url ? (
            <Button
              key={name}
              variant="text-link"
              size="inline"
              className="tabular-nums"
              aria-label={t("mission.issues.open", { issue: name })}
              title={url}
              onClick={(event) => onOpen(url, holdsCommandKey(event))}
              data-panel-issue={name}
            >
              {name}
            </Button>
          ) : (
            <span key={name} className="shrink-0 tabular-nums text-subtle-foreground" data-panel-issue={name}>{name}</span>
          );
        })}
      </span>
    </span>
  );
}
