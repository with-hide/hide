// Words the computer did not take go back to the box they were written in (mission-186, A3): the one way for an agent's reply bar and a
// bot's box, whichever screen is open by then. `connection.ts` and `botThreads.ts` say when.

import { keyTag, listedAgents, sameKey, type AgentKey } from "./protocol";
import { agentPlace, sentBox, type SentMessage } from "./sentWords";
import { joinedDraft, patch, setBotDraft, setReplyDraft, takesLines, usePhone, type ReplyDraft } from "./store";
import { dropFilesOf, moveFiles, removeFile, REPLY_BAR, reuploadFiles, sentFilesTaken, type ComposerFile } from "./uploads";

/** The messages on their way and those waiting behind them, which come back when one is not taken; those that wait for the link or the person stand. */
const ON_ITS_WAY = (one: SentMessage): boolean => one.state === "waiting" || one.state === "going";

/**
 * Takes the messages of `place` that `which` picks, none of them taken by the computer, out of its conversation and puts them in their
 * box, in their order and before what was written there since, with their files and with `code`, why they came back, which stays with
 * the words; null where nothing refused them. One the computer shows already was taken, and spoken words are talk mode's to say again:
 * neither comes back.
 */
export function giveBack(place: string, code: string | null, which: (one: SentMessage) => boolean = ON_ITS_WAY): SentMessage[] {
  const { sent } = usePhone.getState();
  const left = sent.filter((one) => one.place === place && one.state !== "taken" && which(one));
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
  return open ? REPLY_BAR : agentPlace(key);
}

function toBot(box: string, back: readonly SentMessage[], code: string | null): string {
  const drafts = back.map((one) => (one.to.kind === "bot" ? { ...one.to.draft, text: one.to.draft?.text ?? one.text } : undefined));
  setBotDraft(box, { ...joinedDraft(drafts.reduce(joinedDraft, undefined), usePhone.getState().botDrafts[box]), unsent: code ?? undefined });
  return box;
}

/** Whether the reason words came back still stands with what their box holds: files that went up again once the computer lost them are in, ones that were gone are there again, and a box emptied of them has nothing to say it of. */
export const standsWithBox = (code: string, text: string, files: readonly { state: ComposerFile["state"] }[]): boolean =>
  code === "files_gone" ? files.length === 0 : code === "not_kept" ? text !== "" : code === "attachment_lost" ? files.some((file) => file.state !== "ready") : text !== "" || files.length > 0;

/** The `×` of a file in a box: with the last of what came back, why it did goes too. */
export function takeOff(id: string): void {
  const box = usePhone.getState().files.find((file) => file.id === id)?.box;
  removeFile(id);
  const { files, detail, replyDrafts, botDrafts } = usePhone.getState();
  if (box === undefined || files.some((file) => file.box === box)) return;
  if (box !== REPLY_BAR) {
    if (botDrafts[box]?.unsent && !botDrafts[box].text) setBotDraft(box, { unsent: undefined });
  } else if (detail && replyDrafts[keyTag(detail.key)]?.unsent && !replyDrafts[keyTag(detail.key)]!.text) setReplyDraft(detail.key, { unsent: undefined });
}

/**
 * Lets the files that wait for an agent's bar go with what they wait for: the reply they came back with, once it made room for others,
 * and the pane, once the computer's list, on the connection that had it, has it no more.
 */
export function followBars(): void {
  usePhone.subscribe((state, before) => {
    if (state.files.length === 0) return;
    const gone = new Set(Object.keys(before.replyDrafts).filter((tag) => !(tag in state.replyDrafts)));
    if (state.groups !== before.groups && state.connected && before.connected && !before.unheard.includes("agents") && state.agentsOmitted === 0 && state.groups && before.groups) {
      const still = new Set(listedAgents(state.groups, state.folded).map(keyTag));
      for (const agent of listedAgents(before.groups, before.folded)) if (!still.has(keyTag(agent))) gone.add(keyTag(agent));
    }
    for (const tag of gone) if (state.files.some((file) => file.box === `agent:${tag}`)) dropFilesOf(`agent:${tag}`);
  });
}

/** Agent `key`'s detail opened: the files that came back while it was closed stand on its bar. */
export function openBar(key: AgentKey): void {
  moveFiles(agentPlace(key), REPLY_BAR);
}
