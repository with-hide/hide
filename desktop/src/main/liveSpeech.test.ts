import path from "node:path";
import { describe, expect, it } from "vitest";
import type { LiveSpeechEvent } from "../../../web/src/host";
import type { LogFields } from "./log";
import { encodeAudioFrame, encodeCommandFrame, LiveSpeechHost, locateLiveSpeechHelper, MAX_AUDIO_BYTES, MAX_PENDING_AUDIO_BYTES, parseHelperLine } from "./liveSpeech";
import { startStreamChild, type StreamChildHandle, type StreamChildHandlers } from "./spawn";

/** Decodes framed chunks written to the helper's stdin for assertions. */
function decodeFrames(chunks: Uint8Array[]): Array<{ kind: number; payload: Buffer }> {
  const all = Buffer.concat(chunks.map((c) => Buffer.from(c.buffer, c.byteOffset, c.byteLength)));
  const out: Array<{ kind: number; payload: Buffer }> = [];
  let offset = 0;
  while (offset + 5 <= all.length) {
    const kind = all[offset]!;
    const len = all.readUInt32BE(offset + 1);
    out.push({ kind, payload: all.subarray(offset + 5, offset + 5 + len) });
    offset += 5 + len;
  }
  return out;
}

function fakeHelper() {
  const written: Uint8Array[] = [];
  let handlers: StreamChildHandlers | null = null;
  let ended = 0;
  let killed = 0;
  let spawned = 0;
  let pendingBytes = 0;
  const spawn = (_file: string, _args: readonly string[], next: StreamChildHandlers): StreamChildHandle => {
    spawned += 1;
    handlers = next;
    return {
      write: (chunk) => {
        written.push(chunk);
        return true;
      },
      writableLength: () => pendingBytes,
      end: () => { ended += 1; },
      kill: () => { killed += 1; },
    };
  };
  return {
    spawn,
    written,
    handlers: () => handlers,
    counts: () => ({ spawned, ended, killed }),
    setPendingBytes: (bytes: number) => { pendingBytes = bytes; },
  };
}

describe("live-speech framing and parsing", () => {
  it("encodes length-prefixed command and audio frames and parses helper events with epoch", () => {
    const cmd = encodeCommandFrame({ op: "start", session: "s1", language: "ko-KR" });
    const pcm = encodeAudioFrame(new Uint8Array([1, 2, 3, 4]));
    const decoded = decodeFrames([cmd, pcm]);
    expect(decoded).toHaveLength(2);
    expect(decoded[0]!.kind).toBe(1);
    expect(JSON.parse(decoded[0]!.payload.toString("utf8"))).toEqual({ op: "start", session: "s1", language: "ko-KR" });
    expect(decoded[1]!.kind).toBe(2);
    expect([...decoded[1]!.payload]).toEqual([1, 2, 3, 4]);

    expect(parseHelperLine('{"event":"ready","session":"s1","locale":"ko-KR"}')).toEqual({ kind: "ready", session: "s1", locale: "ko-KR" });
    expect(parseHelperLine('{"event":"partial","session":"s1","text":"안녕","epoch":2}')).toEqual({ kind: "partial", session: "s1", text: "안녕", epoch: 2 });
    expect(parseHelperLine('{"event":"partial","session":"s1","text":"안녕"}')).toEqual({ kind: "partial", session: "s1", text: "안녕", epoch: 0 });
    expect(parseHelperLine('{"event":"unavailable","session":"s1","reason":"permission_denied"}')).toEqual({ kind: "unavailable", session: "s1", reason: "permission_denied" });
    expect(parseHelperLine('{"event":"unavailable","session":"s1","reason":"no_on_device_model"}')).toEqual({ kind: "unavailable", session: "s1", reason: "no_on_device_model" });
    expect(parseHelperLine('{"event":"unavailable","session":"s1","reason":"busy"}')).toEqual({ kind: "unavailable", session: "s1", reason: "busy" });
    expect(parseHelperLine('{"event":"unavailable","session":"s1","reason":"bogus"}')).toBeNull();
    expect(parseHelperLine("not json")).toBeNull();
  });

  it("locates the helper in Contents/MacOS when packaged and dist/ when unpackaged", () => {
    const packagedPath = path.join("/app/Contents/MacOS", "hide-live-speech");
    const devPath = path.join("/repo/desktop/dist", "hide-live-speech");
    const present = new Set([packagedPath, devPath]);
    expect(locateLiveSpeechHelper({ packaged: true, executableDir: "/app/Contents/MacOS", distDir: "/repo/desktop/dist", exists: (f) => present.has(f) })).toBe(packagedPath);
    expect(locateLiveSpeechHelper({ packaged: false, executableDir: "/electron", distDir: "/repo/desktop/dist", exists: (f) => present.has(f) })).toBe(devPath);
    expect(locateLiveSpeechHelper({ packaged: true, executableDir: "/missing", distDir: "/missing", exists: (f) => present.has(f) })).toBeNull();
  });
});

