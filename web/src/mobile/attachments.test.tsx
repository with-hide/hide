// @vitest-environment jsdom
// Files attached to a reply from the phone (docs/UI_BEHAVIOR.md, The phone app; Doop 08, 09): the `+` only on a computer whose hello
// says `attachments`, the reply's words and files leaving as one input once every file is in, and the sent files under the words as
// the desktop draws them, a photo opening large (mission-135 phone-files).
import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import type { PhoneAgent, ServerFrame } from "./protocol";
import { freshPage, importPhoneApp, pageRoot, pairOn } from "./testPage";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  // jsdom makes no object URLs; a sent photo is kept as one, as the browser keeps it.
  let made = 0;
  URL.createObjectURL = () => `blob:sent-${(made += 1)}`;
  URL.revokeObjectURL = () => undefined;
});

importPhoneApp();

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static instances: FakeSocket[] = [];
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

const listed: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "메모리 사용량 측정", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false };

async function openDetail(hello: Partial<Extract<ServerFrame, { type: "hello" }>>) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const uploads = await import("./uploads");
  const container = document.createElement("div");
  const root = pageRoot(container);
  await pairOn(connection);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", answer: true, ...hello });
  await serve({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...listed }] }], devices: [], interface_language: "en", color_theme: null });
  await act(async () => root.render(<App />));
  // Its row stands in 쉬는 중, on the 에이전트 tab (mission-131).
  await act(async () => container.querySelector<HTMLElement>('[data-phone-tab="agents"]')!.click());
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  const field = () => container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!;
  const type = (text: string) =>
    act(async () => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field(), text);
      field().dispatchEvent(new Event("input", { bubbles: true }));
    });
  const submit = () => act(async () => field().form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
  const of = (type: string) => socket.sent.filter((message) => message.type === type);
  const send = () => container.querySelector<HTMLButtonElement>("[data-phone-send]")!;
  return { container, serve, type, submit, of, send, uploads, unmount: () => act(async () => root.unmount()) };
}

