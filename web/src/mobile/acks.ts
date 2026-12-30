// What a phone socket tells a computer that paces what it sends by what the phone read (docs/relay-protocol/routing.md, Who
// paces what): the relay drops a phone it holds more than eight envelopes for, so the computer sends only as far as the
// phone's confirmations make room. Every socket of the phone to a computer, its session and each list observer, asks with
// `acks` in its first frame and, once the computer's hello says it paces by them, confirms what it receives by count.
// The relay and the computer hold eight envelopes of this phone too, and an `ack` is one of them, so it goes only when the computer
// may be waiting for it: a computer keeps at most seven envelopes out (hided `pace::WINDOW`), so with fewer than `ACK_AT` unconfirmed
// its largest message still fits, and in a stall of any length no more than two `ack`s are ever on their way (seven, by threes).

import type { PhoneMessage } from "./protocol";

/** The field the first frame of every phone socket carries to ask the computer to pace by this phone's `ack`. */
export const ASKS_ACKS = { acks: true } as const;

/** The unconfirmed envelopes that send an `ack` (hided `pace::UNCONFIRMED` and one): one less leaves room for the computer's largest message, five. */
export const ACK_AT = 3;
/** The bytes of one relay envelope's share of a message (`hide-relay-protocol` `noise::CHUNK_DATA`). */
export const CHUNK_DATA = 65506;

/** The relay envelopes a message of the computer's came as. */
export function envelopes(text: string): number {
  // No character takes more than three bytes of UTF-8, so only a long text is measured.
  if (text.length * 3 <= CHUNK_DATA) return 1;
  return Math.ceil(new TextEncoder().encode(text).length / CHUNK_DATA);
}

/** One socket's count of the messages its computer sent, and whether that computer asked for them to be confirmed. */
export class Acks {
  private received = 0;
  /** The envelopes received since the last `ack`. */
  private unconfirmed = 0;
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
   * One message arrived as `text`: it is counted, one the page cannot read too, since the computer counts what it sent; `read` reads
   * it, and then, to a computer that asked, `send` confirms every message so far once `ACK_AT` envelopes are unconfirmed. A `send`
   * after the socket is gone is the caller's to drop.
   */
  take(text: string, read: () => void, send: (text: string) => void): void {
    this.received += 1;
    this.unconfirmed += envelopes(text);
    try {
      read();
    } finally {
      if (this.acking && (this.ending || this.unconfirmed >= ACK_AT)) {
        this.unconfirmed = 0;
        send(JSON.stringify({ type: "ack", received: this.received } satisfies PhoneMessage));
      }
    }
  }
}
