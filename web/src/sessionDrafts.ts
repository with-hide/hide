// What the operator was writing in a session's input beside Desk, kept per
// pane while they open another session or leave Desk, as Desk's own draft is
// (`deskDrafts` in `ui.ts`). The window's memory alone, for the app's life.

import type { RemoteStatus } from "./snapshot";

/**
 * The words written in each pane's input, the one written in last at the end, with the device the pane is on
 * (null for this machine's), so a pane is let go only when its own machine says it is gone, and the words of a send
 * the pane has not answered yet (`sending`) and the ids of the tray files that send carried (`useComposerTray`, taken
 * with the words), kept here rather than in the panel so they outlive it.
 */
export type SessionDrafts = readonly SessionDraft[];
export type SessionDraft = {
  pane: string; device: string | null; text: string;
  /** The question of the session the box's next message answers (`답하기`). */
  answers?: SessionQuestion;
  sending?: { request: string; words: string; files: readonly string[]; answers?: SessionQuestion };
  uncertain?: true;
};
export type SessionQuestion = { id: string; text: string };

/** At most this many panes keep their words; a new one past it lets the one written in longest ago go. */
export const SESSION_DRAFTS_KEPT = 32;

/**
 * What one send takes, in UTF-8 bytes (`operator_input::LIMIT_BYTES` in hide-core): an edit that would make a draft
 * longer past it is not taken, while refused words given back ride on top of it (`settleSessionSend`).
 */
export const SESSION_DRAFT_BYTES = 16 * 1024;

export const NO_SESSION_DRAFTS: SessionDrafts = [];

const encoder = new TextEncoder();

function bytesOf(text: string): number {
  return encoder.encode(text).length;
}

/**
 * Whether `pane`'s box may hold `text` in place of what it holds: an edit that makes it shorter always may; one that
 * makes it longer may while it stays within one send, so typing never cuts words the box already holds.
 */
export function sessionDraftTakes(drafts: SessionDrafts, pane: string, text: string): boolean {
  const size = bytesOf(text);
  return size <= SESSION_DRAFT_BYTES || size <= bytesOf(sessionDraft(drafts, pane));
}

/** The words `pane`'s input holds, none when it holds nothing. */
export function sessionDraft(drafts: SessionDrafts, pane: string): string {
  return drafts.find((draft) => draft.pane === pane)?.text ?? "";
}

/** `pane`'s input now holds `text` (already fitted): kept as the newest, or forgotten once empty with no send waiting. */
export function keepSessionDraft(drafts: SessionDrafts, pane: string, device: string | null, text: string): SessionDrafts {
  return put(drafts, { ...drafts.find((draft) => draft.pane === pane), pane, device, text });
}

/** `pane`'s next message answers `question`, or none: the words written stay either way. */
export function answerInSession(drafts: SessionDrafts, pane: string, device: string | null, question: SessionQuestion | null): SessionDrafts {
  const held = drafts.find((draft) => draft.pane === pane) ?? { pane, device, text: "" };
  return put(drafts, { ...held, answers: question ?? undefined });
}

/** `pane`'s input sent `words` and the tray files `files` as `request`: the box empties, and the words wait here for the pane's answer. */
export function sendSessionDraft(drafts: SessionDrafts, pane: string, device: string | null, request: string, words: string, preserveDraft = false, files: readonly string[] = []): SessionDrafts {
  const answers = drafts.find((draft) => draft.pane === pane)?.answers;
  return put(drafts, preserveDraft
    ? { pane, device, text: sessionDraft(drafts, pane), ...(answers ? { answers } : {}), sending: { request, words, files } }
    : { pane, device, text: "", sending: { request, words, files, ...(answers ? { answers } : {}) } });
}

/**
 * The pane answered `request`: taken, its words go, so they never come back to go twice; refused, they come back to
 * the pane's box, before any words written since, so neither is lost. Nothing is cut here: each part holds at most
 * one send's worth, so the box holds at most two, and a send of more is refused as too long.
 */
export function settleSessionSend(drafts: SessionDrafts, request: string, taken: boolean): SessionDrafts {
  const draft = drafts.find((one) => one.sending?.request === request);
  if (!draft?.sending) return drafts;
  const { words } = draft.sending;
  const text = taken || words === "" ? draft.text : draft.text === "" ? words : `${words}\n${draft.text}`;
  const answers = draft.answers ?? (taken ? undefined : draft.sending.answers);
  return drafts.map((one) => (one === draft ? { pane: one.pane, device: one.device, text, ...(answers ? { answers } : {}) } : one)).filter((one) => one.text !== "" || one.sending || one.answers);
}

/** A lost connection cannot say whether Enter landed. Keep the words and
 * block another send until the operator goes to this pane's terminal. */
export function uncertainSessionSends(drafts: SessionDrafts, request?: string): SessionDrafts {
  return drafts.map((draft) => draft.sending && (request === undefined || draft.sending.request === request) ? {
    pane: draft.pane, device: draft.device,
    text: draft.sending.words === "" ? draft.text : draft.text === "" ? draft.sending.words : `${draft.sending.words}\n${draft.text}`,
    ...questionOf(draft),
    uncertain: true,
  } : draft);
}

export function visitSessionTerminal(drafts: SessionDrafts, pane: string): SessionDrafts {
  return drafts.map((draft) => draft.pane === pane && draft.uncertain ? { pane: draft.pane, device: draft.device, text: draft.text, ...questionOf(draft) } : draft);
}

/** The question a box still answers once a send came back to it: the one picked since, else the one the send carried. */
function questionOf(draft: SessionDraft): Pick<SessionDraft, "answers"> {
  const answers = draft.answers ?? draft.sending?.answers;
  return answers ? { answers } : {};
}

function put(drafts: SessionDrafts, draft: SessionDraft): SessionDrafts {
  const others = drafts.filter((one) => one.pane !== draft.pane);
  if (draft.text === "" && !draft.sending && !draft.uncertain && !draft.answers) return others.length === drafts.length ? drafts : others;
  const next = [...others, draft];
  return next.length > SESSION_DRAFTS_KEPT ? next.slice(next.length - SESSION_DRAFTS_KEPT) : next;
}

/**
 * The drafts whose pane is still there: one of this machine's goes once this machine's rows no longer list it, one of
 * a device's once that device, connected, no longer lists it. A device not connected, stale or no longer paired keeps
 * its panes' words, since it cannot say whether the pane is gone.
 */
export function sessionDraftsLeft(drafts: SessionDrafts, local: readonly { pane_id: string }[], remote: readonly RemoteStatus[] | undefined): SessionDrafts {
  const kept = drafts.filter((draft) => !sessionPaneLeft(draft, local, remote));
  return kept.length === drafts.length ? drafts : kept;
}

/** Whether `owner`'s pane is gone by the rule above; the files a pane's box holds go by the same rule as its words. */
export function sessionPaneLeft(owner: { pane: string; device: string | null }, local: readonly { pane_id: string }[], remote: readonly RemoteStatus[] | undefined): boolean {
  if (owner.device === null) return !local.some((row) => row.pane_id === owner.pane);
  const status = remote?.find((one) => one.target_id === owner.device);
  if (status?.state !== "connected" || !status.session) return false;
  return !status.session.agents.some((row) => row.pane_id === owner.pane);
}