// The conversation is the desktop's (`ThreadView`), which draws the rows its viewport reaches: a test window lays out none, so
// it is given one, as the desktop's conversation tests give it.
beforeEach(() => {
  watchResizes();
  layOutConversation();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("offers no + on a computer before attachments, whose reply bar stays as it was", async () => {
  const { container, unmount } = await openDetail({});
  try {
    expect(container.querySelector("[data-phone-reply]")).not.toBeNull();
    expect(container.querySelector("[data-phone-attach]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("sends the words and the files as one input once every file is in, and draws the sent files over the bubble", async () => {
  const { container, serve, type, submit, of, send, uploads, unmount } = await openDetail({ attachments: true });
  try {
    expect(container.querySelector("[data-phone-attach]")!.getAttribute("aria-label")).toBe("Attach files");
    const photo = uploads.reserveFile(uploads.REPLY_BAR, "IMG_0001.jpg", "photo")!;
    await act(async () => uploads.addFile(photo, { name: "IMG_0001.jpg", bytes: new Uint8Array([1, 2, 3]), kind: "photo", thumb: "data:image/jpeg;base64,AA==" }));
    const log = uploads.reserveFile(uploads.REPLY_BAR, "holder.log", "file")!;
    await act(async () => uploads.addFile(log, { name: "holder.log", bytes: new TextEncoder().encode("busy 248 MB"), kind: "file", thumb: null }));
    expect(container.querySelectorAll("[data-phone-attached]")).toHaveLength(2);
    // Only the file in front uploads; send waits for both.
    const [shot] = of("attach_begin") as { stage: string }[];
    await type("어제 잰 화면이랑 오늘 holder 로그야.");
    expect(send().disabled).toBe(true);
    await serve({ type: "attach_ack", stage: shot!.stage, done: true });
    const logStage = (of("attach_begin")[1] as { stage: string }).stage;
    await serve({ type: "attach_ack", stage: logStage, done: true });
    expect(send().disabled).toBe(false);
    await submit();
    expect(of("input")).toEqual([expect.objectContaining({ text: "어제 잰 화면이랑 오늘 holder 로그야.", stages: [shot!.stage, logStage] })]);

    // A file picked while the reply is on its way is not the reply's: it stays on the bar once the reply lands.
    const later = uploads.reserveFile(uploads.REPLY_BAR, "later.log", "file")!;
    await act(async () => uploads.addFile(later, { name: "later.log", bytes: new Uint8Array([4]), kind: "file", thumb: null }));
    const requestId = (of("input")[0] as { request_id: string }).request_id;
    await serve({ type: "input_result", request_id: requestId, ok: true, reason: null });
    expect([...container.querySelectorAll("[data-phone-attached]")].map((file) => file.textContent)).toEqual([expect.stringContaining("later.log")]);
    const folder = "/Users/me/.hide/state/attachments";
    await serve({
      type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null,
      messages: [{ id: 1, who: "you", text: `"${folder}/${shot!.stage}-IMG_0001.jpg" "${folder}/${logStage}-holder.log" 어제 잰 화면이랑 오늘 holder 로그야.`, truncated: false, at_ms: Date.now() }],
    });
    // The desktop's sent files: the photo at once from the bytes this phone sent, a press that opens it large; the log its chip.
    const bubble = container.querySelector<HTMLElement>('[data-desk-thread-line="user"]')!;
    expect(bubble.querySelector<HTMLImageElement>('[data-desk-attachment-open="IMG_0001.jpg"] img')!.src).toMatch(/^blob:/);
    expect(bubble.querySelector('[data-desk-attachment-kind="file"] [aria-label="holder.log"]')).not.toBeNull();
    expect(bubble.querySelector('[aria-label="later.log"]')).toBeNull();
    await act(async () => bubble.querySelector<HTMLElement>('[data-desk-attachment-open="IMG_0001.jpg"]')!.click());
    expect(document.querySelector<HTMLImageElement>("[data-image-preview] img")!.src).toMatch(/^blob:/);
    await act(async () => document.querySelector<HTMLElement>('[data-image-preview] button[aria-label="Close"]')!.click());
    expect(document.querySelector("[data-image-preview]")).toBeNull();
    expect(bubble.querySelector("p")!.textContent).toBe("어제 잰 화면이랑 오늘 holder 로그야.");
  } finally {
    await unmount();
  }
});

/** Picks `count` made-up files on the reply bar and answers each one's upload; their stages in the order picked. */
async function uploadAll({ serve, of, uploads }: Pick<Awaited<ReturnType<typeof openDetail>>, "serve" | "of" | "uploads">, count: number): Promise<string[]> {
  await act(async () => {
    for (let index = 0; index < count; index += 1) uploads.addFile(uploads.reserveFile(uploads.REPLY_BAR, `${index}.txt`, "file")!, { name: `${index}.txt`, bytes: new Uint8Array([index]), kind: "file", thumb: null });
  });
  for (let index = 0; index < count; index += 1) await serve({ type: "attach_ack", stage: (of("attach_begin")[index] as { stage: string }).stage, done: true });
  return (of("attach_begin") as { stage: string; name: string }[]).map((begin) => begin.stage);
}

it("sends twenty files as one reply to a computer that takes them", async () => {
  const page = await openDetail({ attachments: true, max_files: 64 });
  try {
    const stages = await uploadAll(page, 20);
    await page.type("순서대로 봐 줘");
    await page.submit();
    expect(page.of("input")).toEqual([expect.objectContaining({ text: "순서대로 봐 줘", stages })]);
  } finally {
    await page.unmount();
  }
});

it("sends twenty files to a computer that takes eight as replies one behind the other, and gives back only what one it refused left", async () => {
  const page = await openDetail({ attachments: true });
  const { container, serve, type, submit, of, send, unmount } = page;
  const answer = (at: number, ok: boolean, reason: string | null = null) => serve({ type: "input_result", request_id: (of("input")[at] as { request_id: string }).request_id, ok, reason });
  try {
    const stages = await uploadAll(page, 20);
    await type("순서대로 봐 줘");
    await submit();
    // The next goes once the one before it was taken.
    expect(of("input")).toEqual([expect.objectContaining({ text: "순서대로 봐 줘", stages: stages.slice(0, 8) })]);
    expect(container.querySelectorAll("[data-phone-attached]")).toHaveLength(0);
    await answer(0, true);
    expect(of("input")[1]).toEqual(expect.objectContaining({ text: "", stages: stages.slice(8, 16) }));
    await answer(1, false, "queue_files_full");
    expect([...container.querySelectorAll("[data-phone-attached]")].map((file) => file.textContent)).toEqual(Array.from({ length: 12 }, (_, index) => expect.stringContaining(`${index + 8}.txt`)));
    expect(send().disabled).toBe(false);
    await submit();
    expect(of("input")[2]).toEqual(expect.objectContaining({ text: "", stages: stages.slice(8, 16) }));
    await answer(2, true);
    expect(of("input")[3]).toEqual(expect.objectContaining({ text: "", stages: stages.slice(16) }));
    await answer(3, true);
    expect(container.querySelectorAll("[data-phone-attached]")).toHaveLength(0);
    expect(of("input")).toHaveLength(4);
  } finally {
    await unmount();
  }
});

it("keeps what is past the waiting line's files on the phone while the agent works, and sends it by itself once the line has room", async () => {
  const page = await openDetail({ attachments: true, queue: true });
  const { container, serve, type, submit, of, unmount } = page;
  const answer = (at: number, queued: boolean) => serve({ type: "input_result", request_id: (of("input")[at] as { request_id: string }).request_id, ok: true, reason: null, queued });
  const line = (files: string[]) => serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: files.length > 0 ? { state: "waiting", lines: [{ id: 1, text: "", files, sending: false }], max: 8, full: false } : null });
  const names = (from: number, to: number) => Array.from({ length: to - from }, (_, index) => `${from + index}.txt`);
  try {
    const stages = await uploadAll(page, 20);
    await type("순서대로 봐 줘");
    await submit();
    await answer(0, false);
    // Said after the files, so it goes after them.
    await type("다 보면 알려 줘");
    await submit();
    expect(of("input")).toHaveLength(2);
    await answer(1, true);
    expect(of("input")).toHaveLength(2);
    await line(names(8, 16));
    expect(of("input")).toHaveLength(2);
    // The agent rested and took the line: no press sends the rest.
    await line([]);
    expect(of("input")[2]).toEqual(expect.objectContaining({ text: "", stages: stages.slice(16) }));
    await answer(2, true);
    expect(of("input")[3]).toEqual(expect.objectContaining({ text: "다 보면 알려 줘" }));
    expect(container.querySelectorAll("[data-phone-attached]")).toHaveLength(0);
  } finally {
    await unmount();
  }
});

it("sends sixty-five files to an older computer from one press, past the eight messages it keeps for a conversation", async () => {
  const page = await openDetail({ attachments: true });
  const { container, serve, submit, of, unmount } = page;
  try {
    const stages = await uploadAll(page, 65);
    await submit();
    expect(container.querySelectorAll("[data-phone-attached]")).toHaveLength(0);
    for (let at = 0; at < 9; at += 1) await serve({ type: "input_result", request_id: (of("input")[at] as { request_id: string }).request_id, ok: true, reason: null });
    expect((of("input") as unknown as { stages: string[] }[]).flatMap((input) => input.stages)).toEqual(stages);
  } finally {
    await unmount();
  }
});

it("sends a reply whose answer was lost under the same request again, though more files follow it", async () => {
  const page = await openDetail({ attachments: true });
  const { serve, type, submit, of, unmount } = page;
  try {
    const stages = await uploadAll(page, 20);
    await type("순서대로 봐 줘");
    await submit();
    const [first] = of("input") as unknown as { request_id: string }[];
    await serve({ type: "input_result", request_id: first!.request_id, ok: false, reason: "uncertain" });
    await submit();
    expect(of("input")).toHaveLength(2);
    expect(of("input")[1]).toEqual(expect.objectContaining({ request_id: first!.request_id, text: "순서대로 봐 줘", stages: stages.slice(0, 8) }));
  } finally {
    await unmount();
  }
});

it("sends every file of a reply typed over the terminal, each message once the one before was taken and no files wait in the line", async () => {
  const page = await openDetail({ attachments: true, queue: true });
  const { container, serve, type, submit, of, unmount } = page;
  const answer = (at: number, queued: boolean) => serve({ type: "input_result", request_id: (of("input")[at] as { request_id: string }).request_id, ok: true, reason: null, queued });
  try {
    await act(async () => container.querySelector<HTMLElement>('[data-phone-view="terminal"]')!.click());
    const stages = await uploadAll(page, 20);
    await type("순서대로 봐 줘");
    await submit();
    expect(of("input")).toHaveLength(1);
    await answer(0, false);
    expect(of("input")).toHaveLength(2);
    await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [{ id: 1, text: "", files: ["8.txt"], sending: false }], max: 8, full: false } });
    await answer(1, true);
    expect(of("input")).toHaveLength(2);
    await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: null });
    await answer(2, false);
    expect((of("input") as unknown as { stages: string[] }[]).flatMap((input) => input.stages)).toEqual(stages);
    expect((of("input") as unknown as { text: string }[]).map((input) => input.text)).toEqual(["순서대로 봐 줘", "", ""]);
    expect(container.querySelectorAll("[data-phone-attached]")).toHaveLength(0);
  } finally {
    await unmount();
  }
});

