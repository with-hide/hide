// What one phone socket has on its way to the computer (docs/relay-protocol/routing.md, Who paces what). The relay and hided each hold
// eight envelopes of a phone and end its connection at the next one, and a mobile link hands over in one burst all that a stall held
// back, so everything this phone sends passes here and is counted until the computer is known to have taken it: never by a timer.
// What proves it is the computer's own answer to a `ping` or an upload frame: hided reads a phone's messages in their order, one after
// another, and answers those two as it reads them, so the answer says that all sent before is out of both queues.
// An `ack` is counted apart, by the pace of what the computer sends (`acks.ts`): it must never wait here, since the answers may wait
// for the room it makes.

import type { PhoneMessage, ServerFrame } from "./protocol";

/** The places left of the eight beside the `ack`s, of which two at most are ever unread (`ACK_AT`). */
export const PLACES = 6;
/** What anything but a `ping` may fill: the last place is the ping's, whose answer always makes room again. */
const PRESSES = PLACES - 1;
/** What files and dictated sound may fill together, so a person's press finds a place beside them. */
export const BULK = PRESSES - 1;
/** The frames out behind the last one that is answered which ask for a ping, so its answer is there before a press has to wait for it. */
const UNPROVEN = 3;
/** The messages that wait here at most: past it the next is refused to its caller, which says so as it does with no link. */
export const WAITING = 32;

/** What the computer's answer to `message` is known by: a ping's number, or an upload frame's stage and part; null for one whose answer proves nothing here. */
function answerTo(message: PhoneMessage): string | null {
  switch (message.type) {
    case "ping": return `ping ${message.id}`;
    case "attach_begin": return `${message.stage} begun`;
    case "attach_chunk": return `${message.stage} ${message.seq}`;
    case "attach_end": return `${message.stage} done`;
    case "attach_cancel": return `${message.stage} cancelled`;
    default: return null;
  }
}

/** Where `frame`'s own frame stands among those `asked`, or -1. A refusal names its stage alone, and `done` answers a begin too when the computer still holds the file: the first of the stage still out. */
function answered(frame: Pick<ServerFrame, "type">, asked: readonly { answer: string }[]): number {
  const said = frame as ServerFrame;
  const first = (is: (answer: string) => boolean) => asked.findIndex(({ answer }) => is(answer));
  if (said.type === "pong") return first((answer) => answer === `ping ${said.id}`);
  if (said.type !== "attach_ack") return -1;
  const part = said.begun ? "begun" : said.done ? "done" : said.cancelled ? "cancelled" : said.seq;
  const at = said.failed === undefined ? first((answer) => answer === `${said.stage} ${part}`) : -1;
  return at < 0 && (said.done || said.failed !== undefined) ? first((answer) => answer.startsWith(`${said.stage} `)) : at;
}

export class Outgoing {
  private sent = 0;
  private taken = 0;
  /** The frames out that the computer answers, by what its answer is known by, and how many went with and before each. */
  private readonly asked: { answer: string; sent: number }[] = [];
  private readonly waiting: PhoneMessage[] = [];

  /**
   * `put` hands one text to the socket, which it may close; `ask` sends a `ping` through `ping`, watched as any other for a computer that
   * does not answer; `room` lets files and sound send on.
   */
  constructor(private readonly put: (text: string) => void, private readonly ask: () => void, private readonly room: () => void) {}

  /** The first frame, which says who this phone is; the computer's hello answers it, and nothing else goes before that. */
  first(frame: object): void {
    this.sent += 1;
    this.put(JSON.stringify(frame));
  }

  /** A person's press, or a read the page needs: at once with a place free, else in its order as places come, ahead of files and sound. False when too many wait already. */
  press(message: PhoneMessage): boolean {
    if (this.waiting.length === 0 && this.out < PRESSES) this.go(message);
    else if (this.waiting.length >= WAITING) return false;
    else this.waiting.push(message);
    this.prove();
    return true;
  }

  /** Whether a frame of a file or of sound may go. */
  get free(): boolean {
    return this.waiting.length === 0 && this.out < BULK;
  }

  /** One frame of a file or of sound; false while there is no place for it, and `room` says when there is. */
  bulk(message: PhoneMessage): boolean {
    if (!this.free) return false;
    this.go(message);
    this.prove();
    return true;
  }

  /** A `ping`; false with none of the places left, when one is out already and its answer makes room as this one's would. */
  ping(id: number): boolean {
    if (this.out >= PLACES) return false;
    this.go({ type: "ping", id });
    return true;
  }

  /** The computer said something: its hello follows the first frame, and an answer all that went before what it answers. */
  heard(frame: Pick<ServerFrame, "type">): void {
    const at = answered(frame, this.asked);
    if (frame.type !== "hello" && at < 0) return;
    this.taken = Math.max(this.taken, 1, this.asked[at]?.sent ?? 0);
    this.asked.splice(0, at + 1);
    while (this.waiting.length > 0 && this.out < PRESSES) this.go(this.waiting.shift()!);
    if (this.free) this.room();
    this.prove();
  }

  private get out(): number {
    return this.sent - this.taken;
  }

  private go(message: PhoneMessage): void {
    this.sent += 1;
    const answer = answerTo(message);
    if (answer !== null) this.asked.push({ answer, sent: this.sent });
    this.put(JSON.stringify(message));
  }

  /** What is out would soon make something wait, or does, with no answer to come that proves it: a ping asks. */
  private prove(): void {
    const behind = this.sent - (this.asked.at(-1)?.sent ?? this.taken);
    if (behind >= UNPROVEN || (behind > 0 && this.waiting.length > 0)) this.ask();
  }
}
