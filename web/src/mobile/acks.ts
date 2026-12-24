// What a phone socket tells a computer that paces what it sends by what the phone read (docs/relay-protocol/routing.md, Who
// paces what): the relay drops a phone it holds more than eight envelopes for, so the computer sends only as far as the
// phone's confirmations make room. Every socket of the phone to a computer, its session and each list observer, asks with
// `acks` in its first frame and, once the computer's hello says it paces by them, confirms every message it receives by count.

import type { PhoneMessage } from "./protocol";

/** The field the first frame of every phone socket carries to ask the computer to pace by this phone's `ack`. */
export const ASKS_ACKS = { acks: true } as const;

/** One socket's count of the messages its computer sent, and whether that computer asked for them to be confirmed. */
export class Acks {
  private received = 0;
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
  }

  /**
   * One message arrived: it is counted, one the page cannot read too, since the computer counts what it sent; `read` reads it,
   * and then, to a computer that asked, `send` confirms every message so far.
   */
  take(read: () => void, send: (text: string) => void): void {
    this.received += 1;
    try {
      read();
    } finally {
      if (this.acking) send(JSON.stringify({ type: "ack", received: this.received } satisfies PhoneMessage));
    }
  }
}
