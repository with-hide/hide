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
  changed = 1_000;
  said = 500;
  listed = true;
  /** Why it refuses the next message. */
  refuses: string | null = null;
  asked = 0;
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
    const row = { kind: "agent", device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "quiet", wait: null, descendants_working: 0, agent_kind: "claude", title: "결제", place: null, device_label: null, changed_at_unix_ms: this.changed, session: this.session, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false };
    return [{ type: "agents", groups: [{ group: "seen", count: this.listed ? 1 : 0, rows: this.listed ? [row] : [] }], devices: [], interface_language: "ko", color_theme: null }, { type: "bots", agents: [], bots: [{ id: "hide", name: "Hide", conversation: { number: 90, rev: this.said, row: this.row() } }], rows: [], omitted: 0, asks: [], resting: false }];
  }
  row() { return { number: 90, bot: "hide", rev: this.said, at_unix_ms: 1, last_at_unix_ms: this.said, state: "idle", replies: 1 }; }
  talk(): Frame {
    return { type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", session: this.session, messages: [{ id: 1, who: "agent", text: "간단한 쪽으로 할까요?", truncated: false, at_ms: this.changed }], before: null, running: null };
  }
  /** Its answer to one message of the phone's; null for one it answers with nothing. */
  read(message: Frame): Frame | null {
    if (message.type === "ping") return { type: "pong", id: message.id };
    if (message.type === "open") return this.talk();
    if (message.type === "input") {
      const id = message.request_id as string;
      const answer = (ok: boolean, reason: string | null) => ({ type: "input_result", request_id: id, ok, reason });
      if (this.claims.has(id)) return answer(true, null);
      if (message.known) { this.asked += 1; return answer(false, "not_known"); }
      if (this.refuses) return answer(false, this.refuses);
      this.claims.set(id, true);
      this.arrived.push(message.text as string);
      return answer(true, null);
    }
    if (message.type !== "bot_thread") return null;
    const call = message.call as { send?: { text: string; intent: string; known?: true }; read?: object };
    const answer = (value: object | string) => ({ type: "bot_thread_result", request_id: message.request_id, ...(typeof value === "string" ? { ok: false, code: value } : { ok: true, value }) });
    if (call.read) return answer({ row: this.row(), head: { item: 1, text: "x", files: [], at_unix_ms: 1 }, items: [{ kind: "reply", id: 2, text: "간단한 쪽으로 할까요?", at_ms: this.said, files: [] }], more: false, queued: [] });
    if (!call.send) return null;
    if (this.keys.has(call.send.intent)) return answer({ thread: 90 });
    if (call.send.known) { this.asked += 1; return answer("not_known"); }
    this.keys.add(call.send.intent);
    this.arrived.push(call.send.text);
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
  constructor() { Link.open = this; }
  say(...frames: Frame[]): void { for (const frame of frames) this.onmessage?.({ data: JSON.stringify(frame) }); }
  send(data: string): void {
    const message = JSON.parse(data) as Frame;
    if (message.type === undefined) return;
    const words = (message.type === "input" && "text" in message) || (message.type === "bot_thread" && "send" in (message.call as object) && !(message.call as { send: Frame }).send.known);
    const cut = words ? computer.cut : null;
    const answer = cut === "before" ? null : computer.read(message);
    if (cut) { computer.cut = null; queueMicrotask(() => this.lost()); }
    else if (answer) queueMicrotask(() => this.say(answer));
  }
  close(): void { this.readyState = 3; }
  lost(): void { this.readyState = 3; this.onclose?.(); }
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
  const settle = async () => { await readList({ room, credential: "credential" }); for (let at = 0; at < 20; at += 1) await Promise.resolve(); };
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
    write: (page: Page, text: string) => page.store.setReplyDraft(KEY, { text }),
    moves: () => { computer.changed += 1_000; },
  },
  bot: {
    open: (page: Page) => { page.store.openBot("hide"); page.bots.openThreadPage(90, computer.said, false, true); },
    say: (page: Page, text: string) => { page.store.setBotDraft("bot:hide", { text }); return page.bots.sendBot({ kind: "talk", bot: "hide" }, text, page.state().botDrafts["bot:hide"]); },
    send: (page: Page, id: number) => page.bots.sendKeptToBot(id),
    back: (page: Page, id: number) => page.bots.takeKeptFromBot(id),
    field: (page: Page) => page.state().botDrafts["bot:hide"]?.text ?? "",
    write: (page: Page, text: string) => page.store.setBotDraft("bot:hide", { text }),
    moves: () => { computer.said += 1_000; },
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

  it("are not kept with a file: such a message comes back with it and what waited behind, once the computer says it never came", async () => {
    await opened();
    const uploads = await import("./uploads");
    const box = kind === "session" ? uploads.REPLY_BAR : "bot:hide";
    uploads.addFile(uploads.reserveFile(box, "a.txt", "file")!, { name: "a.txt", bytes: new Uint8Array(3), kind: "file", thumb: null });
    page.store.patch({ files: page.state().files.map((file) => ({ ...file, state: "ready" as const })) });
    computer.cut = "before";
    talk.say(page, "하나");
    talk.say(page, "둘");
    await page.settle();
    const kept = await (await import("./keptStore")).readList({ room: A, credential: "credential" });
    expect(kept.filter((one) => one.includes('"type":"sent"')).map((one) => (JSON.parse(one) as { message: { text: string } }).message.text)).toEqual(["둘"]);
    await page.link();
    expect([computer.arrived, talk.field(page), page.state().sent, page.state().files.map((file) => file.box)]).toEqual([[], "하나\n둘", [], [box]]);
    // With no link a message that holds one does not leave its box.
    await page.lose();
    expect([talk.say(page, "하나"), page.state().sent]).toEqual([false, []]);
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

it.each([
  ["runs another session", () => { computer.session = "s2"; }],
  ["asks something since", () => { computer.changed += 1; }],
])("keeps words to an agent for the person when its pane %s", async (_, change) => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  await page.lose();
  TALKS.session.say(page, "하나");
  change();
  await page.link();
  expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"]]]);
});

it("judges words written under a kept copy by what the copy showed, not by the newer list over it", async () => {
  page = await load();
  await page.link();
  page.connection.openDetail(KEY);
  await page.settle();
  page.connection.closeDetail();
  // The agent went on while the person looked at the list, and then the link went.
  computer.changed += 1_000;
  Link.open!.say(...computer.lists());
  await page.lose();
  page.connection.openDetail(KEY);
  await vi.waitFor(() => expect(page.state().detail?.awaits).toBe("copy"));
  TALKS.session.say(page, "하나");
  await page.link();
  expect([computer.arrived, drawn(page)]).toEqual([[], [["하나", "asks"]]]);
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