it("offers the same + on a page the agent opened, sending a photo and a log with the page's name in front (Doop 11)", async () => {
  const { container, serve, type, submit, of, uploads, unmount } = await openDetail({ attachments: true });
  try {
    const name = "install-guide-mockup.html";
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: [{ id: "v1", kind: "html", name, unseen: true, at: Date.now() }], omitted: 0 });
    const connection = await import("./connection");
    await act(async () => connection.setTab("looks"));
    await act(async () => container.querySelector<HTMLElement>('[data-phone-look="v1"]')!.click());
    expect(container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!.placeholder).toBe("Reply about this page");
    expect(container.querySelector("[data-phone-attach]")!.getAttribute("aria-label")).toBe("Attach files");
    const photo = uploads.reserveFile(uploads.REPLY_BAR, "IMG_0002.jpg", "photo")!;
    await act(async () => uploads.addFile(photo, { name: "IMG_0002.jpg", bytes: new Uint8Array([1, 2, 3]), kind: "photo", thumb: "data:image/jpeg;base64,AA==" }));
    const log = uploads.reserveFile(uploads.REPLY_BAR, "build.log", "file")!;
    await act(async () => uploads.addFile(log, { name: "build.log", bytes: new TextEncoder().encode("ok"), kind: "file", thumb: null }));
    expect(container.querySelectorAll("[data-phone-attached]")).toHaveLength(2);
    const shot = (of("attach_begin")[0] as { stage: string }).stage;
    await serve({ type: "attach_ack", stage: shot, done: true });
    const logStage = (of("attach_begin")[1] as { stage: string }).stage;
    await serve({ type: "attach_ack", stage: logStage, done: true });
    await type("이 단계 순서가 이상해");
    await submit();
    expect(of("input")).toEqual([expect.objectContaining({ text: `[${name}] 이 단계 순서가 이상해`, stages: [shot, logStage] })]);
  } finally {
    await unmount();
  }
});

