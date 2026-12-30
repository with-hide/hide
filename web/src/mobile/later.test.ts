// @vitest-environment jsdom
// Words said on the phone with no link (mission-186 c1-c3): the connection and what it keeps, with no screen, against a computer that
// answers as hided does. It remembers requests until Hide restarts and a bot's keys for good, so what arrived is counted where a person
// would find it: typed into the agent, or in the bot's thread.
import "fake-indexeddb/auto";
import { IDBFactory } from "fake-indexeddb";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { importAppFirst } from "./testPage";
import { PHONE_PROTOCOL } from "./phoneVersion";

/** Where the link is cut as a message goes: before the computer reads it, after it wrote it and before its answer comes, or not. */
type Cut = "before" | "after" | null;
type Frame = Record<string, unknown>;

class Computer {
  /** What reached the agent and the bot, in order. */
  arrived: string[] = [];
  cut: Cut = null;
  /** Its hello names its memory; one before it names none. */
  names = true;
  session = "s1";
  /** What the agent last said and asks, and the bot: the computer's names for where each stands. */
  agent = { said: "a1", asks: "" };
  bot = { said: 1, cards: "" };
  /** The agents its list holds beside the one, whether that is there, and whether another device is connected. */
  others: { device_id: string; pane_id: string }[] = [];
  listed = true;
  device = true;
  /** Why it refuses the next message. */
  refuses: string | null = null;
  /** How many of the bot's words stand before its newest page. */
  older = 0;
  asked = 0;
  /** The files it has whole of this connection, by stage; `holds` false keeps every upload on its way until `finish`. */
  files = new Map<string, string>();
  holds = true;
  /** It has no room for a file. */
  full = false;
  /** The files that came with what arrived, in order. */
  attached: string[][] = [];
  uploads = 0;
  private run = 1;
  private claims = new Map<string, true>();
  private keys = new Set<string>();

