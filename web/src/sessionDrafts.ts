// What the operator was writing in a session's input beside Desk, kept per
// pane while they open another session or leave Desk, as Desk's own draft is
// (`deskDraft` in `ui.ts`). The window's memory alone, for the app's life.

import type { AgentRow, RemoteStatus } from "./snapshot";

/**
 * The words written in each pane's input, the one written in last at the end, with the device the pane is on
 * (null for this machine's), so a pane is let go only when its own machine says it is gone, and the words of a send
 * the pane has not answered yet (`sending`), kept here rather than in the panel so they outlive it.
 */
export type SessionDrafts = readonly SessionDraft[];
export type SessionDraft = { pane: string; device: string | null; text: string; sending?: { request: string; words: string }; uncertain?: true };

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

/** `pane`'s input sent `words` as `request`: the box empties, and the words wait here for the pane's answer. */
export function sendSessionDraft(drafts: SessionDrafts, pane: string, device: string | null, request: string, words: string, preserveDraft = false): SessionDrafts {
  return put(drafts, { pane, device, text: preserveDraft ? sessionDraft(drafts, pane) : "", sending: { request, words } });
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
  return drafts.map((one) => (one === draft ? { pane: one.pane, device: one.device, text } : one)).filter((one) => one.text !== "" || one.sending);
}

/** A lost connection cannot say whether Enter landed. Keep the words and
 * block another send until the operator goes to this pane's terminal. */
export function uncertainSessionSends(drafts: SessionDrafts, request?: string): SessionDrafts {
  return drafts.map((draft) => draft.sending && (request === undefined || draft.sending.request === request) ? {
    pane: draft.pane, device: draft.device,
    text: draft.sending.words === "" ? draft.text : draft.text === "" ? draft.sending.words : `${draft.sending.words}\n${draft.text}`,
    uncertain: true,
  } : draft);
}

export function visitSessionTerminal(drafts: SessionDrafts, pane: string): SessionDrafts {
  return drafts.map((draft) => draft.pane === pane && draft.uncertain ? { pane: draft.pane, device: draft.device, text: draft.text } : draft);
}

function put(drafts: SessionDrafts, draft: SessionDraft): SessionDrafts {
  const others = drafts.filter((one) => one.pane !== draft.pane);
  if (draft.text === "" && !draft.sending && !draft.uncertain) return others.length === drafts.length ? drafts : others;
  const next = [...others, draft];
  return next.length > SESSION_DRAFTS_KEPT ? next.slice(next.length - SESSION_DRAFTS_KEPT) : next;
}

/**
 * The drafts whose pane is still there: one of this machine's goes once this machine's rows no longer list it, one of
 * a device's once that device, connected, no longer lists it. A device not connected, stale or no longer paired keeps
 * its panes' words, since it cannot say whether the pane is gone.
 */
export function sessionDraftsLeft<T extends { pane: string; device: string | null }>(drafts: readonly T[], local: readonly { pane_id: string }[], remote: readonly RemoteStatus[] | undefined): readonly T[] {
  const kept = drafts.filter((draft) => {
    if (draft.device === null) return local.some((row) => row.pane_id === draft.pane);
    const status = remote?.find((one) => one.target_id === draft.device);
    if (status?.state !== "connected" || !status.session) return true;
    return status.session.agents.some((row) => row.pane_id === draft.pane);
  });
  return kept.length === drafts.length ? drafts : kept;
}

/**
 * The words a stop gave back that this window took, by pane and the moment they were given (`turn.given_back`): one
 * per pane, let go only with the pane itself (`sessionDraftsLeft`), so a giving still published is never taken twice.
 */
export type GivenBackTaken = readonly { pane: string; device: string | null; at: number }[];

export const NO_GIVEN_BACK: GivenBackTaken = [];

/** A row whose turn gave words back, with the device its pane is on (null for this machine's). */
export type GivenBackRow = { pane: string; device: string | null; words: string; at: number };

/** The rows of this machine and of each connected device whose last turn gave words back. */
export function givenBackRows(local: readonly AgentRow[], remote: readonly RemoteStatus[] | undefined): GivenBackRow[] {
  const rows: GivenBackRow[] = [];
  const add = (row: AgentRow, device: string | null) => {
    const given = row.turn?.given_back;
    if (given) rows.push({ pane: row.pane_id, device, words: given.words, at: given.at_unix_ms });
  };
  for (const row of local) add(row, null);
  for (const status of remote ?? []) for (const row of status.session?.agents ?? []) add(row, status.target_id);
  return rows;
}

/**
 * Words given back go into their pane's box once: when the box holds nothing and sends nothing they fill it, and
 * either way they are taken, so the box neither fills twice nor over words written since. Each pane keeps its last
 * giving taken until the pane is gone, which bounds them by the panes listed.
 */
export function takeGivenBack(drafts: SessionDrafts, taken: GivenBackTaken, rows: readonly GivenBackRow[]): { drafts: SessionDrafts; taken: GivenBackTaken } {
  let next = { drafts, taken };
  for (const row of rows) {
    if (next.taken.some((one) => one.pane === row.pane && one.at === row.at)) continue;
    const box = next.drafts.find((draft) => draft.pane === row.pane);
    const empty = !box || (box.text === "" && !box.sending && !box.uncertain);
    next = {
      drafts: empty ? keepSessionDraft(next.drafts, row.pane, row.device, row.words) : next.drafts,
      taken: [...next.taken.filter((one) => one.pane !== row.pane), { pane: row.pane, device: row.device, at: row.at }],
    };
  }
  return next;
}