it("draws a photo the agent took in as an image over the message that names its upload, an image with no path as a photo with no name, and a photo sent alone with no bubble", async () => {
  const { container, serve, type, submit, of, uploads, unmount } = await openDetail({ attachments: true });
  try {
    const at = Date.now();
    const said = (id: number, who: "you" | "agent", text: string, images = 0, files: string[] = []) => ({
      id, who, text, truncated: false, at_ms: at + id, ...(images > 0 ? { images } : {}), ...(files.length > 0 ? { files } : {}),
    });
    const conversation = (mode: "reset" | "append", ...messages: ReturnType<typeof said>[]) =>
      serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode, before: null, running: null, messages });
    const reply = async (name: string, words: string) => {
      const photo = uploads.reserveFile(uploads.REPLY_BAR, name, "photo")!;
      await act(async () => uploads.addFile(photo, { name, bytes: new Uint8Array([1, 2, 3]), kind: "photo", thumb: "data:image/jpeg;base64,AA==" }));
      const stage = (of("attach_begin").at(-1) as { stage: string }).stage;
      await serve({ type: "attach_ack", stage, done: true });
      await type(words);
      await submit();
      const requestId = (of("input").at(-1) as { request_id: string }).request_id;
      await serve({ type: "input_result", request_id: requestId, ok: true, reason: null });
      return stage;
    };
    await conversation("reset", said(100, "agent", "버퍼를 줄였어요"));
    const first = await reply("IMG_0001.jpg", "확인해줘");
    // The agent took the photo in as an image and recorded its path beside the words; later the same words come with a photo whose
    // path no record kept, and a photo pasted on the computer stands alone.
    await conversation("append", said(200, "you", "확인해줘", 1, [`${first}-IMG_0001.jpg`]), said(300, "agent", "봤어요"), said(400, "you", "확인해줘", 1), said(500, "you", "", 1));
    const mine = () => [...container.querySelectorAll<HTMLElement>('[data-desk-thread-line="user"]')];
    const drawn = (message: HTMLElement) => [
      message.querySelector("p")?.textContent ?? null,
      message.querySelectorAll('[data-desk-attachment-kind="image"]').length,
      [...message.querySelectorAll('[data-desk-attachment-kind="file"] [role="img"]')].map((chip) => chip.getAttribute("aria-label")),
    ];
    expect(mine().map(drawn)).toEqual([
      ["확인해줘", 1, []],
      ["확인해줘", 0, ["Image"]],
      [null, 0, ["Image"]],
    ]);

    const second = await reply("IMG_0002.jpg", "");
    await conversation("append", said(600, "you", "", 1, [`${second}-IMG_0002.jpg`]));
    const alone = mine().at(-1)!;
    expect(alone.querySelector<HTMLImageElement>('[data-desk-attachment-open="IMG_0002.jpg"] img')!.src).toMatch(/^blob:/);
    expect(alone.querySelector("p")).toBeNull();

    // A log the agent recorded beside no words and no image stands as its chip alone.
    await conversation("append", said(700, "you", "", 0, ["holder.log"]));
    const onlyLog = mine().at(-1)!;
    expect(onlyLog.querySelector('[data-desk-attachment-kind="file"] [aria-label="holder.log"]')).not.toBeNull();
    expect(onlyLog.querySelector("p")).toBeNull();
  } finally {
    await unmount();
  }
});

