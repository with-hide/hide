// @vitest-environment jsdom
import { Blob as NodeBlob } from "node:buffer";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MAX_FILE_BYTES } from "./attachments";
import { dropTrayFiles, letGoTrays, moveTray, sessionTrayKey, useComposerTray, type ComposerTray } from "./deskComposer";
import "./sessionDraftSends";
import { useShellStore } from "./store";

// The kept trays: the one store every box that outlives its panel keeps its files in (`keptTrays`).
let roots: Root[] = [];
let created = 0;
const originals = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
let saved: ReturnType<typeof useShellStore.getState>;

beforeEach(() => {
  saved = useShellStore.getState();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  created = 0;
  URL.createObjectURL = vi.fn(() => `blob:preview-${(created += 1)}`);
  URL.revokeObjectURL = vi.fn();
});

afterEach(async () => {
  for (const root of roots) await act(async () => root.unmount());
  roots = [];
  letGoTrays(() => true);
  useShellStore.setState(saved, true);
  URL.createObjectURL = originals.create;
  URL.revokeObjectURL = originals.revoke;
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

function Box({ keep, device = null, hold }: { keep: string; device?: string | null; hold: (tray: ComposerTray) => void }) {
  const tray = useComposerTray(keep, device);
  hold(tray);
  return <ul>{tray.files.map((file) => <li key={file.id} data-file={file.name} data-state={file.state} />)}</ul>;
}

/** A box on `keep`, standing until `unmount`. */
async function stand(keep: string, device: string | null = null) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  roots.push(root);
  let tray!: ComposerTray;
  const draw = (next: string, nextDevice: string | null = device) => act(async () => root.render(<Box keep={next} device={nextDevice} hold={(held) => { tray = held; }} />));
  await draw(keep);
  return { container, draw, tray: () => tray, unmount: () => act(async () => root.unmount()) };
}

/** A picture of three bytes, said to weigh `size`. */
function picture(name: string, size = 3): File {
  const bytes = new Uint8Array([1, 2, 3]);
  const file = new File([bytes], name, { type: "image/png" });
  Object.defineProperty(file, "size", { value: size });
  file.stream = () => new NodeBlob([bytes]).stream() as ReadableStream<Uint8Array<ArrayBuffer>>;
  return file;
}

async function attach(box: Awaited<ReturnType<typeof stand>>, name: string, size?: number) {
  await act(async () => box.tray().add([picture(name, size)]));
  await vi.waitFor(() => expect(box.container.querySelector(`[data-file="${name}"][data-state="ready"]`)).not.toBeNull());
}

it("finishes a pick still reading when its start joins a thread with a tray of its own", async () => {
  const start = await stand("start:9:4");
  const reply = await stand("thread:7");
  await attach(reply, "other.png");
  const picked = picture("later.png");
  let finish!: () => void;
  picked.stream = () => new ReadableStream({ start(controller) {
    finish = () => { controller.enqueue(new Uint8Array([4, 5, 6])); controller.close(); };
  } });
  await act(async () => start.tray().add([picked]));
  await act(async () => moveTray("start:9:4", "thread:7"));
  await start.unmount();
  await act(async () => finish());
  expect(reply.tray().outgoing()?.map(({ name, bytes }) => [name, ...bytes])).toEqual([["other.png", 1, 2, 3], ["later.png", 4, 5, 6]]);
});

// Contract B22: a box keeps its files for as long as the window lives; what is capped is their weight together.
it("never lets a tray go for the cap while a box shows it or a new thread's line stands for it, and lets the one left longest ago go, its thumbnail with it", async () => {
  const shown = await stand("bot:hide");
  await attach(shown, "desk.png", MAX_FILE_BYTES);
  const draft = await stand("start:9:4");
  await attach(draft, "draft.png", MAX_FILE_BYTES);
  await draft.unmount();
  const oldest = await stand("thread:0");
  await attach(oldest, "oldest.png", MAX_FILE_BYTES);
  await oldest.unmount();
  const oldestPreview = vi.mocked(URL.createObjectURL).mock.results[2]!.value;
  // Sixteen of the largest files are what the trays hold together: the three above and fourteen more pass it by one.
  for (let thread = 1; thread <= 14; thread += 1) {
    const box = await stand(`thread:${thread}`);
    await attach(box, `${thread}.png`, MAX_FILE_BYTES);
    await box.unmount();
  }
  expect(shown.container.querySelector('[data-file="desk.png"]')).not.toBeNull();
  expect(vi.mocked(URL.revokeObjectURL)).toHaveBeenCalledWith(oldestPreview);
  expect((await stand("thread:0")).container.querySelector("[data-file]")).toBeNull();
  expect((await stand("start:9:4")).container.querySelector('[data-file="draft.png"]')).not.toBeNull();
  expect((await stand("thread:1")).container.querySelector('[data-file="1.png"]')).not.toBeNull();
});

it("sends a kept tray's own bytes when a box moves to another key that holds files", async () => {
  const other = await stand("session:b");
  await attach(other, "b.png");
  await other.unmount();
  const box = await stand("session:a");
  await attach(box, "a.png");
  await box.draw("session:b");
  expect(box.tray().outgoing()?.map((file) => [file.name, file.bytes.length])).toEqual([["b.png", 3]]);
  // A file added now keeps the bytes of the one already there.
  await attach(box, "c.png");
  expect(box.tray().outgoing()?.map((file) => [file.name, file.bytes.length])).toEqual([["b.png", 3], ["c.png", 3]]);
});

it("lets a tray go with its thumbnail when a send took its files or its pane left, and names the device the pane is on", async () => {
  const box = await stand("session:p", null);
  await attach(box, "a.png");
  await box.draw("session:p", "mini");
  const seen: [string, string | null][] = [];
  letGoTrays((key, device) => { seen.push([key, device]); return false; });
  expect(seen).toEqual([["session:p", "mini"]]);
  // A device the pane's machine is not resolved to for a moment never replaces the one it was.
  await box.draw("session:p", null);
  await attach(box, "b.png");
  seen.length = 0;
  letGoTrays((key, device) => { seen.push([key, device]); return false; });
  expect(seen).toEqual([["session:p", "mini"]]);

  const [first] = box.tray().files;
  dropTrayFiles("session:p", [first!.id]);
  expect(vi.mocked(URL.revokeObjectURL)).toHaveBeenCalledWith(first!.preview);
  await vi.waitFor(() => expect(box.container.querySelectorAll("[data-file]")).toHaveLength(1));
  const [second] = box.tray().files;
  await act(async () => letGoTrays((key) => key === "session:p"));
  expect(vi.mocked(URL.revokeObjectURL)).toHaveBeenCalledWith(second!.preview);
  expect(box.container.querySelectorAll("[data-file]")).toHaveLength(0);
});

// A connected device's pane: its files stay while the device says nothing of its own and go once it is connected
// without the pane, as the pane's words do (`sessionPaneLeft`).
it("keeps a device pane's files while the device has no session and lets them go once it is connected without the pane", async () => {
  const pane = "remote:mini:pane:w2:p7";
  // The device's machine is not resolved while the box is drawn; the box stands on the pane's one key all the same.
  const box = await stand(sessionTrayKey(pane), null);
  await attach(box, "a.png");
  await box.draw(sessionTrayKey(pane), "mini");
  const remote = (state: string, agents: { pane_id: string }[] | null) => ({ connection: "live", agents: [], rest: { status: { remote: [{ target_id: "mini", state, session: agents ? { agents } : null }] } } }) as never;
  await act(async () => useShellStore.setState(remote("not_connected", null)));
  expect(box.container.querySelectorAll("[data-file]")).toHaveLength(1);
  await act(async () => useShellStore.setState(remote("connected", [{ pane_id: pane }])));
  expect(box.container.querySelectorAll("[data-file]")).toHaveLength(1);
  await act(async () => useShellStore.setState(remote("connected", [])));
  expect(box.container.querySelectorAll("[data-file]")).toHaveLength(0);
});

// Review round 2, O1: past what the kept boxes may hold, with only new threads' files left (which are never let go), a new
// file is refused with its reason rather than kept without end.
it("refuses a file past what kept boxes hold together once only new threads' files are left to keep", async () => {
  for (let item = 1; item <= 16; item += 1) {
    const draft = await stand(`start:9:${item}`);
    await attach(draft, `${item}.png`, MAX_FILE_BYTES);
    await draft.unmount();
  }
  const box = await stand("thread:1");
  await act(async () => box.tray().add([picture("late.png", MAX_FILE_BYTES)]));
  expect(box.container.querySelector('[data-file="late.png"]')?.getAttribute("data-state")).toBe("kept_full");
});