describe("LiveSpeechHost", () => {
  it("reports unsupported without spawning on non-macOS systems", () => {
    const helper = fakeHelper();
    const events: LiveSpeechEvent[] = [];
    const logs: Array<[string, LogFields]> = [];
    const host = new LiveSpeechHost({ platform: "win32", helperPath: "/helper", noPrompt: false, log: { event: (n, f) => void logs.push([n, f ?? {}]) }, spawn: helper.spawn });
    host.prewarm("ko-KR");
    host.start({ ownerKey: "win", send: (e) => void events.push(e) }, "s1", "ko-KR");
    expect(helper.counts().spawned).toBe(0);
    expect(events).toEqual([{ kind: "unavailable", session: "s1", reason: "unsupported" }]);
  });

  it("streams commands and PCM16 audio with epoch and back-pressure cap, forwards partials, and logs no spoken words", () => {
    const helper = fakeHelper();
    const events: LiveSpeechEvent[] = [];
    const logs: Array<[string, LogFields]> = [];
    const host = new LiveSpeechHost({ platform: "darwin", helperPath: "/helper", noPrompt: true, log: { event: (n, f) => void logs.push([n, f ?? {}]) }, spawn: helper.spawn });
    const owner = { id: 1 };
    host.start({ ownerKey: owner, send: (e) => void events.push(e) }, "s1", "ko-KR");
    host.audio(owner, "s1", new Uint8Array([0, 0, 1, 0]));
    // Odd byte count, empty buffer, over cap, foreign owner, and over stdin back-pressure cap are dropped.
    host.audio(owner, "s1", new Uint8Array([0, 0, 1]));
    host.audio(owner, "s1", new Uint8Array(MAX_AUDIO_BYTES + 2));
    host.audio({ id: 2 }, "s1", new Uint8Array([0, 0]));
    helper.setPendingBytes(MAX_PENDING_AUDIO_BYTES + 1);
    host.audio(owner, "s1", new Uint8Array([9, 9]));
    // Commands are never dropped by audio back-pressure.
    host.confirm(owner, "s1", 1234.6, 1);
    host.reset(owner, "s1", 2);
    helper.setPendingBytes(0);

    helper.handlers()!.onLine('{"event":"ready","session":"s1","locale":"ko-KR"}');
    helper.handlers()!.onLine('{"event":"partial","session":"s1","text":"비밀 단어","epoch":1}');
    // Stale session event is ignored.
    helper.handlers()!.onLine('{"event":"partial","session":"old","text":"무시","epoch":0}');

    expect(events).toEqual([
      { kind: "ready", session: "s1", locale: "ko-KR" },
      { kind: "partial", session: "s1", text: "비밀 단어", epoch: 1 },
    ]);
    expect(JSON.stringify(logs)).not.toContain("비밀");

    const frames = decodeFrames(helper.written);
    expect(frames.map((f) => (f.kind === 1 ? JSON.parse(f.payload.toString("utf8")) : { audio: f.payload.length }))).toEqual([
      { op: "start", session: "s1", language: "ko-KR", noPrompt: true },
      { audio: 4 },
      { op: "confirm", session: "s1", endMs: 1235, epoch: 1 },
      { op: "reset", session: "s1", epoch: 2 },
    ]);

    host.stopSession(owner, "s1");
    host.stop();
    expect(helper.counts()).toEqual({ spawned: 1, ended: 1, killed: 1 });
  });

  it("refuses a start from a second window while another owner holds the helper, keeping the first window live", () => {
    const helper = fakeHelper();
    const owner1 = { window: "main" };
    const owner2 = { window: "ask" };
    const events1: LiveSpeechEvent[] = [];
    const events2: LiveSpeechEvent[] = [];
    const logs: Array<[string, LogFields]> = [];
    const host = new LiveSpeechHost({ platform: "darwin", helperPath: "/helper", noPrompt: false, log: { event: (n, f) => void logs.push([n, f ?? {}]) }, spawn: helper.spawn });

    host.start({ ownerKey: owner1, send: (e) => void events1.push(e) }, "s1", "ko-KR");
    const writesAfterOwner1 = helper.written.length;

    // Second window presses 🎤 while main window is dictating: refused with busy, helper untouched.
    host.start({ ownerKey: owner2, send: (e) => void events2.push(e) }, "s2", "ko-KR");
    expect(events2).toEqual([{ kind: "unavailable", session: "s2", reason: "busy" }]);
    expect(helper.written.length).toBe(writesAfterOwner1);

    // First window keeps streaming audio and receiving partials uninterrupted.
    host.audio(owner1, "s1", new Uint8Array([1, 2, 3, 4]));
    helper.handlers()!.onLine('{"event":"partial","session":"s1","text":"계속 말함","epoch":0}');
    expect(events1).toEqual([{ kind: "partial", session: "s1", text: "계속 말함", epoch: 0 }]);

    // Once first window ends or crashes (ownerGone), the second window can take the helper.
    host.ownerGone(owner1);
    host.start({ ownerKey: owner2, send: (e) => void events2.push(e) }, "s3", "ko-KR");
    expect(decodeFrames(helper.written).at(-1)?.payload.toString("utf8")).toBe('{"op":"start","session":"s3","language":"ko-KR","noPrompt":false}');
  });

  it("prewarms the helper once per language on focus without interrupting active sessions and re-prewarms after helper exit", () => {
    const helper = fakeHelper();
    const events: LiveSpeechEvent[] = [];
    const logs: Array<[string, LogFields]> = [];
    const host = new LiveSpeechHost({ platform: "darwin", helperPath: "/helper", noPrompt: false, log: { event: (n, f) => void logs.push([n, f ?? {}]) }, spawn: helper.spawn });

    host.prewarm("ko-KR");
    host.prewarm("ko-KR"); // deduplicated on same live helper
    host.prewarm("en-US"); // new language warms
    expect(helper.counts().spawned).toBe(1);
    expect(decodeFrames(helper.written).map((f) => JSON.parse(f.payload.toString("utf8")))).toEqual([
      { op: "prewarm", language: "ko-KR" },
      { op: "prewarm", language: "en-US" },
    ]);

    // Active session blocks prewarm so it never disturbs dictation.
    const owner = { id: 1 };
    host.start({ ownerKey: owner, send: (e) => void events.push(e) }, "s1", "ko-KR");
    const writesDuringActive = helper.written.length;
    host.prewarm("ja-JP");
    expect(helper.written.length).toBe(writesDuringActive);

    // After helper crashes, prewarm spawns a fresh helper and warms again.
    helper.handlers()!.onExit(null, "SIGKILL", null);
    host.prewarm("en-US");
    expect(helper.counts().spawned).toBe(2);
    expect(decodeFrames(helper.written).at(-1)?.payload.toString("utf8")).toBe('{"op":"prewarm","language":"en-US"}');
  });

  it("notifies the active session unavailable on permission denial, no on-device model, or helper crash, and recovers cleanly", () => {
    const helper = fakeHelper();
    const events: LiveSpeechEvent[] = [];
    const logs: Array<[string, LogFields]> = [];
    const host = new LiveSpeechHost({ platform: "darwin", helperPath: "/helper", noPrompt: false, log: { event: (n, f) => void logs.push([n, f ?? {}]) }, spawn: helper.spawn });
    const owner = { id: 1 };

    host.start({ ownerKey: owner, send: (e) => void events.push(e) }, "s1", "ja-JP");
    helper.handlers()!.onLine('{"event":"unavailable","session":"s1","reason":"no_on_device_model"}');
    expect(events).toEqual([{ kind: "unavailable", session: "s1", reason: "no_on_device_model" }]);
    // Audio after unavailable is dropped.
    const writtenBefore = helper.written.length;
    host.audio(owner, "s1", new Uint8Array([1, 2]));
    expect(helper.written.length).toBe(writtenBefore);

    // Helper crash during an active session informs the owner and respawns on the next session.
    host.start({ ownerKey: owner, send: (e) => void events.push(e) }, "s2", "ko-KR");
    helper.handlers()!.onExit(null, "SIGABRT", null);
    expect(events.at(-1)).toEqual({ kind: "unavailable", session: "s2", reason: "failed" });
    host.start({ ownerKey: owner, send: (e) => void events.push(e) }, "s3", "ko-KR");
    expect(helper.counts().spawned).toBe(2);
    host.ownerGone(owner);
    expect(decodeFrames(helper.written).at(-1)?.payload.toString("utf8")).toBe('{"op":"stop","session":"s3"}');
  });

  it("round-trips framed stdin/stdout through a real Node stream child via spawn.ts", async () => {
    const lines: string[] = [];
    const done = new Promise<void>((resolve) => {
      const child = startStreamChild(
        process.execPath,
        [
          "-e",
          `const chunks = [];
           process.stdin.on("data", (d) => {
             chunks.push(d);
             const all = Buffer.concat(chunks);
             if (all.length >= 5) {
               const len = all.readUInt32BE(1);
               if (all.length >= 5 + len) {
                 const msg = JSON.parse(all.subarray(5, 5 + len).toString("utf8"));
                 process.stdout.write(JSON.stringify({ event: "partial", session: msg.session, text: "안녕", epoch: 0 }) + "\\n");
                 process.exit(0);
               }
             }
           });`,
        ],
        {
          onLine: (line) => void lines.push(line),
          onExit: () => resolve(),
        },
      );
      child.write(encodeCommandFrame({ op: "start", session: "real-1", language: "ko-KR" }));
    });
    await done;
    expect(lines.map(parseHelperLine)).toEqual([{ kind: "partial", session: "real-1", text: "안녕", epoch: 0 }]);
  });
});
