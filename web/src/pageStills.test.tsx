// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { configureFileBytes, receiveBytes, receiveBytesRefusal } from "./fileBytes";
import { FAILED_STILLS_CAP, StillReaderContext, markStillFailed, shellStills, useFailedStills, useStillDrawable, useStillPicture, type StillReader } from "./pageStills";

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

async function mount(reader: StillReader, stills: string[]) {
  const host = document.createElement("div");
  const root = createRoot(host);
  await act(async () => {
    root.render(<StillReaderContext.Provider value={reader}>{stills.map((still, index) => <Picture key={index} still={still} />)}</StillReaderContext.Provider>);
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

it("marks a picture that cannot be read failed, so its View draws its name", async () => {
  const reader: StillReader = () => Promise.reject(new Error("not_found"));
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