  restart(): void {
    this.run += 1;
    this.claims.clear();
  }
  hello(): Frame {
    return { type: "hello", mac_name: "맥북", phone_id: "p", name: "Phone", vapid_public_key: "k", notifications: "on", answer: true, queue: true, attachments: true, sent_files: true, bot_talk: true, ...(this.names ? { inputs: `run-${this.run}` } : {}) };
  }
  lists(): Frame[] {
    const row = { kind: "agent", device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "quiet", wait: null, descendants_working: 0, agent_kind: "claude", title: "결제", place: null, device_label: null, changed_at_unix_ms: 1_000, session: this.session, line: null, status_code: "idle", demand: this.agent.asks ? "question" : "none", emphasized: false, holds_notification: false };
    const rows = [...(this.listed ? [row] : []), ...this.others.map((key) => ({ ...row, ...key, root_pane_id: key.pane_id }))];
    return [{ type: "agents", groups: [{ group: "seen", count: rows.length, rows }], devices: [{ device_id: "local", label: null, local: true, connected: true, needs_you: 0, working: 0 }, { device_id: "mini", label: "mini", connected: this.device, needs_you: 0, working: 0 }], interface_language: "ko", color_theme: null }, { type: "bots", agents: [], bots: [{ id: "hide", name: "Hide", conversation: { number: 90, rev: this.rev(), row: this.row() } }], rows: [], omitted: 0, asks: [], resting: false }];
  }
  rev() { return this.bot.said * 100 + this.bot.cards.length; }
  row() { return { number: 90, bot: "hide", rev: this.rev(), at_unix_ms: 1, last_at_unix_ms: 500, state: this.bot.cards ? "asking" : "idle", replies: 1, stand: `${this.bot.said}/${this.bot.cards}` }; }
  asksFrame(): Frame { return { type: "ask", device_id: "local", pane_id: "w1:p1", ask: null, asks: this.agent.asks }; }
  talk(): Frame {
    return { type: "conversation", stand: `${this.session}:${this.agent.said}`, device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", session: this.session, messages: [{ id: 1, who: "agent", text: "간단한 쪽으로 할까요?", truncated: false, at_ms: 1_000 }], before: null, running: null };
  }
  /** The names of the files one message names, or null when one of them is not whole here: hided's `attachment_lost`. */
  private named(stages: unknown): string[] | null {
    const names = ((stages ?? []) as string[]).map((stage) => this.files.get(stage));
    return names.every((name): name is string => name !== undefined) ? names : null;
  }
  /** The begun uploads it has not finished (`holds`). */
  private begun = new Map<string, string>();
  finish(): Frame[] {
    return [...this.begun].map(([stage, name]) => { this.begun.delete(stage); this.files.set(stage, name); return { type: "attach_ack", stage, done: true }; });
  }
  /** Its answer to one message of the phone's; null for one it answers with nothing. */
  read(message: Frame): Frame | null {
    if (message.type === "attach_begin" && this.full) return { type: "attach_ack", stage: message.stage, failed: "staging_full" };
    if (message.type === "attach_begin") { this.uploads += 1; this.begun.set(message.stage as string, message.name as string); return { type: "attach_ack", stage: message.stage, begun: true }; }
    if (message.type === "attach_chunk") return { type: "attach_ack", stage: message.stage, seq: message.seq };
    if (message.type === "attach_cancel") { this.begun.delete(message.stage as string); this.files.delete(message.stage as string); return { type: "attach_ack", stage: message.stage, cancelled: true }; }
    if (message.type === "attach_end") return this.holds ? this.finish().find((one) => one.stage === message.stage)! : null;
    if (message.type === "ping") return { type: "pong", id: message.id };
    if (message.type === "open") return this.talk();
    if (message.type === "input") {
      const id = message.request_id as string;
      const answer = (ok: boolean, reason: string | null) => ({ type: "input_result", request_id: id, ok, reason });
      if (this.claims.has(id)) return answer(true, null);
      if (message.known) { this.asked += 1; return { ...answer(false, "not_known"), stands: this.listed && message.stand === `${this.session}:${this.agent.said}` && message.asks === this.agent.asks }; }
      if (this.refuses) return answer(false, this.refuses);
      const names = this.named(message.stages);
      if (!names) return answer(false, "attachment_lost");
      this.claims.set(id, true);
      this.arrived.push(message.text as string);
      if (names.length > 0) this.attached.push(names);
      return answer(true, null);
    }
    if (message.type !== "bot_thread") return null;
    const call = message.call as { send?: { text: string; intent: string; known?: true; stages?: string[] }; read?: object };
    const answer = (value: object | string) => ({ type: "bot_thread_result", request_id: message.request_id, ...(typeof value === "string" ? { ok: false, code: value } : { ok: true, value }) });
    if (call.read && "before" in call.read) return answer({ row: this.row(), head: { item: 1, text: "x", files: [], at_unix_ms: 1 }, items: Array.from({ length: this.older }, (_, at) => ({ kind: "reply", id: at - this.older, text: "예전 말", at_ms: 1, files: [] })), more: false, queued: [] });
    if (call.read) return answer({ row: this.row(), head: { item: 1, text: "x", files: [], at_unix_ms: 1 }, items: [{ kind: "reply", id: 2, text: "간단한 쪽으로 할까요?", at_ms: 500, files: [] }, ...(this.bot.cards ? [{ kind: "ask", id: 9, question: "배포할까요?", choices: [], session: null, at_ms: 600, answer: null, replaced: false }] : [])], more: false, queued: [] });
    if (!call.send) return null;
    if (this.keys.has(call.send.intent)) return answer({ thread: 90 });
    if (call.send.known) { this.asked += 1; return answer("not_known"); }
    const names = this.named(call.send.stages);
    if (!names) return answer("attachment_lost");
    this.keys.add(call.send.intent);
    this.arrived.push(call.send.text);
    if (names.length > 0) this.attached.push(names);
    return answer({ thread: 90 });
  }
}

let computer: Computer;
class Link {
  static open: Link | null = null;
  readyState = 0;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  sent: Frame[] = [];
  constructor() { Link.open = this; }
  say(...frames: Frame[]): void { for (const frame of frames) this.onmessage?.({ data: JSON.stringify(frame) }); }
  send(data: string): void {
    const message = JSON.parse(data) as Frame;
    this.sent.push(message);
    if (message.type === undefined) return;
    const words = (message.type === "input" && "text" in message) || (message.type === "bot_thread" && "send" in (message.call as object) && !(message.call as { send: Frame }).send.known);
    const cut = words ? computer.cut : null;
    const answer = cut === "before" ? null : computer.read(message);
    if (cut) { computer.cut = null; queueMicrotask(() => this.lost()); }
    else if (answer) queueMicrotask(() => this.say(answer, ...(answer.type === "conversation" ? [computer.asksFrame()] : [])));
  }
  close(): void { this.readyState = 3; }
  lost(): void { this.readyState = 3; computer.files.clear(); computer.finish(); computer.files.clear(); this.onclose?.(); }
}
vi.mock("./relaySocket", () => ({ RelaySocket: Link, directMayRetry: () => undefined }));
vi.mock("./relayRuntime", async (actual) => ({ ...await actual<typeof import("./relayRuntime")>(), hostedPhone: () => true, takePairing: () => Promise.resolve(null) }));
vi.mock("./push", async (actual) => ({ ...await actual<typeof import("./push")>(), closeStaleNotifications: () => Promise.resolve(), syncPush: () => Promise.resolve(), pushConnected: () => undefined }));

const A = "a".repeat(43);
const B = "b".repeat(43);
const KEY = { device_id: "local", pane_id: "w1:p1" };
importAppFirst(() => import("./connection"));

/** One load of the phone's page on its saved computer, whose link comes up with `link()` alone. */
async function load(room = A) {
  vi.resetModules();
  vi.stubGlobal("location", { protocol: "https:", host: "app.withhide.dev", pathname: `/p/${PHONE_PROTOCOL}/`, search: `?host=${room}`, hash: "", href: `https://app.withhide.dev/p/${PHONE_PROTOCOL}/?host=${room}`, assign: vi.fn(), replace: vi.fn(), reload: vi.fn() });
  const connection = await import("./connection");
  const bots = await import("./botThreads");
  const store = await import("./store");
  const { readList } = await import("./keptStore");
  Link.open = null;
  connection.start();
  await vi.waitFor(() => expect(Link.open).not.toBeNull());
  const state = () => store.usePhone.getState();
  /** Everything on its way between the two, and the phone's own writes, have landed. */
  const settle = async () => { for (let round = 0; round < 4; round += 1) { await readList({ room, credential: "credential" }); for (let at = 0; at < 20; at += 1) await Promise.resolve(); } };
  /** Its records are read as the page opens, a moment after its link is dialled. */
  await settle();
  const link = async () => {
    if (Link.open!.readyState === 3) { Link.open = null; window.dispatchEvent(new Event("online")); await vi.waitFor(() => expect(Link.open).not.toBeNull()); }
    Link.open!.readyState = 1;
    Link.open!.onopen?.();
    Link.open!.say(computer.hello(), ...computer.lists());
    await settle();
  };
  const lose = async () => { Link.open!.lost(); await settle(); };
  return { connection, bots, store, state, settle, link, lose, close: async () => { connection.stop(); await settle(); } };
}
type Page = Awaited<ReturnType<typeof load>>;

/** The same for an agent's conversation and a bot's: open it, say words in it, and what the two buttons do. */
const TALKS = {
  session: {
    open: (page: Page) => page.connection.openDetail(KEY),
    say: (page: Page, text: string) => { page.store.setReplyDraft(KEY, { text }); return page.connection.sendMessage(text); },
    send: (page: Page, id: number) => page.connection.sendKept(id),
    back: (page: Page, id: number) => page.connection.takeKept(id),
    field: (page: Page) => page.state().replyDrafts["local|w1:p1"]?.text ?? "",
    unsent: (page: Page) => page.state().replyDrafts["local|w1:p1"]?.unsent,
    write: (page: Page, text: string) => page.store.setReplyDraft(KEY, { text }),
    moves: () => { computer.agent.said = "a2"; },
    asks: () => { computer.agent.asks = "question:7"; },
    box: "reply",
  },
  bot: {
    open: (page: Page) => { page.store.openBot("hide"); page.bots.openThreadPage(90, computer.rev(), false, true); },
    say: (page: Page, text: string) => { page.store.setBotDraft("bot:hide", { text }); return page.bots.sendBot({ kind: "talk", bot: "hide" }, text, page.state().botDrafts["bot:hide"]); },
    send: (page: Page, id: number) => page.bots.sendKeptToBot(id),
    back: (page: Page, id: number) => page.bots.takeKeptFromBot(id),
    field: (page: Page) => page.state().botDrafts["bot:hide"]?.text ?? "",
    unsent: (page: Page) => page.state().botDrafts["bot:hide"]?.unsent,
    write: (page: Page, text: string) => page.store.setBotDraft("bot:hide", { text }),
    moves: () => { computer.bot.said += 1; },
    asks: () => { computer.bot.cards = "9"; },
    box: "bot:hide",
  },
} as const;
const drawn = (page: Page) => page.state().sent.filter((one) => one.state !== "taken" && !one.shown).map((one) => [one.text, one.state]);

let page: Page;
beforeEach(() => {
  vi.stubGlobal("indexedDB", new IDBFactory());
  vi.spyOn(window.history, "replaceState").mockImplementation(() => undefined);
  computer = new Computer();
  localStorage.setItem("hide.phone.hosts.v1", JSON.stringify([A, B].map((room) => ({ room, name: "맥북", noiseKey: "n".repeat(43), credential: "credential", protocol: PHONE_PROTOCOL, lastSeen: 1 }))));
});
afterEach(async () => {
  await page.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
});

describe.each(["session", "bot"] as const)("words said to a %s", (kind) => {
  const talk = TALKS[kind];
  /** The conversation is open and read, on a link that holds. */
  const opened = async () => {
    page = await load();
    await page.link();
    talk.open(page);
    await page.settle();
  };

  it("with no link stand in its conversation and go in their order, each once, when it is back", async () => {
    await opened();
    await page.lose();
    expect([talk.say(page, "하나"), talk.say(page, "둘")]).toEqual([true, true]);
    expect([drawn(page), talk.field(page)]).toEqual([[["하나", "later"], ["둘", "later"]], ""]);
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([["하나", "둘"], []]);
  });

  it("are kept through a page closed and opened again, on a computer whose Hide restarted meanwhile too", async () => {
    await opened();
    await page.lose();
    talk.say(page, "하나");
    talk.say(page, "둘");
    await page.close();
    computer.restart();
    page = await load();
    expect(drawn(page)).toEqual([["하나", "later"], ["둘", "later"]]);
    await page.link();
    expect(computer.arrived).toEqual(["하나", "둘"]);
    // Taken, they are the computer's: another load of the page holds none.
    await page.close();
    page = await load();
    expect(page.state().sent).toEqual([]);
  });

  // The link is cut as the first goes, and the second waits behind it.
  it.each([
    ["before the computer read it", "before", false, 1],
    ["before the computer read it, the page closed", "before", true, 1],
    ["after it was written and before the answer", "after", false, 0],
    ["after it was written and before the answer, the page closed", "after", true, 0],
  ] as const)("arrive once and in order when the link is cut %s", async (_, cut, closed, asked) => {
    await opened();
    computer.cut = cut;
    talk.say(page, "하나");
    talk.say(page, "둘");
    await page.settle();
    expect(drawn(page)).toEqual([["하나", "later"], ["둘", "later"]]);
    if (closed) { await page.close(); page = await load(); }
    await page.link();
    expect([computer.arrived, drawn(page), computer.asked >= asked]).toEqual([["하나", "둘"], [], true]);
  });

  it("wait for the person once something else was said there, and go or come back as they press", async () => {
    await opened();
    await page.lose();
    for (const text of ["하나", "둘", "셋"]) talk.say(page, text);
    talk.moves();
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"], ["둘", "asks"], ["셋", "asks"]]]);
    // It is asked again after another load of the page, though nothing more was said.
    await page.close();
    page = await load();
    await page.link();
    expect(drawn(page)).toEqual([["하나", "asks"], ["둘", "asks"], ["셋", "asks"]]);
    const [first, second] = page.state().sent;
    talk.send(page, first!.id);
    await page.settle();
    expect(computer.arrived).toEqual(["하나"]);
    talk.write(page, "쓰던 말");
    talk.back(page, second!.id);
    expect([talk.field(page), drawn(page)]).toEqual(["둘\n쓰던 말", [["셋", "asks"]]]);
    // Words said now go at once: what waits for the person holds nothing up.
    talk.open(page);
    await page.settle();
    talk.say(page, "넷");
    await page.settle();
    expect(computer.arrived).toEqual(["하나", "넷"]);
  });

  it("do not go twice when nobody can say whether they arrived", async () => {
    // A computer from before it named its memory answers an unknown request the same way whatever became of it.
    computer.names = false;
    await opened();
    computer.cut = "after";
    talk.say(page, "하나");
    await page.settle();
    await page.link();
    expect([computer.arrived, computer.asked, page.state().sent.map((one) => [one.state, one.wrote])]).toEqual([["하나"], 0, [["asks", null]]]);
  });

  /** Picks a file in its box, and waits until the computer has it. */
  const pick = async (name = "a.txt") => {
    const uploads = await import("./uploads");
    uploads.addFile(uploads.reserveFile(talk.box, name, "file")!, { name, bytes: new Uint8Array(3), kind: "file", thumb: null });
    await page.settle();
  };
  /** `text` said with a file the computer has whole. */
  const sayWithFile = async (text: string) => {
    await pick();
    expect(talk.say(page, text)).toBe(true);
  };
  const filesLeft = () => page.state().files.map((file) => [file.name, file.box, file.state]);

  it.each([
    ["before the computer read it", "before"],
    ["after it was written and before the answer", "after"],
  ] as const)("take their file with them and go by themselves, each once and in order, when the link is cut %s", async (_, cut) => {
    await opened();
    await pick();
    computer.cut = cut;
    talk.say(page, "하나");
    talk.say(page, "둘");
    await page.settle();
    expect(drawn(page)).toEqual([["하나", "later"], ["둘", "later"]]);
    await page.link();
    expect([computer.arrived, computer.attached, drawn(page), filesLeft()]).toEqual([["하나", "둘"], [["a.txt"]], [], []]);
  });

  it("said with no link take the file in their box with them, and go once it is up", async () => {
    await opened();
    await pick();
    await page.lose();
    expect([talk.say(page, "하나"), drawn(page), talk.field(page)]).toEqual([true, [["하나", "later"]], ""]);
    await page.link();
    expect([computer.arrived, computer.attached, drawn(page), filesLeft()]).toEqual([["하나"], [["a.txt"]], [], []]);
  });

  it("wait for the file with all said behind, and are judged once it is up: what was said there meanwhile leaves them to the person, who sends them with it", async () => {
    await opened();
    await pick();
    await page.lose();
    talk.say(page, "하나");
    talk.say(page, "둘");
    computer.holds = false;
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "later"], ["둘", "later"]]]);
    talk.moves();
    Link.open!.say(...computer.lists(), ...computer.finish());
    await page.settle();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"], ["둘", "asks"]]]);
    talk.send(page, page.state().sent[0]!.id);
    await page.settle();
    expect([computer.arrived, computer.attached, drawn(page), filesLeft()]).toEqual([["하나"], [["a.txt"]], [["둘", "asks"]], []]);
  });

  it("wait behind the file of one said after them, so none is judged by what the others have yet to wait for", async () => {
    await opened();
    await page.lose();
    talk.say(page, "하나");
    await pick();
    talk.say(page, "둘");
    computer.holds = false;
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "later"], ["둘", "later"]]]);
    Link.open!.say(...computer.finish());
    await page.settle();
    expect([computer.arrived, computer.attached]).toEqual([["하나", "둘"], [["a.txt"]]]);
  });

  it("can be taken back while the file goes up, with it, and hold nothing else up", async () => {
    await opened();
    await pick();
    await page.lose();
    talk.say(page, "하나");
    talk.say(page, "둘");
    computer.holds = false;
    await page.link();
    talk.back(page, page.state().sent[0]!.id);
    await page.settle();
    expect([talk.field(page), filesLeft(), computer.arrived, drawn(page)]).toEqual(["하나", [["a.txt", talk.box, "uploading"]], ["둘"], []]);
  });

  it("come back with a file the computer refused, and with all said behind", async () => {
    await opened();
    await pick();
    await page.lose();
    talk.say(page, "하나");
    talk.say(page, "둘");
    computer.holds = false;
    await page.link();
    const { stage } = Link.open!.sent.findLast((one) => one.type === "attach_begin") as { stage: string };
    Link.open!.say({ type: "attach_ack", stage, failed: "staging_full" });
    await page.settle();
    expect([talk.field(page), filesLeft(), computer.arrived, page.state().sent]).toEqual(["하나\n둘", [["a.txt", talk.box, "failed"]], [], []]);
  });

  it("do not come back for a file the computer refuses while it has the message all along", async () => {
    await opened();
    computer.cut = "after";
    await sayWithFile("하나");
    talk.say(page, "둘");
    await page.settle();
    computer.full = true;
    await page.link();
    expect([computer.arrived, talk.field(page), drawn(page), filesLeft()]).toEqual([["하나", "둘"], "", [], []]);
  });

  it("come back for a file the computer refused when the person sends one that asked, and hold up nothing", async () => {
    await opened();
    await pick();
    await page.lose();
    talk.say(page, "하나");
    talk.moves();
    await page.link();
    expect(drawn(page)).toEqual([["하나", "asks"]]);
    computer.full = true;
    await page.lose();
    await page.link();
    talk.send(page, page.state().sent[0]!.id);
    await page.settle();
    expect([talk.field(page), filesLeft(), drawn(page)]).toEqual(["하나", [["a.txt", talk.box, "failed"]], []]);
  });

  it("send a file the computer let go of up again and go by themselves, once: the next time they come back with why", async () => {
    await opened();
    await pick();
    computer.files.clear();
    talk.say(page, "하나");
    await page.settle();
    expect([computer.arrived, computer.attached, computer.uploads, drawn(page)]).toEqual([["하나"], [["a.txt"]], 2, []]);
    await pick();
    // It holds none it is sent.
    vi.spyOn(computer.files, "set").mockReturnThis();
    computer.files.clear();
    talk.say(page, "둘");
    await page.settle();
    expect([computer.arrived, drawn(page), talk.field(page), talk.unsent(page)]).toEqual([["하나"], [], "둘", "attachment_lost"]);
  });

  it("say that the file is gone when the page went with it, and let nothing said behind such a message go alone", async () => {
    await opened();
    computer.cut = "before";
    await sayWithFile("이 파일은 지우지 말고");
    talk.say(page, "바로 지워");
    await page.settle();
    await page.close();
    page = await load();
    expect(drawn(page)).toEqual([["이 파일은 지우지 말고", "later"], ["바로 지워", "later"]]);
    await page.link();
    expect([computer.arrived, page.state().sent, talk.field(page), talk.unsent(page)]).toEqual([[], [], "이 파일은 지우지 말고\n바로 지워", "files_gone"]);
  });

  it("offer a message whose file is gone, and that may have arrived, to be taken back alone", async () => {
    computer.names = false;
    await opened();
    computer.cut = "before";
    await sayWithFile("이 파일은 지우지 말고");
    talk.say(page, "바로 지워");
    await page.settle();
    await page.close();
    page = await load();
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["이 파일은 지우지 말고", "asks"], ["바로 지워", "asks"]]]);
    const [first] = page.state().sent;
    talk.send(page, first!.id);
    await page.settle();
    expect(computer.arrived).toEqual([]);
    talk.back(page, first!.id);
    expect([talk.field(page), talk.unsent(page)]).toEqual(["이 파일은 지우지 말고", "files_gone"]);
  });

  it("wait for the person where only a question came, with no word said", async () => {
    await opened();
    await page.lose();
    talk.say(page, "네");
    talk.asks();
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["네", "asks"]]]);
  });

  it("wait for the person when written under a kept copy that draws no more the question that waited", async () => {
    talk.asks();
    await opened();
    page.store.setTab("missions");
    page.connection.closeDetail();
    await page.close();
    page = await load();
    talk.open(page);
    await vi.waitFor(() => expect(page.state().detail?.awaits === "copy" || page.state().botTalk?.copy === true).toBe(true));
    talk.say(page, "네");
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["네", "asks"]]]);
  });

  it("go though the one before arrived with its answer lost, as nobody said anything since", async () => {
    await opened();
    computer.cut = "after";
    talk.say(page, "하나");
    talk.say(page, "둘");
    await page.settle();
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([["하나", "둘"], []]);
  });

  it("come back to the field with why where this phone could not write them down", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    await opened();
    await page.lose();
    const broken = vi.spyOn(IDBObjectStore.prototype, "put").mockImplementation(() => { throw new DOMException("full", "QuotaExceededError"); });
    talk.say(page, "하나");
    await page.settle();
    broken.mockRestore();
    expect([page.state().sent, talk.field(page), talk.unsent(page)]).toEqual([[], "하나", "not_kept"]);
  });

  it("are left to the person when the phone cannot write that they may have left it", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    await opened();
    await page.lose();
    talk.say(page, "하나");
    await page.settle();
    const put = IDBObjectStore.prototype.put;
    vi.spyOn(IDBObjectStore.prototype, "put").mockImplementation(function (this: IDBObjectStore, value: unknown) { if (this.name === "lists") throw new DOMException("full", "QuotaExceededError"); return put.call(this, value); });
    await page.link();
    expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"]]]);
  });

  it("are let go after seven days on a page left open too, and a press on one that asked puts it back in the field", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    vi.useFakeTimers({ toFake: ["Date"], now: 1_800_000_000_000 });
    await opened();
    await page.lose();
    talk.say(page, "하나");
    talk.moves();
    await page.link();
    const [one] = page.state().sent;
    vi.setSystemTime(1_800_000_000_000 + 8 * 24 * 60 * 60_000);
    talk.send(page, one!.id);
    expect([computer.arrived, talk.field(page)]).toEqual([[], "하나"]);
    await page.lose();
    talk.say(page, "둘");
    vi.setSystemTime(1_800_000_000_000 + 16 * 24 * 60 * 60_000);
    await page.link();
    expect([computer.arrived, page.state().sent]).toEqual([[], []]);
  });

  it("wait at most eight in a conversation, and seven days", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: 1_800_000_000_000 });
    await opened();
    await page.lose();
    expect(Array.from({ length: 9 }, (_, at) => talk.say(page, `${at}`))).toEqual([...Array.from({ length: 8 }, () => true), false]);
    expect([page.state().sent.length, talk.field(page)]).toEqual([8, "8"]);
    await page.close();
    vi.setSystemTime(1_800_000_000_000 + 7 * 24 * 60 * 60_000 + 60_000);
    page = await load();
    expect(page.state().sent).toEqual([]);
  });

  it("belong to the computer they were said to: another shows none of them, and they go once it is open again", async () => {
    await opened();
    await page.lose();
    talk.say(page, "하나");
    await page.close();
    page = await load(B);
    await page.link();
    expect([computer.arrived, page.state().sent]).toEqual([[], []]);
    await page.close();
    page = await load();
    await page.link();
    expect(computer.arrived).toEqual(["하나"]);
  });
});

