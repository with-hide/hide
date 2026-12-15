import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { callDeskThreads, configureDeskThreadCalls, keptOnRefusal, receiveDeskThreadResult } from "./deskThreadCall";
import type { BotThreadCall, PhoneBot, PhoneThreadPage, PhoneThreadRow } from "./mobile/protocol";
import type { DeskThreadBlocked, DeskThreadState, DeskThreadPlace, DeskThreadPage } from "./snapshot";

const contract = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../contracts/snapshot-wire-enums.json"), "utf8")) as {
  desk_thread_state: string[];
  desk_thread_blocked: string[];
};

// Each union's every value, and no other: the compiler refuses a key the union lacks or a value left out.
const STATES = { asking: true, thinking: true, waiting: true, stopped: true, working: true, done: true } satisfies Record<DeskThreadState, true>;
const BLOCKED = { agent_off: true, not_installed: true, signed_out: true, node_missing: true, install_failed: true } satisfies Record<DeskThreadBlocked, true>;

describe("Hide Bot's threads on the wire", () => {
  it("names a thread's states and why it is blocked exactly as the core writes them", () => {
    expect(Object.keys(STATES).sort()).toEqual([...contract.desk_thread_state].sort());
    expect(Object.keys(BLOCKED).sort()).toEqual([...contract.desk_thread_blocked].sort());
  });

  it("shares a durable message address and draft send between desktop and phone", async () => {
    const defs = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../contracts/hided-ws.schema.json"), "utf8")).$defs;
    const places = ["conversation", "hotkey", "connection", "program", "terminal"] satisfies DeskThreadPlace[];
    expect(defs.deskThreadPlace.enum).toEqual(places);
    const conversation: PhoneBot["conversation"] = { number: 7, rev: 42 };
    const start = { conversation: conversation.number, item: 12 };
    const origin: PhoneThreadRow["origin"] = { ...start, opened_by: "operator", asked_in: "thread" };
    expect(defs.deskThreadOrigin.required).toEqual(Object.keys(origin));
    const sent: Record<string, unknown>[] = [];
    const before = configureDeskThreadCalls(({ payload }) => { sent.push(payload); return true; });
    try {
      for (const mode of [{ source: "conversation" }, { start }, { start: "new" }] as const) {
        const phone = { send: { bot: "b1", text: "go", intent: "draft", ...mode } } satisfies BotThreadCall;
        const call = { send: { ...phone.send, mentions: [] } };
        const posted = callDeskThreads(call);
        const request = sent.at(-1)!;
        expect(request.call).toEqual(call);
        receiveDeskThreadResult({ request_id: String(request.request_id), ok: true, value: { thread: 8 } });
        await expect(posted).resolves.toEqual({ ok: true, value: { thread: 8 } });
      }
    } finally {
      configureDeskThreadCalls(before);
    }
  });

  it("keeps the starting message distinct from the post and addresses older page rows", () => {
    const defs = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../contracts/hided-ws.schema.json"), "utf8")).$defs;
    const author = { kind: "bot", id: "b1", name: "Guide" } as const;
    const message = { item: 42, author, agent: null, at_unix_ms: 5, text: "earlier", mentions: [] };
    const start = { ...message, attachments: [] } satisfies DeskThreadPage["start"];
    const phone = { ...message, files: [] } satisfies PhoneThreadPage["start"];
    const head = { ...phone, is_start: true } satisfies PhoneThreadPage["head"];
    expect(defs.deskThreadPageLinks.properties.start.required.sort()).toEqual(Object.keys(start).sort());
    expect(defs.deskThreadHeadFlags.properties.is_start.const).toBe(head.is_start);
    expect(defs.deskThreadOpener.oneOf.map((shape: { properties: { kind: { const: string } } }) => shape.properties.kind.const)).toContain(author.kind);
    const links = { threads: [], threads_more: true } satisfies Pick<DeskThreadPage & PhoneThreadPage, "threads" | "threads_more">;
    expect(Object.keys(defs.deskThreadPageLinks.properties).sort()).toEqual(Object.keys({ start, ...links }).sort());
  });

  it("sends one desk_thread_call per call and resolves it with its own result", async () => {
    const sent: { kind: string; payload: Record<string, unknown> }[] = [];
    const before = configureDeskThreadCalls((event) => {
      sent.push(event);
      return true;
    });
    const requestOf = (at: number) => String(sent[at]?.payload.request_id);
    try {
      const posted = callDeskThreads({ send: { text: "봐 줘", mentions: [], stages: ["s1"] } });
      const refused = callDeskThreads({ cancel: { thread: 1 } });
      expect(sent.map((event) => [event.kind, event.payload.call])).toEqual([
        ["desk_thread_call", { send: { text: "봐 줘", mentions: [], stages: ["s1"] } }],
        ["desk_thread_call", { cancel: { thread: 1 } }],
      ]);
      receiveDeskThreadResult({ request_id: requestOf(1), ok: false, code: "desk_thread_taken" });
      receiveDeskThreadResult({ request_id: requestOf(0), ok: true, value: { thread: 4 } });
      await expect(posted).resolves.toEqual({ ok: true, value: { thread: 4 } });
      await expect(refused).resolves.toEqual({ ok: false, code: "desk_thread_taken" });
      expect(keptOnRefusal(await refused)).toEqual([]);
    } finally {
      configureDeskThreadCalls(before);
    }
  });

  it("hands back the files a send refused after hided committed them", async () => {
    const sent: { kind: string; payload: Record<string, unknown> }[] = [];
    const before = configureDeskThreadCalls((event) => {
      sent.push(event);
      return true;
    });
    try {
      const posted = callDeskThreads({ send: { text: "하나 더", mentions: [], stages: ["s1"] } });
      const file = { name: "a.png", bytes: 1, path: "/desk/a.png" };
      receiveDeskThreadResult({ request_id: String(sent[0]?.payload.request_id), ok: false, code: "desk_posts_full", kept: [file] });
      const answer = await posted;
      expect(answer).toEqual({ ok: false, code: "desk_posts_full", kept: [file] });
      expect(keptOnRefusal(answer)).toEqual([file]);
    } finally {
      configureDeskThreadCalls(before);
    }
  });
});