// mission-135 phone-files: a picture another screen sent stands under the operator's words as the desktop draws it, read back by
// the name Hide kept it under from the computer, and opens large; a computer before it is asked for none.
it("reads a picture another screen sent by its stored name, and opens it large", async () => {
  const stored = "01234567-0123-4123-8123-0123456789ab-0-desk.png";
  const message = { id: 1, who: "you" as const, text: `"/Users/me/.hide/state/attachments/${stored}" 이거 봐 줘.`, truncated: false, at_ms: Date.now() };
  for (const sends of [false, true]) {
    const { container, serve, of, unmount } = await openDetail({ attachments: true, ...(sends ? { sent_files: true } : {}) });
    try {
      await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null, messages: [message] });
      const bubble = () => container.querySelector<HTMLElement>('[data-desk-thread-line="user"]')!;
      expect(bubble().querySelector('[role="img"][aria-label="desk.png"]'), "its name while it is read").not.toBeNull();
      if (!sends) {
        expect(of("still_open")).toEqual([]);
        continue;
      }
      expect(of("still_open")).toEqual([{ type: "still_open", request_id: expect.any(String), sent: stored }]);
      const request = (of("still_open")[0] as { request_id: string }).request_id;
      const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2];
      await serve({ type: "look_head", request_id: request, view_id: stored, mode: "image", size: png.length, total: png.length, truncated: false, chunks: 1 });
      await serve({ type: "look_chunk", request_id: request, seq: 0, data: btoa(String.fromCharCode(...png)) });
      await serve({ type: "look_end", request_id: request, view_id: stored });
      await act(async () => bubble().querySelector<HTMLElement>('[data-desk-attachment-open="desk.png"]')!.click());
      expect(document.querySelector<HTMLImageElement>("[data-image-preview] img")!.src).toMatch(/^blob:/);
    } finally {
      await unmount();
    }
  }
});

