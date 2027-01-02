// A real Noise responder behind a local byte-forwarding relay. The device's
// application is a fixture; every browser crypto byte goes through the shared Rust crate.
import { expect, test as base, type Locator, type Page } from "@playwright/test";
import { spawn } from "node:child_process";
import { createECDH } from "node:crypto";
import { createServer } from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { WebSocketServer, WebSocket } from "ws";
import { fixtureExecutable } from "./platform-fixture.ts";
import { ownUntilWorkerExit } from "./worker-owned.ts";
import { servePhoneDist } from "./loopback-relay.ts";
import { PHONE_PROTOCOL } from "../src/mobile/phoneVersion";
import type { BotSelect, LookHead, LookPageReason, LookResultState, LookRow, PhoneAgent, PhoneFileWire, ServerFrame } from "../src/mobile/protocol";
import { MADE, MADE_PR, botRoom } from "./phone-bot-room-fixture.ts";
import { pr, project as prProject } from "../src/mobile/prFixture";

/** The fixture's own chunk and its chunks ahead of the last ack: what the phone is shown to handle is many chunks, confirmed one
 * by one, whatever size and pace hided picks (`hided/src/mobile/looks.rs` holds and tests its own). */
export const LOOK_CHUNK = 30_000;
const LOOK_WINDOW = 3;
/** A View the fixture's agent opened: bytes sent in chunks, a change list whose every file answers with `hunks`, or a `look_result` state alone (a page's with its address and why). */
export type FixtureLook = { id: string; kind: LookRow["kind"]; name: string } & ({ mode: LookHead["mode"]; bytes: Buffer } | { changes: Omit<Extract<ServerFrame, { type: "look_changes" }>, "type" | "request_id" | "view_id">; hunks: string } | { result: LookResultState; url?: string; reason?: LookPageReason });

/** The tray's agent (mission-135 tray-phone): the question its session asks, a child session and a subagent still running. */
const TRAY_AGENT: Partial<PhoneAgent> = {
  open_asks: [{ id: "q-1", text: "릴리즈 노트에 새 단축키도 넣을까요?", at_unix_ms: Date.now() - 4 * 60_000, quote: "새 단축키도 릴리즈 노트에 넣을까요?" }],
  children_working: 1,
  children: [{ ...({} as PhoneAgent), device_id: "local", pane_id: "pane-tray-child", root_pane_id: "pane-one", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "codex", title: "단축키 목록 정리", place: null, device_label: null, changed_at_unix_ms: Date.now() - 3 * 60_000, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false, working: true, turn: { phase: "working", started_at_unix_ms: Date.now() - 3 * 60_000, left: { background: 0, children: 0, subagents: 0 } } }],
  subagents: 1,
  subagent_rows: [{ id: "a-1", kind: "Explore", task: "이전 릴리즈 노트 형식 찾기", started_unix_ms: Date.now() - 2 * 60_000 }],
  turn: { phase: "working", started_at_unix_ms: Date.now() - 6 * 60_000, left: { background: 0, children: 0, subagents: 0 } },
};

/** The two Views the tray's agent opened that are not looked at yet. */
const TRAY_VIEWS = (): LookRow[] => [
  { id: "v-notes", kind: "doc", name: "release-notes.md", unseen: true, at: Date.now() - 60_000 },
  { id: "v-shot", kind: "image", name: "shortcut-sheet.png", unseen: true, at: Date.now() - 2 * 60_000 },
];

/** How far a phone's conversation stands from its end, which its box counts from (`EndScroller`). */
export const fromEnd = (scroller: Locator) => scroller.evaluate((element) => Math.round(0 - element.scrollTop));

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
type Reply = { qr?: string; frames: string[]; text: string | null };

