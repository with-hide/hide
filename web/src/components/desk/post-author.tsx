// Who wrote a post in a bot's room (PRD external-connections D-29, D-34, B11; PRD bot-automation B9): the operator as
// `나` with a muted source for a local program, an automation under its name with `자동화` beside it and its bot's face wearing
// the repeat mark (contract B16), a bot that passed words on from its conversation under its name with `대화에서 전함`, an
// outside connection under the name it had when it wrote, with the `외부 연결` chip and its letter face. A thread's row, its body and the phone all draw a
// post's writer through these, so the three never disagree; a connection's name stays the one the post kept after
// the connection is renamed or ended.

import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import type { DeskThreadOpener } from "../../snapshot";
import { AutomationBotFace, AutomationFace, BotFace, ConnectionFace, MyFace, type DeskBotFaceOf } from "../bot-mark";
import { cn } from "../../lib/utils";
import { Badge } from "../ui/badge";

/** A post's writer; none is the operator's (a post from a core before writers were kept). */
export type PostAuthor = DeskThreadOpener | null | undefined;

/** Whether the post is the operator's own, which a bot's conversation draws as a bubble at the right (`ThreadMessage` `mine`). */
export function authorMine(author: PostAuthor): boolean {
  return !author || author.kind === "operator";
}

/**
 * The name over a post: the writer's, and over the operator's own bubble (`mine`) none, unless it came through another
 * program, whose caption says so (`나 · Muse에서`).
 */
export function postName(author: PostAuthor, mine: boolean): ReactNode {
  return mine && !(author?.kind === "operator" && author.from) ? null : <AuthorName author={author} />;
}

/** One key per writer, so two posts of the same writer in a row join one message and two writers never do. */
export function authorKey(author: PostAuthor): string {
  if (!author || author.kind === "operator") return author?.from ? `me:${author.from}` : "me";
  return `${author.kind}:${author.id}`;
}

/**
 * The writer's face: a `message` face in a thread, a `tile` one on a phone row, a `row` one in a line of words. `bot` is the
 * bot whose conversation it stands in, whose face an automation's post wears with the repeat mark; without it the post
 * wears the repeat mark alone.
 */
export function AuthorFace({ author, size = "message", bot = null, agent = null, className }: { author: PostAuthor; size?: "message" | "tile" | "row"; bot?: DeskBotFaceOf | null; /** The agent a bot's own message wears. */ agent?: string | null; className?: string }) {
  if (author?.kind === "connection") return <ConnectionFace name={author.name} size={size} className={className} />;
  const fixed = size === "tile" ? "size-(--size-icon-button-standard)" : size === "row" ? "size-(--size-icon)" : null;
  if (author?.kind === "bot" && bot) return <BotFace bot={bot} size="message" agent={agent} className={className} />;
  if (author?.kind === "automation" && bot && size === "message") return <AutomationBotFace bot={bot} className={className} />;
  if (author?.kind === "automation") return <AutomationFace className={cn(fixed, className)} />;
  return <MyFace className={cn(fixed, fixed && "text-micro", className)} />;
}

/** The writer's name as it heads a post: `나`, or an automation's, a connection's or a bot's name with the words that say which. */
export function AuthorName({ author, chip = true }: { author: PostAuthor; chip?: boolean }): ReactNode {
  const { t } = useInterfaceTranslation();
  if (!author || author.kind === "operator") {
    if (!author?.from) return t("desk.list.me");
    return (
      <span className="inline-flex min-w-0 max-w-full items-baseline" data-post-author="operator">
        <span className="shrink-0">{t("desk.list.me")}</span>
        <span className="min-w-0 truncate whitespace-pre font-normal text-muted-foreground" title={author.from}>{` · ${t("desk.list.from", { name: author.from })}`}</span>
      </span>
    );
  }
  return (
    <span className="inline-flex min-w-0 items-baseline gap-sm" data-post-author={author.kind}>
      <span className="min-w-0 truncate">{author.name}</span>
      {!chip ? null : author.kind === "connection"
        ? <Badge variant="outline" className="shrink-0 font-normal" data-post-author-chip="connection">{t("desk.list.connection")}</Badge>
        : <span className="shrink-0 text-caption font-normal text-muted-foreground" data-post-author-chip={author.kind}>{t(author.kind === "bot" ? "desk.talk.told" : "desk.list.automation")}</span>}
    </span>
  );
}
