// The words said with no link (mission-186, docs/ui-behavior/phone-app/reply.md, Words said with no link): what becomes of them as the
// link goes and comes back, for an agent's and a bot's alike. `connection.ts` and `botThreads.ts` each say how theirs are asked about
// and sent (`Way`); here is when.
//
// A message goes by itself only where its conversation stands as the screen it was written under drew it, so no answer lands on
// another question, and only once the computer said it does not have it, so none lands twice. Where either cannot be told, the
// person decides. One with files goes the same way once they are in again (`uploads.ts`): the phone holds them until the computer took it.

import { useMemo } from "react";
import type { SentChoice } from "../components/conversation/sending-ring";
import { KEPT_MS } from "./keptStore";
import { written } from "./keptBoxes";
import { agentOf, outOfReach, patch, usePhone, type PhoneState } from "./store";
import { changed, isUnsure, SENT_MAX, SENT_MAX_ALL, sentBox, type SentMessage } from "./sentWords";
import { sameKey } from "./protocol";
import { giveBack } from "./giveBack";
import { boxFiles, reuploadFiles, sentFilesTaken } from "./uploads";

type Kind = SentMessage["to"]["kind"];
export type Way = {
  kind: Kind;
  /** Whether the message's conversation is there for the computer to tell of, as it said on this connection. */
  ready: (message: SentMessage) => boolean;
  /** Whether the computer can still say if it has a message, by its request. */
  knows: (message: SentMessage) => boolean;
  /** Asks it that, and where the conversation stands; `answered` takes the answer. */
  ask: (message: SentMessage) => boolean;
  /** Whether the conversation stands where the message says; null for one that is asked with `ask`. */
  stands: (message: SentMessage) => boolean | null;
  /** Whether the message will wait in the computer's line. */
  line: (message: SentMessage) => boolean;
  /** Puts messages back in their box with why. */
  back: (place: string, code: string | null, which: (one: SentMessage) => boolean) => void;
  /** Sends the oldest message that may go. */
  send: () => void;
};

/** The message of each kind the computer was asked about on this connection and has not answered: one at a time. */
const asked = new Map<Kind, number>();
/** Where the computer just said a message's conversation stands, until the messages it is of are judged by it. */
const verdicts = new Map<string, boolean>();
const about = ({ place, stood }: SentMessage): string => JSON.stringify([place, stood]);
/** The messages that go once the phone's own record says they may have left it (`written`). */
const holding = new Set<number>();
/** How long that is waited for: storage that does not answer leaves them to the person. */
const WRITE_MS = 1_000;

/** Where the files a message was sent with are: `gone` with the page they were picked on, since they are never written to the phone, or as `boxFiles` says; `none` for one sent without. */
function filesOf({ id, files }: SentMessage): "none" | "gone" | "going" | "failed" | "in" {
  if (files.length === 0) return "none";
  const { state } = boxFiles(sentBox(id));
  return state === "none" ? "gone" : state;
}

/** Whether `message`'s conversation can still be opened. One is gone only as the computer says it whole: its list heard on this connection with none left out, and the device it is on connected. */
function reachable({ to, gone }: SentMessage, state: PhoneState): boolean {
  const { connected, unheard, groups, folded, agentsOmitted, devices, detail, bots } = state;
  if (to.kind === "bot") return !gone && (!connected || !bots || unheard.includes("bots") || !("bot" in to.box) || bots.bots.some((bot) => bot.id === (to.box as { bot: string }).bot));
  if (!connected || !groups || unheard.includes("agents") || agentsOmitted > 0 || sameKey(detail?.key ?? null, to.key)) return true;
  return devices.find((device) => device.device_id === to.key.device_id)?.connected !== true || agentOf(groups, to.key, folded) !== null;
}

/** Whether `place`, or all of them that can be opened together, has as many messages the computer has not taken as may be. */
export function sentFull(state: PhoneState, place: string): boolean {
  const left = state.sent.filter((one) => one.state !== "taken");
  if (left.length < SENT_MAX) return false;
  return left.filter((one) => one.place === place).length >= SENT_MAX || (left.length >= SENT_MAX_ALL && left.filter((one) => reachable(one, state)).length >= SENT_MAX_ALL);
}

const expired = ({ at }: SentMessage): boolean => Date.now() - at >= KEPT_MS;

/** Lets go of what waited seven days, and of nothing sooner: a computer whose Hide just started lists no agent for a moment, so a list without one is no proof that its words have nowhere to go. No word is logged. */
function letGo(): void {
  const state = usePhone.getState();
  const old = state.sent.filter((one) => (one.state === "later" || one.state === "asks") && expired(one));
  if (old.length === 0) return;
  for (const { id } of old) sentFilesTaken(sentBox(id));
  patch({ sent: state.sent.filter((one) => !old.includes(one)) });
  for (const one of old) console.warn("phone.words_let_go", { kind: one.to.kind });
}

/**
 * The link is gone: what of `kind` the computer has not taken waits for it, each under its own request. Spoken words are talk mode's,
 * and one the computer shows was taken; neither waits.
 */