// A picture pasted into the agent's own input is in the session's record alone, whose bytes a message leaves on the computer.
it("reads a picture only the record holds by the name its message came with, and leaves one with no name its mark", async () => {
  const { container, serve, of, unmount } = await openDetail({ attachments: true, sent_files: true });
  const said = (id: number, content: Record<string, unknown>) => ({ id, update: { sessionUpdate: "user_message_chunk", messageId: `m${Math.floor(id)}`, content, _meta: { hide: { at_ms: Date.now() } } } });
  const picture = "0123456789abcdef01234567";
  try {
    await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null, parts: {}, sessions: {}, updates: [
      said(1, { type: "text", text: "An older computer's" }), said(1.5, { type: "image", mimeType: "image/png", data: "" }),
      said(2, { type: "text", text: "이 화면 봐 줘" }), said(2.5, { type: "image", mimeType: "image/png", data: "", _meta: { hide: { picture } } }),
    ] } as ServerFrame);
    const [older, pasted] = [...container.querySelectorAll<HTMLElement>('[data-desk-thread-line="user"]')];
    expect(of("still_open")).toEqual([{ type: "still_open", request_id: expect.any(String), picture }]);
    const request = (of("still_open")[0] as { request_id: string }).request_id;
    const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2];
    await serve({ type: "look_head", request_id: request, view_id: picture, mode: "image", size: png.length, total: png.length, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id: request, seq: 0, data: btoa(String.fromCharCode(...png)) });
    await serve({ type: "look_end", request_id: request, view_id: picture });
    expect(older!.querySelector("img")).toBeNull();
    expect(pasted!.querySelector("img")!.src).toMatch(/^blob:/);
    await act(async () => pasted!.querySelector<HTMLElement>("[data-desk-thread-image-open]")!.click());
    expect(document.querySelector<HTMLImageElement>("[data-image-preview] img")!.src).toMatch(/^blob:/);
  } finally {
    await unmount();
  }
});

// mission-135 tray-phone: a file the operator sent that is not a picture opens in the full-screen viewer a View opens in, read by
// the name Hide kept it under and nothing else; back returns to the conversation. A computer before it is asked for nothing.
it("opens a sent file that is not a picture full screen by its stored name, and goes back to the conversation", async () => {
  const stored = "01234567-0123-4123-8123-0123456789ab-0-notes.md";
  const message = { id: 1, who: "you" as const, text: `"/Users/me/.hide/state/attachments/${stored}" 이거 읽어 줘.`, truncated: false, at_ms: Date.now() };
  for (const sends of [false, true]) {
    const { container, serve, of, unmount } = await openDetail({ attachments: true, ...(sends ? { sent_files: true } : {}) });
    try {
      await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null, messages: [message] });
      const chip = () => container.querySelector<HTMLElement>('[data-desk-thread-line="user"] [data-desk-attachment-open="notes.md"]');
      if (!sends) {
        expect(chip(), "its name alone").toBeNull();
        continue;
      }
      await act(async () => chip()!.click());
      expect(of("still_open")).toEqual([{ type: "still_open", request_id: expect.any(String), sent: stored }]);
      expect(container.querySelector("[data-phone-sent-file]")!.getAttribute("data-phone-sent-file")).toBe(stored);
      const request = (of("still_open")[0] as { request_id: string }).request_id;
      const text = "# 메모\n\n다시 봐 줘";
      const bytes = new TextEncoder().encode(text);
      await serve({ type: "look_head", request_id: request, view_id: stored, mode: "markdown", size: bytes.length, total: bytes.length, truncated: false, chunks: 1 });
      await serve({ type: "look_chunk", request_id: request, seq: 0, data: btoa(String.fromCharCode(...bytes)) });
      await serve({ type: "look_end", request_id: request, view_id: stored });
      expect(container.querySelector("[data-phone-sent-file]")!.textContent).toContain("다시 봐 줘");
      expect(container.querySelector("[data-phone-viewing]")!.getAttribute("data-phone-viewing")).toBe("notes.md");
      await act(async () => container.querySelector<HTMLElement>('[data-phone-sent-file] [data-phone-back="sent"]')!.click());
      expect(container.querySelector("[data-phone-sent-file]")).toBeNull();
    } finally {
      await unmount();
    }
  }
});