it("asks about words to an agent whose computer's Hide restarted as they went, and lets go of them once its record shows them", async () => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  computer.cut = "after";
  TALKS.session.say(page, "하나");
  await page.settle();
  computer.restart();
  await page.link();
  expect([computer.arrived, drawn(page), page.state().sent[0]!.wrote]).toEqual([["하나"], [["하나", "asks"]], "run-1"]);
  const talk = computer.talk();
  Link.open!.say({ ...talk, messages: [...(talk.messages as object[]), { id: 2, who: "you", text: "하나", truncated: false, at_ms: 2_000 }] });
  expect(page.state().sent).toEqual([]);
});

it("knows a message to a bot by its key though Hide restarted as it went", async () => {
  page = await load();
  await page.link();
  TALKS.bot.open(page);
  await page.settle();
  computer.cut = "after";
  TALKS.bot.say(page, "하나");
  await page.settle();
  computer.restart();
  await page.link();
  expect([computer.arrived, drawn(page)]).toEqual([["하나"], []]);
});

it("asks about words to a bot said over its older words, under which the page drew nothing it said since", async () => {
  page = await load();
  await page.link();
  TALKS.bot.open(page);
  await page.settle();
  // More read back than a page holds (200), so its newest words left it.
  computer.older = 250;
  page.bots.readThread(90, 2);
  await page.settle();
  expect(page.state().botTalk?.page?.newer).toBe(true);
  TALKS.bot.moves();
  Link.open!.say(...computer.lists());
  TALKS.bot.open(page);
  await page.settle();
  await page.lose();
  TALKS.bot.say(page, "네");
  await page.link();
  expect([computer.arrived, drawn(page)]).toEqual([[], [["네", "asks"]]]);
});

