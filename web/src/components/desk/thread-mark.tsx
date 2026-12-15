import type { HTMLAttributes } from "react";
import type { DeskThreadRow } from "../../snapshot";
import { StatusMark } from "../status-mark";

/**
 * A Hide Bot thread's one status mark, the core's (`row.mark`, dimmed by `row.mark_read`): every place that draws a
 * thread as one line draws it through this, so the same thread wears the same dot in its room's reply bar, the
 * sidebar's 읽을 것 line and the phone's (issue 3867). A stopped or cut reply not read yet is the white dot to
 * read, a finished one green (`thread_mark`, `hide-core/src/runtime/desk/threads.rs`).
 */
export function ThreadMark({ row, ...rest }: { row: Pick<DeskThreadRow, "mark" | "mark_read"> } & HTMLAttributes<HTMLSpanElement>) {
  return <StatusMark mark={row.mark} read={row.mark_read} {...rest} />;
}
