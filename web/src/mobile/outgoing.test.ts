// What one phone socket has on its way (docs/relay-protocol/routing.md, Who paces what): never more than the relay and hided hold,
// whatever the page sends in a stall, and never stuck, since the computer's answers wait for the phone's own `ack`s.
import { expect, it } from "vitest";
import { Acks, CHUNK_DATA, envelopes } from "./acks";
import { BULK, Outgoing, WAITING } from "./outgoing";
import type { PhoneMessage, ServerFrame } from "./protocol";

/** The places of one phone at the relay, and hided's envelopes out unconfirmed at most (`hided/src/mobile/pace.rs`, `WINDOW`). */
const HELD = 8;
const WINDOW = 7;

const press = (id: number): PhoneMessage => ({ type: "bot_seen", thread: id, rev: 1 }) as unknown as PhoneMessage;
const chunk = (seq: number): PhoneMessage => ({ type: "attach_chunk", stage: "s", seq, data: "" });
/** Dictated sound, which the computer does not answer: a `ping` alone proves it read. */
const sound = (seq: number): PhoneMessage => ({ type: "voice_audio", session: "v", seq, data: "" });

/** A phone and its computer over a link that keeps the order: what each says waits until the other end reads it. */
class Line {
  toComputer: PhoneMessage[] = [];
  toPhone: string[] = [];
  most = 0;
  /** What the computer read, but `ack`s and pings. */
  read: PhoneMessage[] = [];
  pieces = 0;
  private outbox: string[] = [];
  private messages: number[] = [];
  private confirmed = 0;
  private pings = 0;
  readonly acks = new Acks();
  readonly out = new Outgoing((text) => this.put(text), () => this.out.ping(++this.pings), () => this.upload());

  /** `bulk` pieces wait to go: a file's all at once, dictated sound's as it is spoken. */
  constructor(public bulk: number, private readonly piece = chunk) {
    this.acks.hello({ acks: true });
    this.out.first({ client_kind: "phone" });
    this.toComputer = [];
    this.say({ type: "hello" });
    this.hears();
  }
  private put(text: string): void {
    this.toComputer.push(JSON.parse(text) as PhoneMessage);
    this.most = Math.max(this.most, this.toComputer.length);
  }
  upload(): void {
    while (this.pieces < this.bulk && this.out.bulk(this.piece(this.pieces))) this.pieces += 1;
  }
  /** The computer says `frame`, as large as `size` envelopes, once the phone has room for it. */
  say(frame: object, size = 1): void {
    this.outbox.push(JSON.stringify({ ...frame, pad: "a".repeat((size - 1) * CHUNK_DATA) }));
    this.flush();
  }
  private flush(): void {
    const unread = () => this.messages.slice(this.confirmed).reduce((sum, one) => sum + one, 0);
    while (this.outbox.length > 0 && unread() + envelopes(this.outbox[0]!) <= WINDOW) {
      const text = this.outbox.shift()!;
      this.messages.push(envelopes(text));
      this.toPhone.push(text);
    }
  }
  /** The computer reads one message; false with none there. */
  reads(): boolean {
    const message = this.toComputer.shift();
    if (!message) return false;
    if (message.type === "ack") { this.confirmed = message.received; this.flush(); }
    else if (message.type === "ping") this.say({ type: "pong", id: message.id });
    else { this.read.push(message); if (message.type === "attach_chunk") this.say({ type: "attach_ack", stage: message.stage, seq: message.seq }); }
    return true;
  }
  /** The phone reads one message; false with none there. */
  hears(): boolean {
    const text = this.toPhone.shift();
    if (text === undefined) return false;
    this.acks.take(text, () => this.out.heard(JSON.parse(text) as ServerFrame), (ack) => this.put(ack));
    return true;
  }
  settle(): void {
    for (let more = true; more;) { const read = this.reads(); more = this.hears() || read; }
  }
}