it("keeps words to an agent for the person when its pane runs another session", async () => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  await page.lose();
  TALKS.session.say(page, "하나");
  computer.session = "s2";
  await page.link();
  expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"]]]);
});

// The list comes at once and the conversation up to a second later: words are judged by what was drawn.
it.each([
  ["a copy", async () => { page.connection.closeDetail(); }, async () => { page.connection.openDetail(KEY); await vi.waitFor(() => expect(page.state().detail?.awaits).toBe("copy")); }],
  ["the screen as it was", async () => undefined, async () => undefined],
])("judges words written under %s by what it showed, not by the newer list over it", async (_, leave, back) => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  await leave();
  computer.agent = { said: "a2", asks: "question:9" };
  Link.open!.say(...computer.lists());
  await page.lose();
  await back();
  TALKS.session.say(page, "하나");
  await page.link();
  expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"]]]);
});

it("sends no file to another session that began in the pane while its files went up again", async () => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  const uploads = await import("./uploads");
  const takeFile = () => Link.open!.say({ type: "attach_ack", stage: Link.open!.sent.findLast((one) => one.type === "attach_begin")!.stage, done: true });
  uploads.addFile(uploads.reserveFile("reply", "a.txt", "file")!, { name: "a.txt", bytes: new Uint8Array(3), kind: "file", thumb: null });
  takeFile();
  computer.cut = "before";
  TALKS.session.say(page, "하나");
  await page.settle();
  computer.holds = false;
  await page.link();
  expect(page.state().sent.map((one) => one.state)).toEqual(["later"]);
  computer.session = "s2";
  Link.open!.say(...computer.lists(), ...computer.finish());
  await page.settle();
  expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"]]]);
});

