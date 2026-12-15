// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { BytesUnsent, configureFileBytes, receiveBytes, receiveBytesRefusal } from "./fileBytes";
import { useShellStore } from "./store";
import { create } from "zustand";
import { FAILED_STILLS_CAP, StillReaderContext, markStillFailed, shellStillSource, shellStills, useFailedStills, useStillDrawable, useStillPicture, type StillReader, type StillSource } from "./pageStills";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

const NAME = "0123456789abcdef0123456789abcdef";

/** The frame hided sends: 4-byte big-endian header length, header JSON, bytes. */
function frame(header: Record<string, unknown>, bytes: number[]): ArrayBuffer {
  const json = new TextEncoder().encode(JSON.stringify(header));
  const out = new Uint8Array(4 + json.length + bytes.length);
  new DataView(out.buffer).setUint32(0, json.length, false);
  out.set(json, 4);
  out.set(bytes, 4 + json.length);
  return out.buffer;
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  let made = 0;
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => `blob:still-${(made += 1)}`, revokeObjectURL: () => {} }));
  useFailedStills.setState({ failed: new Set() });
  useShellStore.setState({ connection: "live" });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

it("reads a kept picture by its name over the shell socket as a JPEG, and a name not kept rejects", async () => {
  const events: Record<string, unknown>[] = [];
  configureFileBytes((event) => {
    events.push(event.payload as Record<string, unknown>);
  });
  const read = shellStills(NAME);
  expect(events[0]).toMatchObject({ path: NAME, still: true, offset: 0, length: null });
  receiveBytes(frame({ type: "file_bytes", request_id: events[0]!.request_id, path: NAME, offset: 0, total: 3, eof: true }, [0xff, 0xd8, 0xff]));
  const blob = await read;
  expect(blob.type).toBe("image/jpeg");
  expect(blob.size).toBe(3);

  const gone = shellStills("ffffffffffffffffffffffffffffffff");
  receiveBytesRefusal("ffffffffffffffffffffffffffffffff", "not_found");
  await expect(gone).rejects.toThrow("not_found");
});

function Picture({ still }: { still: string }) {
  const src = useStillPicture(still);
  const drawable = useStillDrawable()(still);
  return <i data-src={src ?? ""} data-drawable={String(drawable)} />;
}

async function mount(reader: StillReader, stills: string[], useLive: StillSource["useLive"] = shellStillSource.useLive) {
  const host = document.createElement("div");
  const root = createRoot(host);
  const source: StillSource = { read: reader, useLive };
  await act(async () => {
    root.render(<StillReaderContext.Provider value={source}>{stills.map((still, index) => <Picture key={index} still={still} />)}</StillReaderContext.Provider>);
  });
  await act(async () => {});
  return { host, unmount: () => act(() => root.unmount()) };
}

it("reads a picture once for every part drawing it at the same time", async () => {
  const reader = vi.fn<StillReader>(() => Promise.resolve(new Blob(["x"], { type: "image/jpeg" })));
  const { host, unmount } = await mount(reader, [NAME, NAME]);
  expect(reader).toHaveBeenCalledTimes(1);
  const drawn = [...host.querySelectorAll("i")].map((part) => part.dataset.src);
  expect(drawn).toEqual([drawn[0], drawn[0]]);
  expect(drawn[0]).toMatch(/^blob:/);
  await unmount();
});

it("reads a picture again once the socket is live after a read no socket carried, and marks none failed", async () => {
  let reads = 0;
  const reader: StillReader = () => {
    reads += 1;
    return reads === 1 ? Promise.reject(new BytesUnsent("socket_closed")) : Promise.resolve(new Blob(["x"], { type: "image/jpeg" }));
  };
  const { host, unmount } = await mount(reader, [NAME]);
  expect(reads).toBe(1);
  expect(host.querySelector("i")!.dataset.src).toBe("");
  expect(useFailedStills.getState().failed.has(NAME)).toBe(false);
  await act(async () => useShellStore.setState({ connection: "reconnecting" }));
  expect(host.querySelector("i")!.dataset.src).toBe("");
  await act(async () => useShellStore.setState({ connection: "live" }));
  await act(async () => {});
  expect(reads).toBe(2);
  expect(host.querySelector("i")!.dataset.src).toMatch(/^blob:/);
  expect(host.querySelector("i")!.dataset.drawable).toBe("true");
  await unmount();
});

it("draws no address while the socket is not live", async () => {
  const reader = vi.fn<StillReader>(() => Promise.resolve(new Blob(["x"], { type: "image/jpeg" })));
  const { host, unmount } = await mount(reader, [NAME]);
  expect(host.querySelector("i")!.dataset.src).toMatch(/^blob:/);
  await act(async () => useShellStore.setState({ connection: "reconnecting" }));
  expect(host.querySelector("i")!.dataset.src).toBe("");
  await unmount();
});

it("reads by the liveness its source hands in, as the phone's link, not the shell's socket", async () => {
  useShellStore.setState({ connection: "reconnecting" });
  const link = create<{ connected: boolean }>(() => ({ connected: false }));
  const reader = vi.fn<StillReader>(() => Promise.resolve(new Blob(["x"], { type: "image/jpeg" })));
  const { host, unmount } = await mount(reader, [NAME], () => link((state) => state.connected));
  expect(reader).not.toHaveBeenCalled();
  expect(host.querySelector("i")!.dataset.src).toBe("");
  await act(async () => link.setState({ connected: true }));
  await act(async () => {});
  expect(reader).toHaveBeenCalledTimes(1);
  expect(host.querySelector("i")!.dataset.src).toMatch(/^blob:/);
  await unmount();
});

it("marks a picture whose name is refused failed, so its View draws its name", async () => {
  const reader: StillReader = () => Promise.reject(new Error("outside_checkout"));
  const { host, unmount } = await mount(reader, [NAME]);
  expect(host.querySelector("i")!.dataset.drawable).toBe("false");
  expect(useFailedStills.getState().failed.has(NAME)).toBe(true);
  await unmount();
});

it("keeps at most the cap of failed names, the oldest out first", () => {
  for (let index = 0; index <= FAILED_STILLS_CAP; index += 1) markStillFailed(`name-${index}`);
  const failed = useFailedStills.getState().failed;
  expect(failed.size).toBe(FAILED_STILLS_CAP);
  expect(failed.has("name-0")).toBe(false);
  expect(failed.has(`name-${FAILED_STILLS_CAP}`)).toBe(true);
});
