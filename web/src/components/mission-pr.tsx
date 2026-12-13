import { GitPullRequestIcon } from "lucide-react";
import type { HTMLAttributes } from "react";
import type { ChangeRequestRef, PrState } from "../snapshot";
import { pullLabel } from "../codeHost";
import { cn } from "../lib/utils";
import { PrMark } from "./pr-mark";

// A mission's pull request wherever its page names one (PRD mission-tool
// B18): the one PR mark, its state's icon and colour, never a bare `#n`. A
// pull request whose state Hide never read (a mission recorded before it
// kept one, an outside pull request) keeps the pull request's icon in the
// muted colour, so no state is made up for it. A mission that works in
// several repositories names the pull request's repository before its number
// (`be-a #12`, `repo`, PRD mission-multi-repo D-18), since two repositories
// may each have a `#12`; `nodeRepoName` says when.

export function MissionPrMark({ number, reference, host, state, repo = null, stale = false, className, ...rest }: { number: number; reference?: ChangeRequestRef | null; host?: string; state: PrState | null | undefined; repo?: string | null; stale?: boolean } & HTMLAttributes<HTMLSpanElement>) {
  const label = [repo, pullLabel({ number, reference }, host)].filter(Boolean).join(" ");
  if (state) return <PrMark state={state} label={label} stale={stale} className={className} {...rest} />;
  return (
    <span data-pr-mark="unread" className={cn("inline-flex shrink-0 items-center gap-xxs font-mono text-caption", className)} {...rest}>
      <GitPullRequestIcon aria-hidden="true" className="size-(--size-pr-icon) shrink-0 text-muted-foreground" />
      <span className="text-subtle-foreground">{label}</span>
    </span>
  );
}
