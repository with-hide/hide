// Who wrote a post in a bot's room (PRD external-connections D-29, D-34, B11; PRD bot-automation B9): the operator as
// `나`, an automation under its name with the `자동화` chip and the repeat face, an outside connection under the name
// it had when it wrote, with the `외부 연결` chip and its letter face. A thread's row, its body and the phone all draw a
// post's writer through these, so the three never disagree; a connection's name stays the one the post kept after
// the connection is renamed or ended.

import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import type { DeskThreadOpener } from "../../snapshot";
import { AutomationFace, ConnectionFace, MyFace } from "../bot-mark";
import { cn } from "../../lib/utils";
import { Badge } from "../ui/badge";

/** A post's writer; none is the operator's (a post from a core before writers were kept). */
export type PostAuthor = DeskThreadOpener | null | undefined;

/** One key per writer, so two posts of the same writer in a row join one message and two writers never do. */
export function authorKey(author: PostAuthor): string {
  if (!author || author.kind === "operator") return "me";
  return `${author.kind}:${author.id}`;
}

/** The writer's face: a `message` face in a thread, a `tile` one on a phone row, a `row` one in a line of words. */
export function AuthorFace({ author, size = "message", className }: { author: PostAuthor; size?: "message" | "tile" | "row"; className?: string }) {
  if (author?.kind === "connection") return <ConnectionFace name={author.name} size={size} className={className} />;
  const fixed = size === "tile" ? "size-(--size-icon-button-standard)" : size === "row" ? "size-(--size-icon)" : null;
  if (author?.kind === "automation") return <AutomationFace className={cn(fixed, className)} />;
  return <MyFace className={cn(fixed, fixed && "text-micro", className)} />;
}

/** The writer's name as it heads a post: `나`, or an automation's or a connection's name with the chip that says which. */
export function AuthorName({ author, chip = true }: { author: PostAuthor; chip?: boolean }): ReactNode {
  const { t } = useInterfaceTranslation();
  if (!author || author.kind === "operator") return t("desk.list.me");
  return (
    <span className="inline-flex min-w-0 items-baseline gap-sm" data-post-author={author.kind}>
      <span className="min-w-0 truncate">{author.name}</span>
      {chip ? <Badge variant="outline" className="shrink-0 font-normal" data-post-author-chip={author.kind}>{t(author.kind === "connection" ? "desk.list.connection" : "desk.list.automation")}</Badge> : null}
    </span>
  );
}

/** The writer's name in words alone, for a label or a line (`답함 · Hermes`); the operator's is `나`. */
export function authorWords(author: PostAuthor, me: string): string {
  return !author || author.kind === "operator" ? me : author.name;
}

/** A phone row's writer, which the Mac sends by name alone (`automation`, `connection`); neither is the operator's. */
export function namedAuthor(row: { automation?: string; connection?: string }): PostAuthor {
  if (row.automation !== undefined) return { kind: "automation", id: row.automation, name: row.automation, day: "" };
  if (row.connection !== undefined) return { kind: "connection", id: row.connection, name: row.connection };
  return null;
}