export function keepForLater(kind: Kind): void {
  asked.delete(kind);
  verdicts.clear();
  const mine = (one: SentMessage) => one.to.kind === kind && one.state !== "taken";
  for (const place of new Set(usePhone.getState().sent.filter(mine).map((one) => one.place))) giveBack(place, null, (one) => one.spoken === true || one.shown);
  patch({ sent: usePhone.getState().sent.map((one) => (!mine(one) || one.state === "asks" ? one : { ...one, state: "later", wrote: one.state === "waiting" ? undefined : one.wrote })) });
}

/** Whether `one` may not go yet, nor what was said after it: the link is out or its files go up, or the phone still writes that it may leave. */
const heldUp = (one: SentMessage): boolean => one.state === "later" || holding.has(one.id);

/** The message of `kind` that goes next: it waits its turn, and nothing holds it up or one said before it in its conversation. */
export const nextToGo = (sent: readonly SentMessage[], kind: Kind): SentMessage | undefined =>
  sent.find((one, at) => one.to.kind === kind && one.state === "waiting" && !heldUp(one) && !sent.slice(0, at).some((before) => before.place === one.place && heldUp(before)));

/** The computer said something new, or has a message's files: what waited for the link goes, asks, or waits on. */
export function resume(way: Way): void {
  letGo();
  giveBackFailed(way);
  const { sent } = usePhone.getState();
  for (const place of new Set(sent.filter((one) => one.to.kind === way.kind && one.state === "later").map((one) => one.place))) settlePlace(place, way);
  way.send();
}

/**
 * A message whose file could not go up goes back to its box with those said behind it: the file says why there, and is pressed to go up
 * again. One that may have arrived is asked about first.
 */
function giveBackFailed(way: Way): void {
  const waits = (one: SentMessage) => one.to.kind === way.kind && (one.state === "waiting" || (one.state === "later" && one.wrote === undefined));
  for (;;) {
    const { sent } = usePhone.getState();
    const at = sent.findIndex((one) => waits(one) && filesOf(one) === "failed");
    if (at < 0) return;
    const { place } = sent[at]!;
    const back = new Set(sent.slice(at).flatMap((one) => (waits(one) && one.place === place ? [one.id] : [])));
    way.back(place, null, (one) => back.has(one.id));
  }
}

/**
 * The computer holds a file of message `id` no more, and took nothing: its files go up again and it waits for them. Once: false for
 * one that did already, or whose files are gone.
 */
export function goAgain(id: number): boolean {
  const { sent } = usePhone.getState();
  const message = sent.find((one) => one.id === id);
  if (!message || message.again || filesOf(message) === "none" || filesOf(message) === "gone") return false;
  patch({ sent: changed(sent, id, { state: "later", wrote: undefined, again: true }) });
  reuploadFiles(sentBox(id));
  return true;
}

const laterOf = (place: string): SentMessage[] => usePhone.getState().sent.filter((one) => one.place === place && one.state === "later");

function ask(message: SentMessage, way: Way): void {
  if (way.ask(message)) asked.set(way.kind, message.id);
}

function settlePlace(place: string, way: Way): void {
  const left = laterOf(place);
  if (left.length === 0 || asked.has(way.kind) || !way.ready(left[0]!)) return;
  const sentOnce = left.findIndex((one) => one.wrote !== undefined);
  if (sentOnce >= 0) {
    if (way.knows(left[sentOnce]!)) return ask(left[sentOnce]!, way);
    letAsk(place, left.slice(sentOnce), "uncertain", way);
    return settlePlace(place, way);
  }
  // They are judged as they go, which files hold up: the conversation may move on while those are on their way.
  if (left.some((one) => filesOf(one) === "going")) {
    for (const one of left) verdicts.delete(about(one));
    return;
  }
  // All of them before any goes: the first one's going does not make the rest late.
  let go = 0;
  for (; go < left.length; go += 1) {
    const one = left[go]!;
    const stands = filesOf(one) === "gone" || one.stood === null ? false : (verdicts.get(about(one)) ?? way.stands(one));
    if (stands === null) return ask(one, way);
    if (!stands) break;
  }
  for (const one of left) verdicts.delete(about(one));
  if (go > 0) letLeave(left.slice(0, go).map((one) => one.id), way);
  if (go < left.length) letAsk(place, left.slice(go), "offline", way);
}

/** Messages `ids` go in their order, once the phone's record says they may have left it: else a page closed as they went would take them for never sent. */
function letLeave(ids: readonly number[], way: Way): void {
  const { sent, inputs } = usePhone.getState();
  for (const id of ids) holding.add(id);
  patch({ sent: sent.map((one) => (ids.includes(one.id) ? { ...one, state: "waiting", wrote: inputs, line: way.line(one) } : one)) });
  const requests = usePhone.getState().sent.filter((one) => ids.includes(one.id)).map((one) => one.requestId);
  void Promise.race([written(requests), new Promise<boolean>((late) => { setTimeout(() => late(false), WRITE_MS); })]).then((kept) => {
    for (const id of ids) holding.delete(id);
    if (!kept) patch({ sent: usePhone.getState().sent.map((one) => (ids.includes(one.id) && one.state === "waiting" ? { ...one, state: "asks", line: false, wrote: undefined } : one)) });
    way.send();
  });
}

