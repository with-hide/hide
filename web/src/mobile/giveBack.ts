// Words the computer did not take go back to the box they were written in (mission-186, A3): the one way for an agent's reply bar and a
// bot's box, whichever screen is open by then. `connection.ts` and `botThreads.ts` say when.

import { keyTag, sameKey, type AgentKey } from "./protocol";
import { agentPlace, sentBox, type SentMessage } from "./sentWords";
import { joinedDraft, patch, setBotDraft, setReplyDraft, takesLines, usePhone, type ReplyDraft } from "./store";
import { dropFilesOf, moveFiles, REPLY_BAR, reuploadFiles, sentFilesTaken } from "./uploads";

/**
 * Takes the messages of `place` the computer has not taken out of its conversation and puts them in their box, in their order and
 * before what was written there since, with their files and with `code`, why they came back, which stays with the words; null where
 * nothing refused them. One the computer shows already was taken, and spoken words are talk mode's to say again: neither comes back.
 */
export function giveBack(place: string, code: string | null): SentMessage[] {
  const { sent } = usePhone.getState();
  const left = sent.filter((one) => one.place === place && one.state !== "taken");
  const back = left.filter((one) => !one.shown && !one.spoken);
  for (const one of left) if (!back.includes(one)) sentFilesTaken(sentBox(one.id));
  patch({ sent: sent.filter((one) => !left.includes(one)) });
  const to = back[0]?.to;
  if (!to) return back;
  const box = to.kind === "agent" ? toAgent(to.key, back, code) : toBot(place, back, code);
  for (const one of back) moveFiles(sentBox(one.id), box);
  // The computer no longer holds a file the words named: every file of theirs goes up again.
  if (code === "attachment_lost") reuploadFiles(box);
  return back;
}

/** Where the files that came back for agent `key` stand: on its reply bar, and until that opens in a box of its own (`openBar`). */
function toAgent(key: AgentKey, back: readonly SentMessage[], code: string | null): string {
  const state = usePhone.getState();
  const open = sameKey(state.detail?.key ?? null, key);
  const since: ReplyDraft | undefined = state.replyDrafts[keyTag(key)];
  const drafts = [...back.flatMap((one) => (one.to.kind === "agent" ? [one.to.draft] : [])), ...(since ? [since] : [])];
  // The strip over the reply says of words left in the terminal itself, where it stands.
  const unsent = code === "terminal_holds" && open && state.detail?.leftover ? null : code;
  // A computer of one-line replies takes no new line.
  setReplyDraft(key, { text: drafts.map((one) => one.text).filter(Boolean).join(takesLines(state) ? "\n" : " "), question: drafts.find((one) => one.question)?.question, unsent: unsent ?? undefined });
  // The reply written longest ago made room for this one: its files go with it.
  const written = new Set(Object.keys(usePhone.getState().replyDrafts));
  for (const tag of Object.keys(state.replyDrafts)) if (!written.has(tag)) dropFilesOf(`agent:${tag}`);
  return open ? REPLY_BAR : agentPlace(key);
}

function toBot(box: string, back: readonly SentMessage[], code: string | null): string {
  const drafts = back.map((one) => (one.to.kind === "bot" ? { ...one.to.draft, text: one.to.draft?.text ?? one.text } : undefined));
  setBotDraft(box, { ...joinedDraft(drafts.reduce(joinedDraft, undefined), usePhone.getState().botDrafts[box]), unsent: code ?? undefined });
  return box;
}

/** Agent `key`'s detail opened: the files that came back while it was closed stand on its bar. */
export function openBar(key: AgentKey): void {
  moveFiles(agentPlace(key), REPLY_BAR);
}
