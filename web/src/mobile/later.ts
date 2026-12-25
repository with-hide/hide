// The words said with no link (mission-186, docs/ui-behavior/phone-app/reply.md, Words said with no link): what becomes of them as the
// link goes and comes back, for an agent's and a bot's alike. `connection.ts` and `botThreads.ts` each say how theirs are asked about
// and sent (`Way`); here is when.
//
// A message goes by itself only where its conversation stands as it did on the screen it was written under, so no answer lands on
// another question, and only once the computer said it does not have it, so none lands twice. Where either cannot be told, the
// person decides.

import { patch, usePhone } from "./store";
import { changed, type SentMessage } from "./sentWords";
import { giveBack } from "./giveBack";

export type Way = {
  kind: SentMessage["to"]["kind"];
  /** Where the message's conversation stands now, null when that cannot be told, undefined while the computer has not said it on this connection. */
  stands: (message: SentMessage) => string | null | undefined;
  /** Whether the computer can still say if it has a message, by its request. */
  knows: (message: SentMessage) => boolean;
  /** Asks it; `answered` takes the answer. */
  ask: (message: SentMessage) => boolean;
  /** Whether the message will wait in the computer's line. */
  line: (message: SentMessage) => boolean;
  /** Puts messages back in their box with why. */
  back: (place: string, code: string, which: (one: SentMessage) => boolean) => void;
  /** Sends the oldest message that may go. */
  send: () => void;
};

/** The messages the computer was asked about on this connection and has not answered. */
const asked = new Set<number>();

/**
 * The link is gone: what of `kind` the computer has not taken waits for it, each under its own request. Spoken words are talk mode's,
 * and one the computer shows was taken; neither waits.
 */
export function keepForLater(kind: SentMessage["to"]["kind"]): void {
  asked.clear();
  const mine = (one: SentMessage) => one.to.kind === kind && one.state !== "taken";
  for (const place of new Set(usePhone.getState().sent.filter(mine).map((one) => one.place))) giveBack(place, null, (one) => one.spoken === true || one.shown);
  patch({ sent: usePhone.getState().sent.map((one) => (!mine(one) || one.state === "asks" ? one : { ...one, state: "later", wrote: one.state === "waiting" ? undefined : one.wrote })) });
}

/** Whether a message may go now: it waits its turn, and none said before it in its conversation still waits for the link. */
export const nextToGo = (sent: readonly SentMessage[], kind: SentMessage["to"]["kind"]): SentMessage | undefined =>
  sent.find((one, at) => one.to.kind === kind && one.state === "waiting" && !sent.slice(0, at).some((before) => before.place === one.place && before.state === "later"));

/** The computer said something new: what waited for the link goes, asks, or waits on. */
export function resume(way: Way): void {
  const { sent } = usePhone.getState();
  for (const place of new Set(sent.filter((one) => one.to.kind === way.kind && one.state === "later").map((one) => one.place))) settlePlace(place, way);
  way.send();
}

const laterOf = (place: string): SentMessage[] => usePhone.getState().sent.filter((one) => one.place === place && one.state === "later");

function settlePlace(place: string, way: Way): void {
  const left = laterOf(place);
  if (left.length === 0 || left.some((one) => asked.has(one.id))) return;
  const written = left.findIndex((one) => one.wrote !== undefined);
  if (written >= 0) {
    const message = left[written]!;
    // Before the computer has said anything it is not known what it is.
    if (way.stands(message) === undefined) return;
    if (way.knows(message)) {
      if (way.ask(message)) asked.add(message.id);
      return;
    }
    letAsk(place, left.slice(written), "uncertain", way);
    return settlePlace(place, way);
  }
  const now = left.map((one) => way.stands(one));
  if (now.includes(undefined)) return;
  const at = left.findIndex((one, index) => one.files.length > 0 || one.stood === null || one.stood !== now[index]);
  const go = new Set((at < 0 ? left : left.slice(0, at)).map((one) => one.id));
  const { sent, inputs } = usePhone.getState();
  patch({ sent: sent.map((one) => (go.has(one.id) ? { ...one, state: "waiting", wrote: inputs, line: way.line(one) } : one)) });
  if (at >= 0) letAsk(place, left.slice(at), "offline", way);
}

/** The person decides over `messages`, all that is left of `place` from one of them on. Files are not kept for later: one with files goes back to its box, with what waited behind it. */
function letAsk(place: string, messages: readonly SentMessage[], code: string, way: Way): void {
  const filed = messages.findIndex((one) => one.files.length > 0);
  const asks = new Set((filed < 0 ? messages : messages.slice(0, filed)).map((one) => one.id));
  patch({ sent: usePhone.getState().sent.map((one) => (asks.has(one.id) ? { ...one, state: "asks", line: false } : one)) });
  if (filed < 0) return;
  const back = new Set(messages.slice(filed).map((one) => one.id));
  way.back(place, code, (one) => back.has(one.id));
}

/**
 * The computer answered whether it has message `id`: `taken` is the caller's to settle, and what waits behind goes on; `never` leaves it
 * as one that never left this phone; `unknown` leaves it to the person.
 */
export function answered(id: number, has: "taken" | "never" | "unknown", way: Way): void {
  asked.delete(id);
  const message = usePhone.getState().sent.find((one) => one.id === id && one.state === "later");
  if (message && has === "never") patch({ sent: changed(usePhone.getState().sent, id, { wrote: undefined }) });
  if (message && has === "unknown") letAsk(message.place, laterOf(message.place).slice(laterOf(message.place).findIndex((one) => one.id === id)), "uncertain", way);
  resume(way);
}

/** `보내기` on message `id`, which asks: it goes now, as one said now. */
export function sendAsked(id: number, way: Way): void {
  const { sent, connected, inputs } = usePhone.getState();
  const message = sent.find((one) => one.id === id && one.state === "asks");
  if (!connected || !message) return;
  // The last of its conversation, where it is said.
  patch({ sent: [...sent.filter((one) => one !== message), { ...message, state: "waiting", stood: way.stands(message) ?? null, wrote: inputs, line: way.line(message) }] });
  way.send();
}
