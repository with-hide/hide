// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { SentAttachment } from "./deskComposer";
import { clearPending, configureFileBytes, receiveBytes, receiveBytesError, receiveBytesRefusal } from "./fileBytes";
import { forgetSentPictures, KEPT_PICTURES, type PictureReads, useSentPictures } from "./sentPictures";

let reads: Record<string, unknown>[];
let roots: Root[];
let made: number;
const original = { createObjectURL: URL.createObjectURL, revokeObjectURL: URL.revokeObjectURL };
let revoked: string[];

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  reads = [];
  roots = [];
  made = 0;
  revoked = [];
  configureFileBytes((event) => { reads.push(event.payload as Record<string, unknown>); });
  // A test window makes no object addresses; each picture gets its own stand-in.
  Object.assign(URL, { createObjectURL: () => `blob:${++made}`, revokeObjectURL: (url: string) => { revoked.push(url); } });
});

afterEach(async () => {
  for (const root of roots) await act(async () => root.unmount());
  clearPending("test_cleanup");
  forgetSentPictures();
  Object.assign(URL, original);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const sent = (index: number): SentAttachment => ({ name: `shot ${index}.png`, size: null, preview: null, stored: `0f8fad5b-d9cb-469f-a165-70867728950e-${index}-shot.png` });

function Pictures({ files, device, options }: { files: readonly SentAttachment[]; device: string | null; options?: PictureReads }) {
  const drawn = useSentPictures(files, device, options);
  return <ul>{drawn.map((file) => <li key={file.stored ?? file.name} data-picture={file.preview ?? ""} />)}</ul>;
}

/** Draws `files` as one message's row (a Hide Bot row's with `options`) and answers what its pictures show now. */
async function draw(files: readonly SentAttachment[], device: string | null = null, options?: PictureReads) {
  const container = document.createElement("div");
  const root = createRoot(container);
  roots.push(root);
  await act(async () => root.render(<Pictures files={files} device={device} options={options} />));
  return { shown: () => Array.from(container.querySelectorAll("li"), (item) => item.getAttribute("data-picture")), root };
}

async function answer(read: Record<string, unknown>, bytes: number[] = [1, 2, 3]) {
  await act(async () => receiveBytes(frame(read, bytes)));
}

/** The frame hided sends for `read`: its JSON header, then the bytes. */
function frame(read: Record<string, unknown>, bytes: number[]): ArrayBuffer {
  const header = new TextEncoder().encode(JSON.stringify({ type: "file_bytes", request_id: read.request_id, path: read.path, offset: 0, total: bytes.length, eof: true }));
  const frame = new Uint8Array(4 + header.length + bytes.length);
  new DataView(frame.buffer).setUint32(0, header.length, false);
  frame.set(header, 4);
  frame.set(bytes, 4 + header.length);
  return frame.buffer;
}

it("reads one picture at a time, by its name alone, and only pictures", async () => {
  const log: SentAttachment = { name: "install.log", size: null, preview: null, stored: "0f8fad5b-d9cb-469f-a165-70867728950e-9-install.log" };
  const { shown } = await draw([sent(0), log, sent(1)], "mini");
  expect(reads).toEqual([{ request_id: expect.any(String), path: sent(0).stored, sent: true, offset: 0, length: 20 * 1024 * 1024, device_id: "mini" }]);
  await answer(reads[0]!);
  expect(reads.map((read) => read.path)).toEqual([sent(0).stored, sent(1).stored]);
  await answer(reads[1]!);
  expect(shown()).toEqual(["blob:1", "", "blob:2"]);
});

it("asks again after a failure that may pass, gives up after three, and never asks again for a file that is gone", async () => {
  vi.useFakeTimers();
  const { shown } = await draw([sent(0), sent(1)]);
  await act(async () => receiveBytesRefusal(sent(0).stored!, "not_found"));
  expect(reads.map((read) => read.path)).toEqual([sent(0).stored, sent(1).stored]);
  for (const wait of [2_000, 8_000, 30_000]) {
    await act(async () => receiveBytesError({ request_id: reads.at(-1)!.request_id as string, reason: "read_failed" }));
    const asked = reads.length;
    await act(async () => { vi.advanceTimersByTime(wait - 1); });
    expect(reads).toHaveLength(asked);
    await act(async () => { vi.advanceTimersByTime(1); });
    expect(reads).toHaveLength(asked + 1);
    expect(reads.at(-1)!.path).toBe(sent(1).stored);
  }
  await act(async () => receiveBytesError({ request_id: reads.at(-1)!.request_id as string, reason: "read_failed" }));
  await act(async () => { vi.advanceTimersByTime(60_000); });
  expect(reads).toHaveLength(5);
  expect(shown()).toEqual(["", ""]);
});

it("counts a read with no answer as failed, so the pictures behind it are still read", async () => {
  vi.useFakeTimers();
  await draw([sent(0), sent(1)]);
  expect(reads).toHaveLength(1);
  await act(async () => { vi.advanceTimersByTime(30_000); });
  expect(reads.map((read) => read.path)).toEqual([sent(0).stored, sent(1).stored]);
});

it("never lets go of a picture a row shows, and makes room only from the ones no row shows", async () => {
  const shownFiles = Array.from({ length: KEPT_PICTURES }, (_, index) => sent(index));
  const first = await draw(shownFiles);
  for (let index = 0; index < KEPT_PICTURES; index += 1) await answer(reads[index]!);
  expect(first.shown().every((picture) => picture?.startsWith("blob:"))).toBe(true);
  // Every kept picture is shown: one more is not read, and none shown is let go of.
  const extra = await draw([sent(KEPT_PICTURES)]);
  expect(reads).toHaveLength(KEPT_PICTURES);
  expect(revoked).toEqual([]);
  expect(extra.shown()).toEqual([""]);
  // Once their row is gone, the oldest makes room for the next picture a row shows.
  await act(async () => first.root.unmount());
  const later = await draw([sent(KEPT_PICTURES + 1)]);
  expect(reads.at(-1)!.path).toBe(sent(KEPT_PICTURES + 1).stored);
  expect(revoked).toEqual(["blob:1"]);
  await answer(reads.at(-1)!);
  expect(later.shown()).toEqual([`blob:${KEPT_PICTURES + 1}`]);
});

it("reads a Hide Bot row's pictures only while it is on screen, and behind the open conversation's", async () => {
  const off = await draw([sent(0)], null, { read: false, later: true });
  expect(reads).toEqual([]);
  expect(off.shown()).toEqual([""]);
  await draw([sent(1), sent(2)], null, { later: true });
  await draw([sent(3)]);
  await answer(reads[0]!);
  expect(reads.map((read) => read.path)).toEqual([sent(1).stored, sent(3).stored]);
});

it("lets go of the pictures Hide Bot rows show so the open conversation's are still drawn at the bound", async () => {
  const rows = await draw(Array.from({ length: KEPT_PICTURES }, (_, index) => sent(index)), null, { later: true });
  for (let index = 0; index < KEPT_PICTURES; index += 1) await answer(reads[index]!);
  const conversation = await draw([sent(KEPT_PICTURES)]);
  expect(revoked).toEqual(["blob:1"]);
  await answer(reads.at(-1)!);
  expect(conversation.shown()).toEqual([`blob:${KEPT_PICTURES + 1}`]);
  // The row's picture let go of stays its name: with every kept picture shown, a row's read makes no room.
  expect(rows.shown()[0]).toBe("");
  expect(reads).toHaveLength(KEPT_PICTURES + 1);
});

it("admits the open conversation's picture past Hide Bot rows' reads still waiting at the bound, and reads it next", async () => {
  await draw(Array.from({ length: KEPT_PICTURES }, (_, index) => sent(index)), null, { later: true });
  expect(reads).toHaveLength(1);
  const conversation = await draw([sent(KEPT_PICTURES)]);
  await answer(reads[0]!);
  expect(reads[1]!.path).toBe(sent(KEPT_PICTURES).stored);
  await answer(reads[1]!);
  expect(conversation.shown()).toEqual(["blob:2"]);
});

it("asks for none of a row's waiting pictures once the row is gone", async () => {
  const rows = await draw([sent(0), sent(1), sent(2)], null, { later: true });
  await act(async () => rows.root.unmount());
  await answer(reads[0]!);
  expect(reads.map((read) => read.path)).toEqual([sent(0).stored]);
});

it("moves a picture a row queued ahead of the other rows' when the conversation asks for it", async () => {
  await draw([sent(0), sent(1), sent(2)], null, { later: true });
  await draw([sent(2)]);
  await answer(reads[0]!);
  expect(reads.map((read) => read.path)).toEqual([sent(0).stored, sent(2).stored]);
});

it("moves the one live read of a picture let go of while it waited and asked for again, when the conversation asks for it", async () => {
  await draw(Array.from({ length: KEPT_PICTURES - 1 }, (_, index) => sent(index)), null, { later: true });
  const last = await draw([sent(KEPT_PICTURES - 1)], null, { later: true });
  // The conversation's picture takes the room of the oldest row picture still waiting, `shot 1`.
  await draw([sent(KEPT_PICTURES)]);
  // The last row leaves the screen, and a row asks for `shot 1` again in the room it left.
  await act(async () => last.root.unmount());
  await draw([sent(1)], null, { later: true });
  // Its thread opens: the conversation asks for `shot 1` too.
  await draw([sent(1)]);
  // Each next read starts as the answer before it settles, before any row draws again and asks once more, as in a
  // browser, where a row's effects run after the frame is painted: one act holds the effects back until it ends.
  let asked: unknown[] = [];
  await act(async () => {
    for (const at of [0, 1]) {
      receiveBytes(frame(reads[at]!, [1, 2, 3]));
      for (let tick = 0; tick < 5; tick += 1) await Promise.resolve();
    }
    asked = reads.map((read) => read.path);
  });
  expect(asked).toEqual([sent(0).stored, sent(KEPT_PICTURES).stored, sent(1).stored]);
});