/** Sends 40 pieces, `spoken` one after another, and up to `presses` presses over a link that stalls for any length, 60 ways: all arrive, in their order. The most it had on its way. */
function stalls(piece: (seq: number) => PhoneMessage, presses: number, spoken = false): number {
  let most = 0;
  for (let seed = 1; seed <= 60; seed += 1) {
    let state = seed;
    const random = (below: number) => { state = (state * 48_271) % 2_147_483_647; return state % below; };
    const line = new Line(spoken ? 0 : 40, piece);
    const pressed: PhoneMessage[] = [];
    for (let step = 0; step < 300; step += 1) {
      if (line.bulk < 40) { line.bulk += 1; line.upload(); }
      const turn = random(10);
      if (turn < 2 && pressed.length < presses) { const message = press(pressed.length); expect(line.out.press(message)).toBe(true); pressed.push(message); }
      else if (turn < 4) line.say({ type: "meta" }, random(8) === 0 ? 1 + random(5) : 1);
      // A stall is long runs of the one end alone: the computer reads nothing, or the phone hears nothing.
      else if (turn < 7) for (let run = random(12); run > 0 && line.hears(); run -= 1);
      else for (let run = random(12); run > 0 && line.reads(); run -= 1);
    }
    line.settle();
    most = Math.max(most, line.most);
    const pieces = Array.from({ length: 40 }, (_, seq) => piece(seq));
    expect(line.read.filter((one) => one.type !== pieces[0]!.type), `seed ${seed}`).toEqual(pressed);
    expect(line.read.filter((one) => one.type === pieces[0]!.type), `seed ${seed}`).toEqual(pieces);
  }
  return most;
}

it("never has more on its way than the relay holds, whatever is pressed, uploaded and heard in stalls of any length, and loses and turns round nothing", () => {
  // Fewer would say that no stall here presses on the bound.
  expect(stalls(chunk, 30)).toBe(HELD);
});

it("keeps dictated sound alone going through a computer that answers none of it but the pings, within what the relay holds", () => {
  expect(stalls(sound, 0, true)).toBeLessThanOrEqual(HELD);
});

it("sends a press at once beside a full upload, and those past the places ahead of the rest of the file", () => {
  const line = new Line(20);
  line.upload();
  expect(line.toComputer).toHaveLength(BULK);
  for (const id of [1, 2, 3]) line.out.press(press(id));
  // The first took the place kept for it, and a ping asks for the others'.
  expect(line.toComputer.slice(BULK)).toEqual([press(1), { type: "ping", id: 1 }]);
  expect(line.out.ping(2)).toBe(false);
  line.reads();
  line.hears();
  line.settle();
  const order = line.read.map((one) => (one.type === "attach_chunk" ? "file" : "press"));
  expect(order.slice(0, BULK + 3)).toEqual([...Array<string>(BULK).fill("file"), "press", "press", "press"]);
});

it("refuses a press once too many wait, and takes the next when the computer read on", () => {
  const line = new Line(0);
  let taken = 0;
  while (line.out.press(press(taken))) taken += 1;
  expect(taken).toBeGreaterThanOrEqual(WAITING);
  line.settle();
  expect(line.read).toHaveLength(taken);
  expect(line.out.press(press(taken))).toBe(true);
});

it("knows its begin answered by a computer that still holds the file", () => {
  const line = new Line(0);
  for (const stage of ["a", "b", "c", "d"]) line.out.bulk({ type: "attach_begin", stage, name: "a.jpg", size: 1 });
  expect(line.out.free).toBe(false);
  line.out.heard({ type: "attach_ack", stage: "c", done: true } as ServerFrame);
  for (const stage of ["e", "f", "g"]) expect(line.out.bulk({ type: "attach_begin", stage, name: "a.jpg", size: 1 })).toBe(true);
  expect(line.out.free).toBe(false);
});

it("takes no word of the computer but its answer for proof", () => {
  const line = new Line(20);
  line.upload();
  for (const type of ["meta", "agents", "pong"]) line.out.heard({ type, id: 99 } as unknown as ServerFrame);
  line.out.heard({ type: "attach_ack", stage: "another", seq: 0 } as ServerFrame);
  expect([line.out.free, line.toComputer.length]).toEqual([false, BULK]);
  line.out.heard({ type: "attach_ack", stage: "s", seq: 0 } as ServerFrame);
  expect(line.toComputer).toHaveLength(BULK + 1);
});