it("counts no words to a pane the computer says is gone among the most that wait, and loses none to a list without their pane or a device that is away until seven days passed", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  vi.useFakeTimers({ toFake: ["Date"], now: 1_800_000_000_000 });
  const panes = ["local", "local", "mini", "mini"].map((device_id, at) => ({ device_id, pane_id: `gone-${at}` }));
  computer.others = panes;
  page = await load();
  await page.link();
  await page.lose();
  const { newSentId } = await import("./sentWords");
  const words = panes.flatMap((key) => Array.from({ length: 8 }, (_, at) => ({ id: newSentId(), requestId: `${key.pane_id}-${at}`, place: `agent:${key.device_id}|${key.pane_id}`, state: "asks" as const, line: false, stood: null, shown: false, text: `${at}`, files: [], at: Date.now() + at, after: { id: null, line: 0, at: null }, to: { kind: "agent" as const, key, draft: { text: `${at}` } } })));
  page.store.patch({ sent: words });
  page.connection.openDetail(KEY);
  expect(TALKS.session.say(page, "하나"), "32 wait").toBe(false);
  computer.others = [];
  computer.device = false;
  await page.link();
  expect(TALKS.session.say(page, "하나"), "those of the panes that are gone do not count").toBe(true);
  vi.setSystemTime(1_800_000_000_000 + 25 * 60 * 60_000);
  Link.open!.say(...computer.lists());
  const left = () => page.state().sent.filter((one) => one.state === "asks").length;
  expect(left()).toBe(32);
  vi.setSystemTime(1_800_000_000_000 + 7 * 24 * 60 * 60_000 + 1_000);
  Link.open!.say(...computer.lists());
  expect(left()).toBe(0);
});

it("waits for the agent's row before it decides, and asks where the person looks at one no list holds", async () => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  await page.lose();
  TALKS.session.say(page, "하나");
  page.connection.closeDetail();
  computer.listed = false;
  await page.link();
  expect(drawn(page)).toEqual([["하나", "later"]]);
  computer.listed = true;
  Link.open!.say(...computer.lists());
  await page.settle();
  expect(computer.arrived).toEqual(["하나"]);
  page.connection.openDetail(KEY);
  await page.settle();
  await page.lose();
  TALKS.session.say(page, "둘");
  computer.listed = false;
  await page.link();
  expect(drawn(page)).toEqual([["둘", "asks"]]);
});

it("keeps no key, choice or stop pressed with no link, and gives refused words back with why", async () => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  await page.lose();
  page.connection.sendKey("Enter");
  page.connection.sendInterrupt();
  page.connection.sendReply("ls");
  expect(page.state().sent).toEqual([]);
  TALKS.session.say(page, "하나");
  computer.refuses = "asleep";
  await page.link();
  expect([computer.arrived, page.state().sent, page.state().replyDrafts["local|w1:p1"]]).toEqual([[], [], { text: "하나", unsent: "asleep" }]);
});