/**
 * The person decides over `messages`, all that is left of `place` from one of them on. One whose files went with the page goes back to
 * its box, with what waited behind it; where nobody can say whether such a one arrived, it stands and may only be taken back.
 */
function letAsk(place: string, messages: readonly SentMessage[], code: "offline" | "uncertain", way: Way): void {
  const emptied = messages.findIndex((one) => filesOf(one) === "gone" && !(code === "uncertain" && one.wrote !== undefined));
  const asks = new Set((emptied < 0 ? messages : messages.slice(0, emptied)).map((one) => one.id));
  patch({ sent: usePhone.getState().sent.map((one) => (asks.has(one.id) ? { ...one, state: "asks", line: false } : one)) });
  if (emptied < 0) return;
  const back = new Set(messages.slice(emptied).map((one) => one.id));
  way.back(place, "files_gone", (one) => back.has(one.id));
}

/**
 * The computer answered whether it has message `id`: `taken` is the caller's to settle, and what waits behind goes on; `never` leaves it
 * as one that never left this phone, with whether its conversation `stands`; `unknown` leaves it to the person.
 */
export function answered(id: number, has: "taken" | "never" | "unknown", way: Way, stands?: boolean): void {
  if (asked.get(way.kind) === id) asked.delete(way.kind);
  const message = usePhone.getState().sent.find((one) => one.id === id && one.state === "later");
  if (message && has === "never") {
    if (stands !== undefined) verdicts.set(about(message), stands);
    patch({ sent: changed(usePhone.getState().sent, id, { wrote: undefined }) });
  }
  if (message && has === "unknown") {
    const left = laterOf(message.place);
    letAsk(message.place, left.slice(left.findIndex((one) => one.id === id)), "uncertain", way);
  }
  resume(way);
}

/** `되돌리기` on message `id`, which asks or waits: its words go back to the field, saying so where its files are gone, and what it held up goes on. */
export function takeBack(id: number, way: Way): void {
  const message = usePhone.getState().sent.find((one) => one.id === id && (one.state === "asks" || heldUp(one)));
  if (!message) return;
  way.back(message.place, filesOf(message) === "gone" ? "files_gone" : null, (one) => one.id === id);
  resume(way);
}

/** `보내기` on message `id`, which asks, its files in: it goes now, as one said now; one that waited too long, or a file of which failed, goes back to the field instead. */
export function sendAsked(id: number, way: Way): void {
  const { sent, connected, inputs } = usePhone.getState();
  const message = sent.find((one) => one.id === id && one.state === "asks");
  if (!connected || !message || filesOf(message) === "gone" || filesOf(message) === "going") return;
  if (expired(message)) return takeBack(id, way);
  // The last of its conversation, where it is said. Lost again before it left, it asks again: where it stands is not known.
  patch({ sent: [...sent.filter((one) => one !== message), { ...message, state: "waiting", stood: null, wrote: inputs, line: way.line(message) }] });
  resume(way);
}

/** This phone could not write message `requestId`, said with no link: rather than look kept it goes back to its field, with those said after it. */
export function notKept(requestId: string, way: Way): void {
  const message = usePhone.getState().sent.find((one) => one.requestId === requestId);
  if (message?.to.kind !== way.kind || message.state !== "later" || message.wrote !== undefined) return;
  const left = laterOf(message.place);
  const back = new Set(left.slice(left.findIndex((one) => one.id === message.id)).map((one) => one.id));
  way.back(message.place, "not_kept", (one) => back.has(one.id));
}

/**
 * What stands by each message this phone said (`sentWords.ts`): the ring until the computer took it, or what the person can do with one
 * that asks (`onSend`, `onBack`). One that waits with files can be taken back beside its ring, from the moment the loss lasts
 * (`outOfReach`), and says how many of them are in while they go up, and that nobody can say yet whether it arrived where the computer may have it.
 */
export function useSending(onSend: (id: number) => void, onBack: (id: number) => void): (message: SentMessage) => boolean | SentChoice {
  const connected = usePhone((s) => s.connected);
  const out = usePhone(outOfReach);
  // What `filesOf` and `boxFiles` below read, which moves with the files that are in and not with each piece that goes up.
  const counts = usePhone((s) => s.sent.map((one) => `${filesOf(one)}${boxFiles(sentBox(one.id)).count.in}`).join());
  return useMemo(() => (message) => {
    const { id, state } = message;
    if (state === "taken") return false;
    const files = filesOf(message);
    const back = () => onBack(id);
    if (state === "asks") return { sends: files !== "gone", onSend: connected && files !== "going" ? () => onSend(id) : null, onBack: back, unsure: isUnsure(message) };
    if (files === "none" || files === "gone" || !heldUp(message)) return true;
    const waits = { sends: false, onSend: null, onBack: back, unsure: message.wrote !== undefined, waits: true } as const;
    if (connected && files === "going") return { ...waits, files: boxFiles(sentBox(id)).count };
    return out ? waits : true;
  }, [connected, out, counts, onSend, onBack]);
}