/** The computer's catalog with one place, which takes files as `files` says; undefined is a computer whose starts take none. */
const startCatalog = (files?: boolean): ServerFrame => ({
  type: "start_catalog",
  targets: [{ id: "c1", device_id: "studio", place: "shop · main", project: "shop", project_id: "p1", branch: "main", main: true, device_label: "studio", connected: true, ...(files === undefined ? {} : { files }) }],
  core_platform: "macos aarch64",
  kinds: [{ id: "claude", models: ["opus"] }],
  remembered: { kind: null, models: {} },
});
const inSheet = <E extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<E>(`[data-phone-start-sheet] ${selector}`);
const pressIn = (selector: string) => act(async () => inSheet(selector)!.click());

async function openStart(files?: boolean) {
  const phone = await openDetail({ attachments: true });
  const connection = await import("./connection");
  await act(async () => connection.openStartSheet());
  await phone.serve(startCatalog(files));
  return { ...phone, connection };
}

it("starts an agent with the files picked in the start sheet once they are in, keeps them through a refusal and a lost upload, and lets them go once it started", async () => {
  const { serve, of, uploads, connection, unmount } = await openStart(true);
  try {
    expect(inSheet<HTMLButtonElement>("[data-phone-attach]")!.disabled).toBe(false);
    // Another box's file is no start's.
    const other = uploads.reserveFile(uploads.REPLY_BAR, "reply.log", "file")!;
    const shot = uploads.reserveFile(uploads.START_BOX, "IMG_0001.jpg", "photo")!;
    await act(async () => uploads.addFile(shot, { name: "IMG_0001.jpg", bytes: new Uint8Array([1, 2, 3]), kind: "photo", thumb: "data:image/jpeg;base64,AA==" }));
    const submit = () => inSheet<HTMLButtonElement>("[data-phone-start-submit]")!;
    expect(submit().disabled).toBe(true);
    const stages = () => (of("attach_begin") as { stage: string }[]).map((frame) => frame.stage);
    await serve({ type: "attach_ack", stage: stages()[0]!, done: true });
    // The file alone is an instruction, as it is a reply.
    expect(submit().disabled).toBe(false);
    await act(async () => connection.editStartSheet({ text: "이 화면처럼 고쳐 줘" }));
    await pressIn("[data-phone-start-submit]");
    const [first] = of("start_agent") as { request_id: string }[];
    expect(first).toMatchObject({ text: "이 화면처럼 고쳐 줘", stages: [stages()[0]] });
    expect(inSheet<HTMLButtonElement>("[data-phone-attach]")!.disabled).toBe(true);

    await serve({ type: "start_result", request_id: first!.request_id, ok: false, reason: "task_operation.busy" });
    expect(inSheet("[data-phone-attached]")!.dataset.phoneAttached).toBe("ready");
    await pressIn("[data-phone-start-submit]");
    const second = of("start_agent")[1] as { request_id: string };
    // The computer let the file go with a connection: it goes up again and the start waits for it.
    await serve({ type: "start_result", request_id: second.request_id, ok: false, reason: "attachment_lost" });
    expect(inSheet("[data-phone-attached]")!.dataset.phoneAttached).toBe("uploading");
    expect(inSheet("[data-phone-start-error]")!.textContent).toContain("The files are uploading again");
    expect(submit().disabled).toBe(true);
    await serve({ type: "attach_ack", stage: stages()[1]!, done: true });
    await pressIn("[data-phone-start-submit]");
    const third = of("start_agent")[2] as { request_id: string; stages: string[] };
    expect(third.stages).toEqual([stages()[1]]);
    await serve({ type: "start_result", request_id: third.request_id, ok: true, reason: null, device_id: "local", pane_id: "w1:p1" });
    const { usePhone } = await import("./store");
    expect(usePhone.getState().files.map((file) => file.id)).toEqual([other]);
  } finally {
    await unmount();
  }
});