async function devicePeer() {
  const child = spawn(path.join(repo, "target/debug/examples", fixtureExecutable("phone_peer")), [], { stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
  const owner = ownUntilWorkerExit(() => { child.stdin.destroy(); child.kill(); });
  const exited = new Promise<void>((resolve) => { child.once("close", () => resolve()); });
  let buffer = "";
  let error: Error | null = null;
  let waiting: { resolve: (reply: Reply) => void; reject: (error: Error) => void; timer: ReturnType<typeof setTimeout> } | null = null;
  const replies: Reply[] = [];
  const fail = (reason: Error) => { error = reason; if (waiting) { clearTimeout(waiting.timer); waiting.reject(reason); waiting = null; } owner.stop(); };
  child.on("error", fail);
  child.on("close", () => { if (waiting) fail(new Error("phone peer ended before replying")); });
  child.stderr.on("data", () => fail(new Error("phone peer reported an error")));
  child.stdout.on("data", (chunk: Buffer) => {
    buffer += chunk.toString();
    if (buffer.length > 800_000) return fail(new Error("phone peer output limit"));
    while (buffer.includes("\n")) {
      const end = buffer.indexOf("\n");
      const line = buffer.slice(0, end); buffer = buffer.slice(end + 1);
      try {
        const reply = JSON.parse(line) as Reply;
        if (waiting) { const done = waiting; waiting = null; clearTimeout(done.timer); done.resolve(reply); }
        else if (replies.length < 1) replies.push(reply);
        else fail(new Error("unexpected phone peer output"));
      } catch { fail(new Error("invalid phone peer output")); }
    }
  });
  const next = () => new Promise<Reply>((resolve, reject) => {
    if (error) return reject(error);
    if (replies.length) return resolve(replies.shift()!);
    if (waiting) return reject(new Error("concurrent peer read"));
    const timer = setTimeout(() => fail(new Error("phone peer deadline")), 10_000);
    waiting = { resolve, reject, timer };
  });
  let tail: Promise<unknown> = Promise.resolve();
  let queued = 0;
  const call = (command: object): Promise<Reply> => {
    if (++queued > 128) { --queued; return Promise.reject(new Error("phone peer queue limit")); }
    const work = tail.then(() => {
      const response = next();
      child.stdin.write(JSON.stringify(command) + "\n");
      return response;
    });
    tail = work.catch(() => undefined);
    return work.finally(() => { --queued; });
  };
  try {
    const first = await next();
    if (!first.qr) throw new Error("missing QR");
    return { qr: first.qr, call, stop: async () => { owner.stop(); await exited; } };
  } catch (cause) { owner.stop(); await exited; throw cause; }
}

export const agent: PhoneAgent = {
  device_id: "test-device", pane_id: "pane-one", root_pane_id: "pane-one", group: "needs_you", mark: "turn",
  wait: null, descendants_working: 0, agent_kind: "claude", title: "Review the mobile connection", place: "sample-project", device_label: null,
  changed_at_unix_ms: null, line: { text: "Ready for your reply", mode: "request", tone: "subtle" }, status_code: "question",
  demand: "question", emphasized: true, holds_notification: true,
};

/** Where the listed agent's sign-in is (`signIn`). */
export const SIGN_IN_AT = "https://accounts.example.com/signin/continue?client=store-connect&code=ABCD-1234";

/** What a computer from before its lists and efforts sends of who a start can name: the agents and their models' ids. */
const OLDER_STARTS = { kinds: [{ id: "claude", models: ["opus"] }], remembered: { kind: "claude", models: {} } };

/** The same from a computer that sends its own picker's lists and takes an effort (`hided/src/mobile/start.rs`). */
export const NEWER_STARTS = {
  kinds: [{ id: "claude", models: ["opus", "sonnet"], efforts: ["low", "medium", "high", "xhigh", "max"] }, { id: "grok", models: [], efforts: [] }],
  agents: [{ agent: "claude-code", device_id: null, state: "ready", models: ["opus", "sonnet"], model_labels: { opus: "Opus 5.6", sonnet: "Sonnet 5.6" }, cli_default_model: "opus", model_efforts: { opus: { default: "xhigh" }, sonnet: { default: "high" } }, profile_models: [] }],
  remembered: { kind: "claude", models: {} },
};

export async function startPhoneRelay(port = 0) {
  const peer = await devicePeer();
  const pairing = JSON.parse(Buffer.from(peer.qr.split("#pair=")[1]!, "base64url").toString()) as { room: string; name: string; code: string; noise_key: string };
  const credential = "test-phone-credential";
  const vapid = createECDH("prime256v1"); vapid.generateKeys();
  const received: Record<string, unknown>[] = [];
  const appliedInputs: string[] = [];
  const claimed = new Set<string>();
  const plaintext: string[] = [];
  const errors: string[] = [];
  const active = new Map<number, WebSocket>();
  let nextConnection = 1;
  const state = { protocol: PHONE_PROTOCOL, starts: OLDER_STARTS as Record<string, unknown>, offline: false, refusal: "", sleeping: false, push: false, notifications: "unasked" as "unasked" | "on" | "off", dropInputReply: false, refuseMission: "", html: null as string | null, rows: "terminal output from device", refuseAppRegistration: false, look: null as FixtureLook | null,
    /** The Mac's explicit interface language, and whether it reaches a device over SSH, as an `agents` frame says them. */
    interfaceLanguage: null as string | null, reached: false,
    /** The computer's name as its hello says it, so two rooms read apart; the pairing's own name until a test sets one. */
    macName: null as string | null,
    /** The listed agent's pane, so the two rooms' rows read apart. */
    pane: agent.pane_id,
    /** How many agents rest in 쉬는 중, every second one asleep, all folded (`more`) as the core sends them. */
    resting: 0,
    /** How many agents work, in place of the one `working` lists. */
    workers: 0,
    /**
     * The phone's screens (mission-131): the hello says the computer offers connections between Hides (`deviceConnect`) and sends
     * automations, one of them listed (`automations`); Hide Bot is on with its bot (`bots`); a second agent works (`working`); the
     * listed agent has asked since `requestSince`, its prompt three hours before; and the mission is the listed agent's to
     * conduct (`conductor`) and asks the operator on 알림 (`missionAsk`).
     */
    deviceConnect: false, automations: false, bots: false, working: false, requestSince: null as number | null, conductor: false, missionAsk: false,
    /**
     * The core's notice list (mission-135): the mission finished and still asks (`finished`); Hide Bot's thread 5 holds a question
     * the operator read and left (`botRead`) and thread 6 a finished reply not read (`botReply`); `pastFrame` more missions ask past
     * the missions frame's caps and `pastList` items past the list's own budget, counted in 내 차례 all the same.
     */
    finished: false, botRead: false, botReply: false, pastFrame: 0, pastList: 0,
    /** Hide Bot's room with the desktop's agents and picks, its threads read and its picks kept (`phone-bot-room-fixture.ts`, mission-135);
     * `agentsOff`, no agent switched on, so a bot with no pick has none. */
    botRoom: false, botAuthors: false, agentsOff: false,
    /** The bot has its lasting conversation (mission-160); without it the computer is an older one, whose bots keep a list of posts. */
    botTalk: false,
    /** The computer takes another agent for a thread's next turn and `새 주제로 시작` (`switch` in its hello, mission-163). */
    switch: false,
    /** The computer folds a thread's question card in its core (`ask_fold` in its hello, `bot_ask_fold`). */
    askFold: false,
    /**
     * Files (mission-135 phone-files): the hello says the computer takes a reply's files (`attachments`) and a bot post's, and reads a
     * sent picture back by its stored name (`sentFiles`); `sent` holds the pictures Hide kept as sent files by that name, those this
     * phone uploads among them, `botFiles` are thread 41's message's files, and `said` is a line the operator said in the session.
     */
    attachments: false, sentFiles: false, sent: new Map<string, Buffer>(), botFiles: [] as PhoneFileWire[], said: null as string | null,
    /**
     * What a bot thread's sessions made (phone-thread-head): thread 42's row carries it, the PR list holds its pull request, and
     * `thread_looks` lists its two Views, `look` opening one.
     */
    threadMade: false,
    /**
     * The tray over a conversation's box (mission-135 tray-phone): the agent's session asks a question, has two Views not looked at
     * and a child session and a subagent running, and thread 42 asks, has its Views and runs its agent's work in the background.
     */
    tray: false,
    /** The computer takes a reply of several lines, as every one from 1.2.12 on does (`answer` in its hello); and the machines it opens that run work of their own. */
    answer: false, queue: false, machines: [] as { machine: string; name: string }[],
    /**
     * The lists (mission-184): the listed agent waits for the person to sign in at an address longer than a phone is wide, until a Done
     * (`signIn`); the worker of `workers` that turned to asking (`askingWorker`); and the pane a start makes, at work from then on
     * (`started`), the listed agent's while none is named.
     */
    signIn: false, askingWorker: null as number | null, started: null as string | null,
    /** What the session's conversation holds, in place of its one line; and what waits over the bot's main box (`확인할 것`). */
    spoken: null as { id: number; who: "you" | "agent"; text: string; truncated: boolean; at_ms: number }[] | null, checks: false,
    /** How many messages the agent's conversation holds, sent as a computer sends a thread: numbered anew from its newest page at each open, 30 to a page. */
    threadMessages: 0,
    /** Which conversation the listed agent's pane runs, as its row and its page name it; null from a computer before it. */
    session: null as string | null,
    /** The name the hello gives the computer's memory of requests, none from a computer before it, and with it where the agent's conversation stands and what it asks. */
    inputs: "", stand: "one", asks: "",
    /** How long the link takes one way, in milliseconds, for every message in its order. */
    linkMs: 0,
    /** What the computer does with a reply to the agent, in place of taking it at once: its answer and what it shows of the words. */
    onReply: null as ((reply: { request_id: string; text: string }, say: (frame: ServerFrame) => Promise<void>) => Promise<void>) | null,
    /** What the answer to opening a View waits on, so a spec sees the phone's own copy of it stand first. */
    lookHeld: null as Promise<void> | null };
  // What the phone uploaded, by stage: its name and bytes once it ended.
  const uploads = new Map<string, { name: string; parts: Buffer[]; ended: boolean }>();
  const room = botRoom(() => state.agentsOff, () => state.botFiles, (stage) => {
    const upload = uploads.get(stage);
    if (!upload?.ended) return undefined;
    state.sent.set(`${stage}-${upload.name}`, Buffer.concat(upload.parts));
    return upload.name;
  }, () => state.threadMade, () => state.tray, () => state.botAuthors, () => state.botTalk, () => state.switch, () => state.checks);
  const wire = { binaryFrames: 0 };
  /** Where the conversation was read back to on this open. */
  let read = { end: 0 };
  // The transfer in flight, driven by the phone's acks as hided's is.
  let transfer: { id: number; requestId: string; viewId: string; parts: string[]; sent: number; acked: number; ended: boolean } | null = null;
  const pump = async () => {
    const t = transfer;
    if (!t) return;
    while (t.sent < t.parts.length && t.sent < t.acked + LOOK_WINDOW) {
      await send(t.id, { type: "look_chunk", request_id: t.requestId, seq: t.sent, data: t.parts[t.sent] });
      t.sent++;
    }
    if (t.sent === t.parts.length && !t.ended) {
      t.ended = true;
      await send(t.id, { type: "look_end", request_id: t.requestId, view_id: t.viewId });
    }
  };
  const worker = (at: number) => ({ kind: "agent" as const, ...agent, pane_id: `${state.pane}-work-${at}`, root_pane_id: `${state.pane}-work-${at}`, group: "working" as const, mark: "going" as const, title: `Work ${at + 1}`, status_code: "working" as const, demand: "none" as const, line: null, emphasized: false, holds_notification: false, changed_at_unix_ms: Date.now() - 60_000 });
  const workers = () => [
    ...(state.started === null ? [] : [{ ...worker(0), pane_id: state.started, root_pane_id: state.started, title: "Start the next task" }]),
    ...Array.from({ length: state.workers }, (_, at) => worker(at)).filter((_, at) => at !== state.askingWorker),
  ];
  const groups = (): ServerFrame => ({ type: "agents", interface_language: state.interfaceLanguage, color_theme: null, devices: [{ device_id: "local", label: null, local: true, connected: true, needs_you: 1, working: 2 }, ...(state.reached ? [{ device_id: "mini", label: "Mac mini", connected: true, needs_you: 0, working: 0, link: "ssh" as const }] : [])], groups: [
    { group: "needs_you", count: state.askingWorker === null ? 1 : 2, rows: [...(state.askingWorker === null ? [] : [{ ...worker(state.askingWorker), group: "needs_you" as const, mark: "turn" as const, demand: "question" as const, status_code: "question" as const }]), { kind: "agent", ...agent, pane_id: state.pane, root_pane_id: state.pane, ...(state.session ? { session: state.session } : {}), ...(state.tray ? TRAY_AGENT : {}), ...(state.signIn ? { human_turn: { id: `${state.pane}.1`, kind: "auth" as const, place: SIGN_IN_AT, pane_id: state.pane, title: agent.title, since_unix_ms: 1, own: true } } : {}), ...(state.sleeping ? { sleep: { state: "sleeping", since_unix_ms: 1 } } : {}), ...(state.requestSince !== null ? { request_since_unix_ms: state.requestSince, changed_at_unix_ms: state.requestSince - 3 * 3_600_000 } : {}) } as PhoneAgent & { kind: "agent" }] },
    state.workers > 0 || state.started !== null
      ? { group: "working", count: workers().length, rows: workers() }
      : state.working
      ? { group: "working", count: 1, rows: [{ kind: "agent", ...agent, pane_id: `${state.pane}-work`, root_pane_id: `${state.pane}-work`, group: "working", mark: "going", title: "Tidy the install guide", status_code: "working", demand: "none", line: null, emphasized: false, holds_notification: false, changed_at_unix_ms: Date.now() - 60_000 }] }
      : { group: "working", count: 2, rows: [] },
    ...(state.resting > 0 ? [{ group: "seen" as const, count: state.resting, rows: [], more_asleep: Math.floor(state.resting / 2), more: Array.from({ length: state.resting }, (_, at) => {
      const pane = `${state.pane}-rest-${at}`;
      const asleep = at % 2 === 1;
      return { kind: "agent" as const, ...agent, pane_id: pane, root_pane_id: pane, group: "seen", mark: asleep ? "asleep" : "quiet", title: `${state.macName ?? "Task"} ${at + 1}`, status_code: asleep ? "sleeping" : "idle", demand: "none", line: { text: "The release notes are written and checked", mode: "kept", tone: "subtle" }, emphasized: false, holds_notification: false, changed_at_unix_ms: Date.now() - (at + 1) * 60_000, standing: `4|${String(at).padStart(4, "0")}|${state.pane}` } as PhoneAgent & { kind: "agent" };
    }) }] : []),
  ] });
  // One mission that waits on the Conductor's question, as the core's `missions` frame lists it; finished, it keeps a raise it asks.
  const missions = (): ServerFrame => ({ type: "missions", failed: false, items: [{
    id: "mission-one", title: "Ship the release", device_id: "test-device", device_label: null, answer: null, answer_failed: null, landing_order: [], created_at_unix_ms: Date.now() - 5 * 3_600_000, started_at_unix_ms: Date.now() - 5 * 3_600_000, stale: false,
    ...(state.finished
      ? { status: "done", closed_at_unix_ms: Date.now() - 40 * 60_000, decision: null, question: null, asks: [{ kind: "attention", node: "a", since_unix_ms: 1 }] }
      : { status: "running", closed_at_unix_ms: null, decision: "Sign the build?", question: { key: 2, why: "The certificate expired", options: ["Sign it", "Wait"], recommend: 1, node: null, asked_at_unix_ms: 1 } }),
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: state.conductor ? { device_id: agent.device_id, pane_id: state.pane } : null },
    nodes: [{ key: "a", title: "Bump the version", kind: "change", depends_on: [], status: "done", blocked: null, delivery: "pr", pr: 7, pr_state: "merged", base_pr: null, stage: null, landing: null, agent_runtime: "ended", worker_agent: "claude", agent: null, escalation: null,
      attention: state.finished ? { reason: "conductor_failed", pr: null, to: "operator", since_unix_ms: 1, choices: ["leave", "drop"] } : null }],
  }] } as ServerFrame);
  const botThread = (number: number, over: Record<string, unknown>) => ({ number, bot: "hide", at_unix_ms: Date.now() - 600_000, last_at_unix_ms: Date.now() - 120_000, last_reply_at_unix_ms: Date.now() - 120_000, agent: "claude", files: 0, replies: 1, sessions: 0, wait: null, blocked: null, rev: 1, unread: false, mark_read: false, ...over });
  const bots = (): ServerFrame => state.botRoom ? room.frame() : ({ type: "bots", asks: [],
    bots: [{ id: "hide", name: "Hide", default: true, look: null, agent: "claude", model: null, effort: null, unread: state.botReply, turn: false, counts: { asking: 0, active: 0 }, more: false }],
    rows: [
      ...(state.botRead ? [botThread(5, { title: "Rotate the signing key", state: "asking", mark: "turn", mark_read: true, line: { kind: "text", text: "Make a new key?" } })] : []),
      ...(state.botReply ? [botThread(6, { title: "Summarise the release notes", state: "done", mark: "done", unread: true, line: { kind: "text", text: "The notes are ready" } })] : []),
    ],
    resting: state.botRead ? [{ id: "desk:5:9", thread: 5, bot: "hide", title: "Rotate the signing key", since_unix_ms: Date.now() - 120_000, ask: { kind: "bot", line: "Make a new key?" } }] : [],
  } as ServerFrame);
  // The core's notice list as a phone reads it: the agent's turn counted (its row is the agents frame's), the own lines with their
  // places, and what a frame or the list's budget left out counted in 내 차례 too.
  const notices = (): ServerFrame => {
    const item = (kind: string, place: Record<string, unknown>, group: string) => ({ kind, place: { device: "test-device", ...place }, group, alerts: { dot: group !== "seen", count: group === "needs_you", push: group === "needs_you" } });
    const asked = state.missionAsk || state.finished;
    const items = [
      ...(asked ? [item(state.finished ? "finished_mission_ask" : "mission_ask", { kind: "mission", id: "mission-one" }, "needs_you")] : []),
      ...Array.from({ length: state.pastFrame }, (_, at) => item("mission_ask", { kind: "mission", id: `mission-past-${at}` }, "needs_you")),
      ...(state.bots && state.botReply ? [item("bot_thread_unread_reply", { kind: "bot", bot: "hide", thread: 6 }, "done")] : []),
      ...(state.bots && state.botRead ? [item("bot_thread_read_question", { kind: "bot", bot: "hide", thread: 5 }, "seen")] : []),
    ];
    return { type: "notices", items, omitted: state.pastList, needs_you: 1 + (asked ? 1 : 0) + state.pastFrame + state.pastList } as ServerFrame;
  };
  const server = createServer(servePhoneDist);
  const relay = new WebSocketServer({ server, maxPayload: 65_536 });
  const send = async (id: number, frame: ServerFrame) => {
    const response = await peer.call({ op: "send", connection: id, text: JSON.stringify(frame) });
    const ws = active.get(id);
    if (ws?.readyState === WebSocket.OPEN) for (const bytes of response.frames) ws.send(Buffer.from(bytes, "base64url"));
  };
  const handle = async (id: number, data: Record<string, unknown>) => {
    if (received.length >= 1000) throw new Error("fixture message limit");
    received.push(data);
    if (data.client_kind === "phone") {
      if (state.refusal || (data.pair !== pairing.code && data.token !== credential)) {
        await send(id, { type: "refused", reason: state.refusal || "revoked" }); active.get(id)?.close(); return;
      }
      if (data.pair) await send(id, { type: "paired", credential, phone_id: "phone-one", name: "Phone" });
      await send(id, { type: "hello", mac_name: state.macName ?? pairing.name, phone_id: "phone-one", name: "Phone", vapid_public_key: vapid.getPublicKey().toString("base64url"), notifications: state.notifications, ...(state.answer ? { answer: true } : {}), ...(state.queue ? { queue: true } : {}), ...(state.inputs ? { inputs: state.inputs } : {}), ...(state.deviceConnect ? { device_connect: true } : {}), ...(state.automations ? { automations: true } : {}), ...(state.attachments ? { attachments: true } : {}), ...(state.sentFiles ? { sent_files: true } : {}), ...(state.switch ? { switch: true } : {}), ...(state.askFold ? { ask_fold: true } : {}), ...(state.look && "changes" in state.look ? { look_code: true } : {}) });
      await send(id, { type: "meta", push_mode: state.push ? "app_closed" : "off", other_phones: 0, machines: state.machines });
      await send(id, groups());
      await send(id, missions());
      if (state.automations) await send(id, { type: "automations", zone: "UTC", items: [{ id: "nightly", name: "Nightly build", schedule: { kind: "weekdays", time: "09:00" }, next_run_at_unix_ms: Date.now() + 3_600_000, running: false, unseen: 0, records: [] }] });
      if (state.bots) await send(id, bots());
      if (state.threadMade) await send(id, { type: "prs", projects: [prProject()], items: [pr(MADE_PR.number, { title: MADE_PR.title, url: MADE_PR.url })], feedback: null });
      await send(id, notices());
    } else if (data.type === "ping") await send(id, { type: "pong", id: Number(data.id) });
    else if (state.threadMessages > 0 && (data.type === "open" || data.type === "older")) {
      const end = data.type === "open" ? state.threadMessages : read.end;
      const from = Math.max(0, end - 30);
      const first = data.type === "open" ? 1000 : Number(data.before) - (end - from);
      read = { end: from };
      await send(id, { type: "conversation", device_id: agent.device_id, pane_id: agent.pane_id, state: "ok", mode: data.type === "open" ? "reset" : "older",
        updates: Array.from({ length: end - from }, (_, at) => ({ id: first + at, update: { sessionUpdate: "agent_message_chunk", messageId: `said-${from + at}`, content: { type: "text", text: `Message ${from + at + 1}\n\nwith a second line to read` }, _meta: { hide: { at_ms: 1_000_000 + (from + at) * 60_000 } } } })), parts: {}, sessions: {}, session: state.session, before: from > 0 ? first : null } as ServerFrame);
      await send(id, { type: "rows", device_id: agent.device_id, pane_id: agent.pane_id, state: "ok", text: state.rows, lines: 1, more: false });
    } else if (data.type === "open" || data.type === "view") {
      await send(id, { type: "conversation", device_id: agent.device_id, pane_id: agent.pane_id, state: "ok", mode: "reset", messages: state.spoken ?? [
        { id: 1, who: "agent", text: "The encrypted connection is ready.", truncated: false, at_ms: 1 },
        ...(state.said === null ? [] : [{ id: 2, who: "you" as const, text: state.said, truncated: false, at_ms: Date.now() - 60_000 }]),
      ], before: null, ...(state.inputs ? { stand: state.stand } : {}) });
      if (state.inputs) await send(id, { type: "ask", device_id: agent.device_id, pane_id: agent.pane_id, ask: null, asks: state.asks });
      await send(id, { type: "rows", device_id: agent.device_id, pane_id: agent.pane_id, state: "ok", text: state.rows, lines: 1, more: false });
      // An HTML file the agent opened, sent as hided sends it: one document with its files folded in.
      if (state.html !== null) await send(id, { type: "looks", device_id: agent.device_id, pane_id: agent.pane_id, views: [{ id: "v-html", kind: "html", name: "mockup.html", unseen: true, at: Date.now() }], omitted: 0 });
      else if (state.tray) await send(id, { type: "looks", device_id: agent.device_id, pane_id: agent.pane_id, views: TRAY_VIEWS(), omitted: 0 });
      else if (state.look) await send(id, { type: "looks", device_id: agent.device_id, pane_id: agent.pane_id, views: [{ id: state.look.id, kind: state.look.kind, name: state.look.name, unseen: true, at: Date.now() }], omitted: 0 });
    } else if (data.type === "thread_looks" && (state.threadMade || state.tray)) {
      const views: LookRow[] = (MADE.outputs ?? []).map((one, at) => ({ id: one.id, kind: one.kind, name: one.label, unseen: !one.seen, at: Date.now() - (at + 1) * 60_000 }));
      await send(id, { type: "looks", thread: Number(data.thread), views, omitted: 0 });
    } else if ((data.type === "look_open" || data.type === "look_code") && state.look) {
      await state.lookHeld;
      const look = "changes" in state.look && data.type === "look_code" ? { ...state.look, mode: "diff" as const, bytes: Buffer.from(state.look.hunks) } : state.look;
      const request_id = String(data.request_id);
      if ("result" in look) { await send(id, { type: "look_result", request_id, view_id: look.id, state: look.result, ...(look.url ? { url: look.url } : {}), ...(look.reason ? { reason: look.reason } : {}) }); return; }
      if (!("bytes" in look)) { await send(id, { type: "look_changes", request_id, view_id: look.id, ...look.changes }); return; }
      const parts: string[] = [];
      for (let at = 0; at < look.bytes.length; at += LOOK_CHUNK) parts.push(look.bytes.subarray(at, at + LOOK_CHUNK).toString("base64"));
      await send(id, { type: "look_head", request_id, view_id: look.id, mode: look.mode, size: look.bytes.length, total: look.bytes.length, truncated: false, chunks: parts.length });
      transfer = { id, requestId: request_id, viewId: look.id, parts, sent: 0, acked: 0, ended: false };
      await pump();
    } else if (data.type === "still_open" && typeof data.sent === "string") {
      // A sent picture by its stored name, in the transfer a look takes; a name Hide keeps no picture under is not found.
      const request_id = String(data.request_id);
      const bytes = state.sent.get(data.sent);
      if (!state.sentFiles || !bytes) { await send(id, { type: "look_result", request_id, view_id: data.sent, state: "not_found" }); return; }
      const parts: string[] = [];
      for (let at = 0; at < bytes.length; at += LOOK_CHUNK) parts.push(bytes.subarray(at, at + LOOK_CHUNK).toString("base64"));
      // A picture as its image, any other sent file as hided reads a document: Markdown by its name, else its text.
      const mode = /\.(png|jpe?g|gif|webp|avif|bmp)$/i.test(data.sent) ? "image" : data.sent.endsWith(".md") ? "markdown" : "text";
      await send(id, { type: "look_head", request_id, view_id: data.sent, mode, size: bytes.length, total: bytes.length, truncated: false, chunks: parts.length });
      transfer = { id, requestId: request_id, viewId: data.sent, parts, sent: 0, acked: 0, ended: false };
      await pump();
    } else if (data.type === "attach_begin") {
      uploads.set(String(data.stage), { name: String(data.name), parts: [], ended: false });
      await send(id, { type: "attach_ack", stage: String(data.stage), begun: true });
    } else if (data.type === "attach_chunk") {
      uploads.get(String(data.stage))?.parts.push(Buffer.from(String(data.data), "base64"));
      await send(id, { type: "attach_ack", stage: String(data.stage), seq: Number(data.seq) });
    } else if (data.type === "attach_end") {
      const upload = uploads.get(String(data.stage));
      if (upload) upload.ended = true;
      await send(id, { type: "attach_ack", stage: String(data.stage), done: true });
    } else if (data.type === "look_ack") {
      if (transfer && transfer.requestId === data.request_id) transfer.acked = Math.max(transfer.acked, Number(data.seq) + 1);
      await pump();
    } else if (data.type === "look_open" && state.html !== null) {
      const bytes = Buffer.from(state.html);
      const request_id = String(data.request_id);
      await send(id, { type: "look_head", request_id, view_id: "v-html", mode: "html", size: bytes.length, total: bytes.length, truncated: false, chunks: 1 });
      await send(id, { type: "look_chunk", request_id, seq: 0, data: bytes.toString("base64") });
      await send(id, { type: "look_end", request_id, view_id: "v-html" });
    } else if (data.type === "push_subscription") {
      state.notifications = "on";
      await send(id, { type: "push_state", notifications: "on" });
    } else if (data.type === "apns_registration" || data.type === "fcm_registration") {
      // A computer released before the app's registration refuses it and keeps the session (`refuseAppRegistration`).
      if (state.refuseAppRegistration) { await send(id, { type: "refused_request", request: data.type, reason: "not_allowed" }); return; }
      state.notifications = "on";
      await send(id, { type: "push_state", notifications: "on" });
    } else if (data.type === "push_permission") state.notifications = data.state === "denied" ? "off" : "unasked";
    else if (data.type === "input") {
      // A request it knows is answered from what became of it, and a question about one it does not types nothing, as hided's.
      const known = claimed.has(String(data.request_id));
      if (known || data.known) { await send(id, { type: "input_result", request_id: String(data.request_id), ok: known, reason: known ? null : "not_known", ...(known ? {} : { stands: data.stand === state.stand && data.asks === state.asks }) }); return; }
      claimed.add(String(data.request_id));
      appliedInputs.push(String(data.text ?? data.key));
      // The device applied the input, but the acknowledgement never reaches the phone.
      if (state.dropInputReply) { state.offline = true; active.get(id)?.close(); return; }
      if (state.onReply && typeof data.text === "string") { await state.onReply({ request_id: String(data.request_id), text: data.text }, (frame) => send(id, frame)); return; }
      await send(id, { type: "input_result", request_id: String(data.request_id), ok: true, reason: null });
    }
    else if (data.type === "start_sheet" && data.open) await send(id, { type: "start_catalog", targets: [{ id: "checkout-one", device_id: "test-device", place: "project · main", device_label: null, connected: true }], core_platform: "macos aarch64", ...state.starts });
    else if (data.type === "start_agent") {
      await send(id, { type: "start_result", request_id: String(data.request_id), ok: true, reason: null, device_id: agent.device_id, pane_id: state.started ?? agent.pane_id });
      if (state.started !== null) await send(id, groups());
    }
    else if (data.type === "human_turn_done") {
      state.signIn = false;
      await send(id, { type: "human_turn_result", request_id: String(data.request_id), ok: true, reason: null });
      await send(id, groups());
    }
    else if (data.type === "answer_mission") await send(id, { type: "mission_result", request_id: String(data.request_id), mission: String(data.mission), ok: !state.refuseMission, reason: state.refuseMission || null });
    else if (data.type === "bot_thread" && state.botRoom) {
      const call = data.call as Record<string, Record<string, unknown>>;
      const result = room.answer(call);
      await send(id, { type: "bot_thread_result", request_id: String(data.request_id), ...result });
      // A post the core took is a new row in the room, sent as the core's next bots frame.
      if ((call.send || call.topic) && result.ok) await send(id, bots());
    }
    else if (data.type === "bot_select" && state.botRoom) { room.select(data.select as BotSelect); await send(id, bots()); }
    else if (data.type === "bot_ask_fold" && state.botRoom) { room.fold(String(data.id), String(data.status)); await send(id, bots()); }
    else if (data.type === "wake_agent") { state.sleeping = false; await send(id, { type: "sleep_result", request_id: String(data.request_id), sleep_id: `${agent.device_id}|${agent.pane_id}`, ok: true, reason: null }); await send(id, groups()); }
  };
  relay.on("connection", (ws) => {
    let id: number | null = null;
    let queue: Promise<unknown> = Promise.resolve();
    let pending = 0;
    const enqueue = (work: () => Promise<void>) => {
      if (++pending > 64) { ws.close(); return; }
      queue = queue.then(work).catch((cause) => { errors.push(String(cause)); ws.close(); }).finally(() => { --pending; });
    };
    ws.on("message", (bytes, binary) => enqueue(async () => {
      if (!binary) {
        const text = bytes.toString(); plaintext.push(text);
        const frame = JSON.parse(text);
        if (id !== null || frame.type !== "phone" || frame.room !== pairing.room || state.offline) { ws.close(); return; }
        id = nextConnection++;
        await peer.call({ op: "open", connection: id });
        active.set(id, ws);
        ws.send(JSON.stringify({ type: "joined", connection: id, phone_protocol: state.protocol }));
      } else {
        wire.binaryFrames++;
        if (id === null) throw new Error("missing join");
        const reply = await peer.call({ op: "receive", connection: id, frame: Buffer.from(bytes as Buffer).toString("base64url") });
        if (ws.readyState === WebSocket.OPEN) for (const frame of reply.frames) ws.send(Buffer.from(frame, "base64url"));
        if (reply.text) await handle(id, JSON.parse(reply.text));
      }
    }));
    ws.on("close", () => enqueue(async () => { if (id !== null) { active.delete(id); await peer.call({ op: "close", connection: id }); } }));
    ws.on("error", () => ws.close());
  });
  try {
    await new Promise<void>((resolve, reject) => { server.once("error", reject); server.listen(port, "127.0.0.1", resolve); });
    const actualPort = (server.address() as { port: number }).port;
    return { relayEndpoints: new Map([[pairing.room, `ws://127.0.0.1:${actualPort}/ws`]]), origin: `http://127.0.0.1:${actualPort}`, wsUrl: `ws://127.0.0.1:${actualPort}/ws`, qr: peer.qr, pairing, credential, received, appliedInputs, plaintext, errors, state, wire,
      /** Sends every phone the list as it stands now, as the core does on a change. */
      announce: async () => { for (const id of active.keys()) await send(id, groups()); },
      /** Something is said in the bot's conversation (`botTalk`), as the core tells its next `bots` frame. */
      say: async (item: Parameters<typeof room.say>[0]) => { room.say(item); for (const id of active.keys()) await send(id, bots()); },
      /** Sends `frame` to every phone connected now, as hided does when something moves on the computer. */
      tell: async (frame: ServerFrame) => { for (const id of active.keys()) await send(id, frame); },
      disconnect: () => { for (const socket of active.values()) socket.close(); },
      stop: async () => { for (const socket of relay.clients) socket.terminate(); relay.close(); server.closeAllConnections(); await new Promise<void>((resolve) => server.close(() => resolve())); await peer.stop(); },
    };
  } catch (error) { relay.close(); server.close(); await peer.stop(); throw error; }
}

/**
 * A Playwright test with a fake computer behind the relay (`startPhoneRelay`): the page's socket to the external relay is routed to
 * the fixture's own server and its native Noise peer, by room, so a test that adds a second computer's room to `relayEndpoints`
 * reaches it too.
 */
export const relayTest = base.extend<{ relay: Awaited<ReturnType<typeof startPhoneRelay>> }>({
  relay: async ({ page }, use, info) => {
    const relay = await startPhoneRelay();
    // Replace only the external relay endpoint; frames pass through its local server and native Noise peer.
    await page.routeWebSocket("wss://relay.withhide.dev/ws", (socket) => {
      let upstream: WebSocket | null = null;
      const pending: (string | Buffer)[] = [];
      const cross = (pass: () => void) => { if (relay.state.linkMs > 0) setTimeout(pass, relay.state.linkMs); else pass(); };
      socket.onMessage((frame) => cross(() => {
        if (!upstream) {
          const url = relay.relayEndpoints.get(JSON.parse(String(frame)).room);
          if (!url) { socket.close(); return; }
          const next = new WebSocket(url); upstream = next;
          next.on("open", () => { for (const item of pending.splice(0)) next.send(item); });
          next.on("message", (bytes, binary) => cross(() => socket.send(binary ? Buffer.from(bytes as Buffer) : bytes.toString())));
          next.on("close", () => socket.close());
          next.on("error", () => socket.close());
        }
        if (upstream.readyState === WebSocket.OPEN) upstream.send(frame);
        else if (pending.length < 16) pending.push(frame);
        else socket.close();
      }));
      socket.onClose(() => upstream?.close());
    });
    try { await use(relay); } finally {
      if (info.status !== info.expectedStatus) console.warn("phone fixture failure", {
        types: relay.received.slice(-16).map((message) => message.type ?? message.client_kind), errors: relay.errors.slice(-8),
        browser: await page.evaluate(async () => ({ permission: typeof Notification === "undefined" ? "unsupported" : Notification.permission,
          workers: (await navigator.serviceWorker.getRegistrations()).map((worker) => ({ scope: new URL(worker.scope).pathname.startsWith("/push/") ? "device" : "root", active: worker.active?.state, installing: worker.installing?.state })) })).catch(() => "page unavailable"),
      });
      await page.goto("about:blank"); await relay.stop();
    }
  },
});

/**
 * Pairs the page with the fake computer through its QR, as a person does, and waits for its list; `origin` is the page's own
 * origin when it already keeps another computer, whose relay routes this one's room (the phone keeps its computers per origin).
 */
export async function pairRelay(page: Page, relay: Awaited<ReturnType<typeof startPhoneRelay>>, origin = relay.origin): Promise<void> {
  await page.goto(origin + "/" + new URL(relay.qr).hash);
  // The page's own words: Connect, or 연결 on a phone in Korean.
  await page.getByRole("button", { name: /^(Connect|연결)$/ }).click();
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
}

/** Once the screen a press opened, or went back to, has come to rest: until then it takes no press and stands beside its place (`PageStack.tsx`). */
export const atRest = (page: Page) => expect(page.locator("[data-phone-moving]")).toHaveCount(0);

/**
 * The words of the message that begins with `begin`. A message's row reads its time first, whose last digit runs into a number its words
 * begin with (`14:23` and `6번째`), so words looked for anywhere in it are found in another message's at some minutes of the hour.
 */
export const saying = (page: Page, begin: string) => page.getByText(new RegExp(`^${begin.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`));

/** What the phone keeps on its disk (`keptStore.ts`): how many records its Views and its last lists take, and every word of them, so one left in the clear anywhere is found. */
export const keptOnDisk = (page: Page) => page.evaluate(async () => {
  const database = await new Promise<IDBDatabase>((resolve, reject) => { const open = indexedDB.open("hide-phone-looks"); open.onsuccess = () => resolve(open.result); open.onerror = () => reject(open.error); });
  const read = async (names: string[]) => (await Promise.all(names.map((name) => new Promise<unknown[]>((resolve) => { const all = database.transaction(name).objectStore(name).getAll(); all.onsuccess = () => resolve(all.result); })))).flat();
  const [looks, lists] = [await read(["heads", "bodies"]), await read(["lists"])];
  database.close();
  const words = (value: unknown): string => value instanceof ArrayBuffer || value instanceof Uint8Array ? new TextDecoder("latin1").decode(value) : value && typeof value === "object" ? Object.values(value).map(words).join("\n") : String(value);
  return { looks: looks.length, lists: lists.length, words: words([looks, lists]) };
});

/** Opens Settings, from the foot of the device sheet the 에이전트 list's title opens. */
export async function openSettings(page: Page): Promise<void> {
  await page.locator("[data-phone-host-picker]").click();
  await page.locator('[data-phone-device-sheet][data-state="open"] [data-phone-settings-open]').click();
}
