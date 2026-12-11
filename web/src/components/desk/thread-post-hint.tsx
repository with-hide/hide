// A Hide Bot thread's title with its first post on hover (PRD bot-thread-analysis D-06, B2; Doop IU3tK-WzHi frame
// "최종 ① 스레드 화면"): Hide AI names the thread, and the post it was named from stays one hover away.

import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { Hint } from "../ui/tooltip";

/**
 * What the hover draws: `처음 보낸 글` in the muted grey over the post's words, their lines kept; `lead`, what a thread at
 * work does now (`생각 중`, `세션 2개 작업 중`), stands over them, since its row draws no line that says it.
 */
export function ThreadPostWords({ post, lead = null }: { post: string; lead?: string | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex flex-col gap-xxs text-left" data-thread-post-hint="true">
      {lead ? <span data-thread-post-lead="true">{lead}</span> : null}
      <span className="text-muted-foreground">{t("deskBots.row.firstPost")}</span>
      <span className="line-clamp-6 whitespace-pre-line break-keep">{post}</span>
    </span>
  );
}

/**
 * A thread title's hint: its first post (`threadPost`) when the row holds one, else `label` as the hint had it.
 * `label` stays the control's name; `reveals` as `Hint` takes it, for a trigger whose own words are the title.
 */
export function ThreadPostHint({ post, label, lead = null, reveals = false, children }: { post: string | null; label: string; lead?: string | null; reveals?: boolean; children: ReactNode }) {
  return (
    <Hint label={label} reveals={reveals} content={post ? <ThreadPostWords post={post} lead={lead} /> : undefined}>
      {children}
    </Hint>
  );
}