it("draws no + in the start sheet for a computer whose starts take no file, and says why where a place takes none", async () => {
  const { serve, of, uploads, connection, unmount } = await openStart();
  try {
    expect(inSheet("[data-phone-attach]")).toBeNull();
    expect(inSheet("[data-phone-start-no-files]")).toBeNull();
    // It starts as before, with no field that computer does not know.
    await act(async () => connection.editStartSheet({ text: "go" }));
    await pressIn("[data-phone-start-submit]");
    const [plain] = of("start_agent") as { request_id: string }[];
    expect(plain).not.toHaveProperty("stages");
    await serve({ type: "start_result", request_id: plain!.request_id, ok: false, reason: "task_operation.busy" });

    await serve(startCatalog(false));
    expect(inSheet<HTMLButtonElement>("[data-phone-attach]")!.disabled).toBe(true);
    expect(inSheet("[data-phone-start-no-files]")!.textContent).toBe("Files can't be attached from the phone for studio");
    // A file picked for another place is never left behind by a start here.
    const shot = uploads.reserveFile(uploads.START_BOX, "a.log", "file")!;
    await act(async () => uploads.addFile(shot, { name: "a.log", bytes: new Uint8Array([1]), kind: "file", thumb: null }));
    await serve({ type: "attach_ack", stage: (of("attach_begin")[0] as { stage: string }).stage, done: true });
    expect(inSheet<HTMLButtonElement>("[data-phone-start-submit]")!.disabled).toBe(true);
    await serve(startCatalog(true));
    expect(inSheet<HTMLButtonElement>("[data-phone-start-submit]")!.disabled).toBe(false);
  } finally {
    await unmount();
  }
});

// docs/ui-behavior/voice-input.md, On the phone: an agent's reply field and the start sheet dictate as a bot's box does.
it("dictates into an agent's reply and the start sheet after what is written, sends nothing, and offers no microphone to a terminal or an app without its own recognizer", async () => {
  const { installOwnVoice } = await import("../voice/onDevice");
  const { container, serve, submit, type, of, connection, unmount } = await openStart(true);
  let final = "";
  const install = () => installOwnVoice({ system: "ios", both: async () => true, start: async () => ({ onDevice: true }), stop: async () => final, cancel: async () => undefined, listen: () => () => undefined }, () => "en-US");
  let uninstall = () => undefined as void;
  try {
    expect(document.querySelector("[data-voice-button]")).toBeNull();
    uninstall = install();
    await type("Fine.");
    await act(async () => connection.editStartSheet({ text: "Look at" }));
    const speak = async (within: ParentNode, words: string) => {
      await act(async () => within.querySelector<HTMLElement>("[data-voice-button]")!.click());
      expect(within.querySelector('[data-voice-bar="listening"]')).not.toBeNull();
      final = words;
      await act(async () => within.querySelector<HTMLElement>("[data-voice-stop]")!.click());
    };
    await speak(container, "Check the copy too");
    expect(container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!.value).toBe("Fine. Check the copy too");
    await speak(inSheet("[data-phone-sheet-side]")!, "the login");
    expect(inSheet<HTMLTextAreaElement>("[data-phone-start-text]")!.value).toBe("Look at the login");
    expect([...of("input"), ...of("start_agent")]).toEqual([]);
    // The words leave the box as they are sent, so the next ones can be spoken meanwhile; refused, they come back.
    await submit();
    expect(container.querySelector<HTMLButtonElement>("[data-voice-button]")!.disabled).toBe(false);
    expect(container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!.value).toBe("");
    await serve({ type: "input_result", request_id: (of("input")[0] as { request_id: string }).request_id, ok: false, reason: "asleep" });
    expect(container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!.value).toBe("Fine. Check the copy too");
    await pressIn("[data-phone-start-submit]");
    expect(inSheet<HTMLButtonElement>("[data-voice-button]")!.disabled).toBe(true);
    // Cancelled, the words stay as they were.
    await act(async () => container.querySelector<HTMLElement>("[data-voice-button]")!.click());
    await act(async () => container.querySelector<HTMLElement>("[data-voice-cancel]")!.click());
    expect(container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!.value).toBe("Fine. Check the copy too");
    await act(async () => container.querySelector<HTMLElement>('[data-phone-view="terminal"]')!.click());
    expect(container.querySelector("[data-phone-reply]")).not.toBeNull();
    expect(container.querySelector("[data-voice-button]")).toBeNull();
  } finally {
    uninstall();
    await unmount();
  }
});
