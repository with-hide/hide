// Reads the changed lines of the pull request's file on view (`PrFilePage.tsx`), over the phone link's one transfer (`stills.ts`): the
// computer asks the pull request's host for that file alone, at the head commit the card shows. A head that moved has the card read
// again, whose new head has the file read again by the page.

import { BytesUnsent } from "../fileBytes";
import { lookAgainPr } from "./connection";
import { readPhonePrFile } from "./stills";
import { usePhone, type PrFileRead } from "./store";

/** What a read answered of the file itself, or an answer still on its way: it stands. Any other is asked again as the file comes on view. */
const STANDS: ReadonlySet<PrFileRead["content"]["state"]> = new Set(["loading", "code", "binary", "too_large", "not_found"]);
export const answered = (read: PrFileRead): boolean => STANDS.has(read.content.state);

export function readPrFile({ key, head, path }: Pick<PrFileRead, "key" | "head" | "path">): void {
  const before = usePhone.getState().prRead;
  const read: PrFileRead = { key, head, path, moved: before?.key === key && before.path === path && (before.head !== head || before.moved), content: { state: "loading" }, change: null };
  usePhone.setState({ prRead: read });
  const settle = (answer: Pick<PrFileRead, "content" | "change">): boolean => {
    // Only the read still on view takes its answer.
    if (usePhone.getState().prRead !== read) return false;
    usePhone.setState({ prRead: { ...read, ...answer } });
    return true;
  };
  readPhonePrFile({ pr: key, head, file: path }).then(
    (answer) => {
      if (settle(answer) && answer.content.state === "head_moved" && usePhone.getState().prOpen === key) lookAgainPr();
    },
    (error: unknown) => {
      if (!(error instanceof BytesUnsent)) throw error;
      settle({ content: { state: "failed" }, change: null });
    },
  );
}
