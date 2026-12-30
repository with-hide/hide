// What a phone socket tells a computer that paces what it sends by what the phone read (docs/relay-protocol/routing.md, Who
// paces what): the relay drops a phone it holds more than eight envelopes for, so the computer sends only as far as the
// phone's confirmations make room. Every socket of the phone to a computer, its session and each list observer, asks with
// `acks` in its first frame and, once the computer's hello says it paces by them, confirms every message it receives by count.
// The relay and the computer hold eight envelopes of this phone too, and an `ack` is one of them beside an upload's four and a
// dictation's two (`uploads.ts`, `computerVoice.ts`): one for each message of a burst would fill them and end the connection, so
// one `ack` confirms every message that came with it.

import type { PhoneMessage } from "./protocol";

/** The field the first frame of every phone socket carries to ask the computer to pace by this phone's `ack`. */
export const ASKS_ACKS = { acks: true } as const;

/** Messages read since the last `ack` that send the next at once: under the seven envelopes a computer has out, so a burst never stops at the window. */
export const ACK_EVERY = 4;
/** The longest a message that no later one follows waits for its `ack`. */
export const ACK_WITHIN_MS = 50;

/** One socket's count of the messages its computer sent, and whether that computer asked for them to be confirmed. */
export class Acks {
  private received = 0;
  /** The count the last `ack` said. */
  private confirmed = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;
  /** The computer waits to hear that its refusal was read, so nothing holds that `ack` back. */
  private ending = false;
  /** Whether the computer paces by `ack`, as its hello said; one that does not waits only for a View's `look_ack`. */
  acking = false;

  /** The computer's hello: it asks for `ack` when it says `acks`. */
  hello(frame: { acks?: boolean }): void {
    this.acking = frame.acks === true;
  }

  /**
   * The computer refused this phone, its last word on the socket. It hears that this was read whichever computer it is and
   * whether or not it paces: one that let the phone go waits for that (`hided/src/mobile/phone.rs`, `refuse`), and an older one
   * reads nothing more.
   */
  refused(): void {
    this.acking = true;
    this.ending = true;
  }

  /**
   * One message arrived: it is counted, one the page cannot read too, since the computer counts what it sent; `read` reads it,
   * and then, to a computer that asked, `send` confirms every message so far: at once at `ACK_EVERY` unconfirmed messages, else
   * within `ACK_WITHIN_MS`. A `send` after the socket is gone is the caller's to drop.
   */
  take(read: () => void, send: (text: string) => void): void {
    this.received += 1;
    try {
      read();
    } finally {
      if (this.acking) {
        if (this.ending || this.received - this.confirmed >= ACK_EVERY) this.confirm(send);
        else this.timer ??= setTimeout(() => this.confirm(send), ACK_WITHIN_MS);
      }
    }
  }

  /** The socket is gone: nothing it read is confirmed any more. */
  closed(): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
    this.acking = false;
  }

  private confirm(send: (text: string) => void): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
    this.confirmed = this.received;
    send(JSON.stringify({ type: "ack", received: this.received } satisfies PhoneMessage));
  }
}
