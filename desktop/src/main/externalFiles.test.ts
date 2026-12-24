import fs from "node:fs";
import fsp from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { afterAll, describe, expect, it, vi } from "vitest";
import judgement from "../../../contracts/outside-judgement.json";
import kinds from "../../../contracts/outside-kinds.json";
import { HTML_EXTENSIONS } from "../../../web/src/address";
import {
  ExternalFiles, MAX_ASLEEP_FILES, MAX_AWAKE_FILES, MAX_EXTERNAL_TEXT_BYTES, MAX_REMEMBERED_FILES, MAX_WAKES_JUDGING, PAGE_SLOTS, UNNAMED_GRANT_GRACE_MS, WAKE_JUDGE_MS,
  agentOpen, clickedRoute, externalPartition, externalRoute, outsideFilesPath, outsideFilesStore, parseHandedOver, parseRemembered, type LetGo,
} from "./externalFiles";

// The physical spelling `fs.realpath` answers, as the shell's probe sends it.
const root = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hide-external-files-")));
afterAll(() => fs.rmSync(root, { recursive: true, force: true }));

function file(name: string, contents: string | Uint8Array, mode = 0o644): string {
  const target = path.join(root, name);
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, contents);
  fs.chmodSync(target, mode);
  return target;
}

const MACH_O = new Uint8Array([0xcf, 0xfa, 0xed, 0xfe, 0, 0, 0, 0]);

/** A store in memory: `value` is what the last write wrote, as the app data file would hold. */
function memory(initial: unknown = null) {
  const store = { value: initial, read: () => store.value, write: (value: unknown) => { store.value = value; } };
  return store;
}

/** A window's outside files over `store`, with its log, clock and forgetting seen by the test. */
function remembered({ log = vi.fn(), now, store = memory(), forgot = vi.fn() }: { log?: ReturnType<typeof vi.fn>; now?: () => number; store?: ReturnType<typeof memory>; forgot?: () => void } = {}) {
  return new ExternalFiles(log, store, forgot, now);
}

describe("externalRoute", () => {
  it("opens a viewer's files in Hide, a script as text, and an HTML file as a page or its source", async () => {
    expect(await externalRoute(file("shot.png", "png"), false)).toEqual({ action: "grant", kind: "image" });
    expect(await externalRoute(file("notes.txt", "hello\n"), false)).toEqual({ action: "grant", kind: "text" });
    expect(await externalRoute(file("run.sh", "#!/bin/sh\necho hi\n", 0o755), false)).toEqual({ action: "grant", kind: "text" });
    expect(await externalRoute(file("tool.py", "print('hi')\n"), false)).toEqual({ action: "grant", kind: "text" });
    expect(await externalRoute(file("page.html", "<p>hi</p>"), false)).toEqual({ action: "grant", kind: "html" });
    expect(await externalRoute(file("page.html", "<p>hi</p>"), true)).toEqual({ action: "grant", kind: "text" });
    // A PDF is known by its first bytes, as a checkout file is.
    expect(await externalRoute(file("report", "%PDF-1.7\n"), false)).toEqual({ action: "grant", kind: "pdf" });
    expect(await externalRoute(file("clip.mp4", new Uint8Array([0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70])), false)).toEqual({ action: "grant", kind: "video" });
  });

  it("reveals a program or an installer, and hands audio, a folder and other binaries to the system (D-08, D-10)", async () => {
    expect(await externalRoute(file("tool", MACH_O, 0o755), false)).toEqual({ action: "reveal", reason: "program" });
    expect(await externalRoute(file("setup.pkg", "x"), false)).toEqual({ action: "reveal", reason: "installer" });
    expect(await externalRoute(file("song.mp3", "x"), false)).toEqual({ action: "system", reason: "audio" });
    fs.mkdirSync(path.join(root, "folder"), { recursive: true });
    expect(await externalRoute(path.join(root, "folder"), false)).toEqual({ action: "system", reason: "folder" });
    expect(await externalRoute(file("blob.bin", new Uint8Array([1, 0, 2, 0])), false)).toEqual({ action: "system", reason: "binary" });
  });

  // hided judges the file again on every read it makes for a phone or another computer's screen, by these same cases
  // (`a_file_is_judged_as_the_window_judges_it` in hided/src/outside_files.rs), so the two never disagree.
  it("judges a file as hided does: every case of the shared contract", async () => {
    for (const { name, kind, bytes, shown, fill = 0 } of judgement.cases) {
      const contents = Buffer.concat([Buffer.alloc(fill, "a"), Buffer.from(bytes)]);
      const route = await externalRoute(file(`judged/${name}`, contents), kind !== "html");
      expect(route.action === "grant" && route.kind === kind, `${kind} ${name} ${contents.subarray(0, 16).toString("latin1")}`).toBe(shown);
    }
  });

  it("judges an agent's first open as hided does with no window open, extension and bytes alike", async () => {
    const files = remembered();
    for (const { name, bytes, answer, page = false } of judgement.opens) {
      const opened = await agentOpen(files, file(`first/${name}`, Buffer.from(bytes)), page);
      expect("grant" in opened ? opened.grant.kind : opened.refused, `${name} ${page ? "as its page" : ""}`).toBe(answer);
    }
    expect(HTML_EXTENSIONS).toEqual(kinds.html);
    // Every extension of the table goes where the table says, so neither side can keep a list of its own.
    for (const [listed, answer] of [[kinds.image, "image"], [kinds.video, "video"], [kinds.audio, "unsupported_kind"], [kinds.installer, "unsupported_kind"], [judgement.text_extensions, "text"]] as const) {
      for (const extension of listed) {
        const opened = await agentOpen(files, file(`first/table.${extension}`, "words"), false);
        expect("grant" in opened ? opened.grant.kind : opened.refused, extension).toBe(answer);
      }
    }
    // Its first bytes are text, so what refuses the second is its size alone; the rest is a hole on the disk.
    const large = file("first/large.txt", "words\n".repeat(2_000));
    fs.truncateSync(large, kinds.max_file_bytes);
    expect(await agentOpen(files, large, false)).toMatchObject({ grant: { kind: "text" } });
    fs.truncateSync(large, kinds.max_file_bytes + 1);
    expect(await agentOpen(files, large, false)).toEqual({ refused: "unsupported_kind" });
    fs.rmSync(large);
  });

  it("still grants a file it cannot read, so its tab says it cannot be opened (B16)", async () => {
    expect(await externalRoute(path.join(root, "gone.txt"), false)).toEqual({ action: "grant", kind: "text" });
  });
});

describe("clickedRoute", () => {
  it("grants a file deleted since the hover by its name, so its tab says it cannot be opened (B16)", async () => {
    const gone = path.join(root, "deleted-since.png");
    expect(await clickedRoute(gone, false)).toEqual({ real: gone, route: { action: "grant", kind: "image" } });
    expect(await clickedRoute(path.join(root, "deleted-song.mp3"), false)).toMatchObject({ route: { action: "system", reason: "audio" } });
  });

  it.skipIf(process.platform === "win32")("refuses a path that now resolves through a link swapped in since the hover", async () => {
    const link = path.join(root, "swapped-link.txt");
    fs.symlinkSync(file("elsewhere/target.txt", "not this"), link);
    expect(await clickedRoute(link, false)).toEqual({ refused: "not_physical" });
  });

  it("brings an open file's one grant back when it is clicked again after being deleted (B10, B16)", async () => {
    const files = remembered();
    const notes = file("open-then-deleted.txt", "here");
    const first = files.grant(notes, "text")!;
    fs.rmSync(notes);
    const clicked = await clickedRoute(notes, false);
    expect(clicked).toMatchObject({ route: { action: "grant", kind: "text" } });
    expect(files.grant(notes, "text")).toEqual(first);
    expect(await files.read(first.id)).toEqual({ failure: "ENOENT" });
  });
});

describe("agentOpen", () => {
  const files = () => remembered();

  it("grants what a click would, a page or its text as the command asks, and the physical file behind a link", async () => {
    const held = files();
    const page = await agentOpen(held, file("agent/report.html", "<p>hi</p>"), true);
    expect(page).toMatchObject({ grant: { name: "report.html", kind: "html" } });
    expect(await agentOpen(held, path.join(root, "agent/report.html"), false)).toMatchObject({ grant: { kind: "text" } });
    expect(await agentOpen(held, file("agent/shot.png", "png"), false)).toMatchObject({ grant: { kind: "image" } });
    // The same page again keeps its one grant, so its tab comes forward (B10).
    expect(await agentOpen(held, path.join(root, "agent/report.html"), true)).toEqual(page);
    if (process.platform !== "win32") {
      // An agent writes the path as it has it: `/tmp` is a link on macOS.
      const link = path.join(root, "agent-link");
      fs.symlinkSync(path.join(root, "agent"), link);
      const through = await agentOpen(held, path.join(link, "report.html"), true);
      expect(through).toEqual(page);
      if ("grant" in through) expect(held.get(through.grant.id)?.real).toBe(path.join(root, "agent/report.html"));
    }
  });

  it("refuses what it cannot show with a reason the agent acts on, and opens nothing outside Hide", async () => {
    const held = files();
    expect(await agentOpen(held, path.join(root, "agent/missing.png"), false)).toEqual({ refused: "file_missing" });
    fs.mkdirSync(path.join(root, "agent/folder"), { recursive: true });
    expect(await agentOpen(held, path.join(root, "agent/folder"), false)).toEqual({ refused: "unsupported_kind" });
    expect(await agentOpen(held, file("agent/song.mp3", "x"), false)).toEqual({ refused: "unsupported_kind" });
    expect(await agentOpen(held, file("agent/tool", MACH_O, 0o755), false)).toEqual({ refused: "unsupported_kind" });
    expect(await agentOpen(held, file("agent/notes.md", "# hi\n"), true)).toEqual({ refused: "not_html" });
    if (process.platform !== "win32" && process.getuid?.() !== 0) {
      expect(await agentOpen(held, file("agent/locked.txt", "secret", 0o000), false)).toEqual({ refused: "file_unavailable" });
    }
    expect(held.live()).toEqual([]);
  });

  it("opens past the awake cap by putting the file not seen longest to sleep, and is told no only when every awake file is drawn now", async () => {
    const held = files();
    const first = held.grant(path.join(root, "cap-0.txt"), "text")!;
    for (let index = 1; index < MAX_AWAKE_FILES; index += 1) held.grant(path.join(root, `cap-${index}.txt`), "text");
    expect(await agentOpen(held, file("agent/one-more.txt", "x"), false)).toMatchObject({ grant: { name: "one-more.txt" } });
    expect(held.get(first.id)?.awake).toBeNull();
    held.keep(new Set(held.live()), new Set(held.live()));
    expect(await agentOpen(held, file("agent/two-more.txt", "x"), false)).toEqual({ refused: "outside_files_full" });
  });
});

describe("ExternalFiles", () => {
  it("grants a file once, lets go of what no tab names, and logs no path or name (B10, B14, B22)", async () => {
    const log = vi.fn();
    const files = remembered({ log });
    const shot = file("secret-name.png", "png bytes");
    const granted = files.grant(shot, "image")!;
    expect(granted).toEqual({ id: expect.stringMatching(/^[0-9a-f]{32}$/), name: "secret-name.png", kind: "image" });
    expect(files.grant(shot, "image")).toEqual(granted);
    expect(files.live()).toEqual([granted.id]);
    expect(await files.read(granted.id)).toEqual({ bytes: new Uint8Array(Buffer.from("png bytes")) });

    const letGo = vi.fn();
    files.onLetGo(letGo);
    files.keep(new Set([granted.id]));
    expect(letGo).not.toHaveBeenCalled();
    files.keep(new Set());
    expect(letGo).toHaveBeenCalledWith([{ id: granted.id, slot: null, asleep: false }]);
    expect(files.live()).toEqual([]);
    expect(await files.read(granted.id)).toEqual({ failure: "grant_gone" });
    for (const [, fields] of log.mock.calls) {
      expect(JSON.stringify(fields)).not.toContain("secret-name");
      expect(JSON.stringify(fields)).not.toContain(root);
    }
  });

  it("holds at most the cap awake, and a click past it while every awake file is drawn is told no (B17)", () => {
    const log = vi.fn();
    const files = remembered({ log });
    for (let n = 0; n < MAX_AWAKE_FILES; n += 1) expect(files.grant(path.join(root, `f${n}.txt`), "text")).not.toBeNull();
    files.keep(new Set(files.live()), new Set(files.live()));
    expect(files.grant(path.join(root, "one-more.txt"), "text")).toBeNull();
    expect(log).toHaveBeenLastCalledWith("external.cap_reached", { kind: "text", cap: MAX_AWAKE_FILES });
  });

  it("reads what is on the disk now, and a text past the tab's size as preview-only, as a checkout file", async () => {
    const files = remembered();
    const notes = file("notes.md", "one\n");
    const { id } = files.grant(notes, "text")!;
    fs.writeFileSync(notes, "two\n");
    expect(await files.read(id)).toEqual({ bytes: new Uint8Array(Buffer.from("two\n")) });
    const big = file("big.log", new Uint8Array(MAX_EXTERNAL_TEXT_BYTES + 1).fill(0x61));
    expect(await files.read(files.grant(big, "text")!.id)).toEqual({ preview_only: true });
  });

  it.skipIf(process.platform === "win32")("refuses a read through a link swapped in after the click, and says why in the log alone", async () => {
    const log = vi.fn();
    const files = remembered({ log });
    const target = file("swapped.txt", "mine");
    const { id } = files.grant(target, "text")!;
    fs.rmSync(target);
    fs.symlinkSync(file("elsewhere/other.txt", "not mine"), target);
    expect(await files.read(id)).toEqual({ failure: "not_physical" });
    expect(log).toHaveBeenLastCalledWith("external.read_failed", { grant: id, kind: "text", reason: "not_physical" });
  });

  it("reads a phone's part of the granted file or a file of its folder now, with the file's size, and nothing past the folder or through a link", async () => {
    const files = remembered();
    const page = file("phone/mock.html", "<img src=art/logo.png>");
    file("phone/art/logo.png", "png bytes");
    file("phone-secret.txt", "secret");
    const { id } = files.grant(page, "html")!;
    expect(await files.readPart(id, null, 4)).toEqual({ bytes: new Uint8Array(Buffer.from("<img")), total: 22 });
    // Read again on each ask: what is on the disk now.
    fs.writeFileSync(page, "<p>new</p>");
    expect(await files.readPart(id, null, 1024)).toEqual({ bytes: new Uint8Array(Buffer.from("<p>new</p>")), total: 10 });
    expect(await files.readPart(id, "art/logo.png", 1024)).toEqual({ bytes: new Uint8Array(Buffer.from("png bytes")), total: 9 });
    for (const escape of ["../phone-secret.txt", "art/../../phone-secret.txt", "", "/etc/hosts", "art\\logo.png"]) {
      expect(await files.readPart(id, escape, 1024), escape).toEqual({ failure: "outside_folder" });
    }
    expect(await files.readPart(id, "art/missing.png", 1024)).toEqual({ failure: "ENOENT" });
    expect(await files.readPart("0".repeat(32), null, 1024)).toEqual({ failure: "grant_gone" });
  });

  it.skipIf(process.platform === "win32")("reads a phone's folder file by the desktop page's rule: a link inside the folder is followed, one out of it is refused", async () => {
    const files = remembered();
    const page = file("linked/mock.html", "<p>hi</p>");
    file("linked/build/assets/app.css", "p{}");
    fs.symlinkSync(path.join(root, "linked/build/assets"), path.join(root, "linked/assets"));
    fs.symlinkSync(file("linked-secret.txt", "secret"), path.join(root, "linked/leak.txt"));
    const { id } = files.grant(page, "html")!;
    expect(await files.readPart(id, "assets/app.css", 1024)).toEqual({ bytes: new Uint8Array(Buffer.from("p{}")), total: 3 });
    expect(files.inside(id, path.join(root, "linked/assets/app.css"))).toBe(true);
    expect(await files.readPart(id, "leak.txt", 1024)).toEqual({ failure: "outside_folder" });
    expect(files.inside(id, path.join(root, "linked/leak.txt"))).toBe(false);
  });

  it("reads no folder file for a grant that is not a page: an image or text grant reaches its own file alone", async () => {
    const files = remembered();
    const note = file("notes/todo.md", "# todo");
    file("notes/secret.md", "secret");
    const { id } = files.grant(note, "text")!;
    expect(await files.readPart(id, null, 1024)).toEqual({ bytes: new Uint8Array(Buffer.from("# todo")), total: 6 });
    expect(await files.readPart(id, "secret.md", 1024)).toEqual({ failure: "outside_folder" });
  });

  it("gives nothing of an awake file that turned into something its viewer does not show", async () => {
    const files = remembered();
    const shot = file("turned/shot.png", "png");
    const note = file("turned/note.md", "words");
    const [image, text] = [files.grant(shot, "image")!, files.grant(note, "text")!];
    fs.writeFileSync(shot, MACH_O);
    fs.writeFileSync(note, "%PDF-1.7\n");
    // Judged by the file's first bytes whatever part was asked for.
    expect(await files.readPart(image.id, null, 1024)).toEqual({ failure: "changed" });
    expect(await files.readPart(text.id, null, 2)).toEqual({ failure: "changed" });
    fs.writeFileSync(note, "words again");
    expect(await files.readPart(text.id, null, 5)).toEqual({ bytes: new Uint8Array(Buffer.from("words")), total: 11 });
  });

  it("lets an HTML page's files come from its folder alone, links resolved, while the grant lasts (D-03)", () => {
    const files = remembered();
    const page = file("site/index.html", "<p>hi</p>");
    const style = file("site/css/app.css", "p{}");
    const outside = file("private.txt", "secret");
    const { id } = files.grant(page, "html")!;
    expect(files.pageUrl(id)).toMatch(/^file:\/\/.*index\.html$/);
    expect(files.inside(id, style)).toBe(true);
    expect(files.inside(id, path.join(root, "site", "missing.png"))).toBe(true);
    expect(files.inside(id, outside)).toBe(false);
    expect(files.inside(id, path.join(root, "site", "..", "private.txt"))).toBe(false);
    if (process.platform !== "win32") {
      fs.symlinkSync(outside, path.join(root, "site", "link.txt"));
      expect(files.inside(id, path.join(root, "site", "link.txt"))).toBe(false);
    }
    files.keep(new Set([id]));
    files.keep(new Set());
    expect(files.inside(id, style)).toBe(false);
    expect(files.pageUrl(id)).toBeNull();
  });

  it("keeps a grant no sync has named yet, so a sync the shell sent before the click's answer lets go of nothing (B14)", () => {
    let now = 1_000;
    const files = remembered({ now: () => now });
    const fresh = files.grant(file("fresh.txt", "fresh"), "text")!;
    files.keep(new Set());
    expect(files.live()).toEqual([fresh.id]);
    // One whose open never reached the core goes once the grace is over.
    now += UNNAMED_GRANT_GRACE_MS;
    files.keep(new Set());
    expect(files.live()).toEqual([]);
    // A closed tab's file clicked again comes back as fresh, so the sync that closed it does not take it.
    const again = files.grant(file("again.txt", "again"), "text")!;
    files.keep(new Set([again.id]));
    expect(files.grant(file("again.txt", "again"), "text")).toEqual(again);
    files.keep(new Set());
    expect(files.live()).toEqual([again.id]);
  });

  it("opens a page and its source as two grants, so the source never replaces the page (B9)", () => {
    const files = remembered();
    const page = file("both/index.html", "<p>hi</p>");
    const shown = files.grant(page, "html")!;
    const source = files.grant(page, "text")!;
    expect(source.id).not.toBe(shown.id);
    expect(files.partition(shown.id)).toBe(externalPartition(0));
    expect(files.partition(source.id)).toBeNull();
  });

  it("gives HTML pages at most the slots' sessions, and a session again only once its storage is cleared (B4)", () => {
    let now = 0;
    const files = remembered({ now: () => now });
    const released: LetGo[] = [];
    files.onLetGo((gone) => released.push(...gone));
    const partitions = new Set<string>();
    for (let n = 0; n < PAGE_SLOTS * 2; n += 1) {
      const { id } = files.grant(file(`pages/p${n}.html`, "<p>"), "html")!;
      partitions.add(files.partition(id)!);
      now += UNNAMED_GRANT_GRACE_MS;
      files.keep(new Set());
      const gone = released.pop()!;
      expect(gone).toEqual({ id, slot: expect.any(Number), asleep: false });
      // Until its storage is cleared the slot is not handed out again.
      if (n === 0) {
        expect(files.partition(files.grant(file("pages/next.html", "<p>"), "html")!.id)).not.toBe(externalPartition(gone.slot!));
        now += UNNAMED_GRANT_GRACE_MS;
        files.keep(new Set());
        files.slotCleared(released.pop()!.slot!);
      }
      files.slotCleared(gone.slot!);
    }
    expect(partitions.size).toBeLessThanOrEqual(PAGE_SLOTS);
  });
});

describe("ExternalFiles asleep and awake", () => {
  /** Opens `count` text files named by `prefix`, each seen one tick after the last. */
  function fill(files: ExternalFiles, clock: { now: number }, prefix: string, count: number) {
    return Array.from({ length: count }, (_, n) => {
      clock.now += 1;
      return files.grant(file(`${prefix}/f${n}.txt`, `${prefix} ${n}`), "text")!;
    });
  }

  it("puts the file not seen longest to sleep past the awake cap, never one drawn now, and wakes it with its tab's name and place", async () => {
    const clock = { now: 1 };
    const files = remembered({ now: () => clock.now });
    const letGo = vi.fn();
    files.onLetGo(letGo);
    const opened = fill(files, clock, "awake", MAX_AWAKE_FILES);
    const [oldest, drawn] = [opened[1]!, opened[0]!];
    // The first file is drawn now: in use, so never ranked as old.
    files.keep(new Set(files.live()), new Set([drawn.id]));
    clock.now += 1;
    const newest = files.grant(file("awake/new.txt", "new"), "text")!;
    expect(files.get(newest.id)?.awake).not.toBeNull();
    expect(files.get(drawn.id)?.awake).not.toBeNull();
    expect(files.get(oldest.id)?.awake).toBeNull();
    expect(letGo).toHaveBeenCalledWith([{ id: oldest.id, slot: null, asleep: true }]);
    // Asleep, its tab keeps its grant and name, and reads nothing until shown.
    expect(files.live()).toContain(oldest.id);
    expect(files.get(oldest.id)?.name).toBe("f1.txt");
    expect(await files.wake(oldest.id)).toEqual({ awake: true });
    expect(await files.read(oldest.id)).toEqual({ bytes: new Uint8Array(Buffer.from("awake 1")) });
    expect([...files.live()].filter((id) => files.get(id)?.awake).length).toBe(MAX_AWAKE_FILES);
  });

  it("judges an asleep file again as it wakes: gone, turned into a link, a folder or another kind say so, and the file stays asleep", async () => {
    const clock = { now: 1 };
    const log = vi.fn();
    const files = remembered({ log, now: () => clock.now });
    const gone = files.grant(file("judged/gone-파일 이름이 아주 긴 보고서.txt", "x"), "text")!;
    const folder = files.grant(file("judged/now-a-folder.html", "<p>"), "html")!;
    const program = files.grant(file("judged/now-a-program.txt", "text"), "text")!;
    const kept = files.grant(file("judged/kept.png", "png"), "image")!;
    fill(files, clock, "judged-filler", MAX_AWAKE_FILES);
    for (const { id } of [gone, folder, program, kept]) expect(files.get(id)?.awake).toBeNull();
    fs.rmSync(path.join(root, "judged/gone-파일 이름이 아주 긴 보고서.txt"));
    fs.rmSync(path.join(root, "judged/now-a-folder.html"));
    fs.mkdirSync(path.join(root, "judged/now-a-folder.html"));
    fs.writeFileSync(path.join(root, "judged/now-a-program.txt"), MACH_O);
    expect(await files.wake(gone.id)).toEqual({ failure: "missing" });
    expect(await files.wake(folder.id)).toEqual({ failure: "changed" });
    expect(await files.wake(program.id)).toEqual({ failure: "changed" });
    expect(files.get(gone.id)?.awake).toBeNull();
    expect(await files.read(gone.id)).toEqual({ failure: "missing" });
    if (process.platform !== "win32") {
      const linked = files.grant(file("judged/linked.txt", "mine"), "text")!;
      fill(files, clock, "judged-filler-2", MAX_AWAKE_FILES);
      fs.rmSync(path.join(root, "judged/linked.txt"));
      fs.symlinkSync(file("judged/elsewhere.txt", "not mine"), path.join(root, "judged/linked.txt"));
      expect(await files.wake(linked.id)).toEqual({ failure: "changed" });
    }
    expect(await files.wake(kept.id)).toEqual({ awake: true });
    expect(await files.wake("0".repeat(32))).toEqual({ failure: "gone" });
    // A file put back where it was wakes on the next show.
    file("judged/gone-파일 이름이 아주 긴 보고서.txt", "back");
    expect(await files.wake(gone.id)).toEqual({ awake: true });
    for (const [, fields] of log.mock.calls) expect(JSON.stringify(fields)).not.toMatch(/judged|보고서|kept\.png/u);
  });

  it("wakes an asleep file for another computer's screen or a phone reading it, as showing its tab here does", async () => {
    const clock = { now: 1 };
    const files = remembered({ now: () => clock.now });
    const page = files.grant(file("screen/mock.html", "<img src=art.png>"), "html")!;
    file("screen/art.png", "png");
    fill(files, clock, "screen-filler", MAX_AWAKE_FILES);
    expect(files.partition(page.id)).toBeNull();
    expect(files.pageUrl(page.id)).toBeNull();
    expect(await files.readPart(page.id, "art.png", 1024)).toEqual({ bytes: new Uint8Array(Buffer.from("png")), total: 3 });
    expect(files.get(page.id)?.awake).not.toBeNull();
    expect(files.partition(page.id)).not.toBeNull();
  });

  it("refuses an HTML file only when no page session is free, every slot held or still being cleared", () => {
    const clock = { now: 1 };
    const log = vi.fn();
    const files = remembered({ log, now: () => clock.now });
    const pages = Array.from({ length: MAX_AWAKE_FILES }, (_, n) => files.grant(path.join(root, `slots/p${n}.html`), "html")!);
    expect(new Set(pages.map(({ id }) => files.partition(id))).size).toBe(MAX_AWAKE_FILES);
    // Each new page puts the oldest to sleep; its slot is cleared later, and the spare ones take the new pages meanwhile.
    for (let n = 0; n < PAGE_SLOTS - MAX_AWAKE_FILES; n += 1) expect(files.grant(path.join(root, `slots/more${n}.html`), "html")).not.toBeNull();
    expect(files.grant(path.join(root, "slots/one-too-many.html"), "html")).toBeNull();
    expect(log).toHaveBeenLastCalledWith("external.cap_reached", { kind: "html", cap: PAGE_SLOTS });
    // A text file needs no session.
    expect(files.grant(path.join(root, "slots/notes.txt"), "text")).not.toBeNull();
  });

  it("remembers every file across a restart, asleep, in a file only its user reads, and wakes each when shown", async () => {
    const userData = fs.mkdtempSync(path.join(root, "user-data-"));
    const store = outsideFilesStore(userData);
    const first = new ExternalFiles(vi.fn(), store, vi.fn());
    const notes = first.grant(file("restart/notes.txt", "notes"), "text")!;
    const page = first.grant(file("restart/page.html", "<p>"), "html")!;
    first.flush();
    if (process.platform !== "win32") expect(fs.statSync(outsideFilesPath(userData)).mode & 0o777).toBe(0o600);
    const log = vi.fn();
    const again = new ExternalFiles(log, store, vi.fn());
    expect(again.live().sort()).toEqual([notes.id, page.id].sort());
    expect(again.get(notes.id)).toMatchObject({ name: "notes.txt", kind: "text", awake: null });
    expect(again.pageUrl(page.id)).toBeNull();
    expect(log).toHaveBeenCalledWith("external.remembered", { files: 2, skipped: 0 });
    expect(await again.wake(page.id)).toEqual({ awake: true });
    expect(again.pageUrl(page.id)).toMatch(/page\.html$/u);
    // The first sync that names the core's tabs forgets one no tab stands on, and so does the file.
    again.keep(new Set([page.id]));
    again.flush();
    expect(new ExternalFiles(vi.fn(), store, vi.fn()).live()).toEqual([page.id]);
  });

  it("forgets the asleep file seen longest ago past the remembered cap, tells the window, and keeps the one in use", () => {
    const clock = { now: 1 };
    const forgot = vi.fn();
    const files = remembered({ forgot, now: () => clock.now });
    const opened = Array.from({ length: MAX_REMEMBERED_FILES }, (_, n) => {
      clock.now += 1;
      return files.grant(path.join(root, `remembered/f${n}.txt`), "text")!;
    });
    expect(forgot).not.toHaveBeenCalled();
    expect(files.live().length).toBe(MAX_REMEMBERED_FILES);
    expect(files.live().filter((id) => !files.get(id)?.awake).length).toBe(MAX_ASLEEP_FILES);
    // The oldest is shown again in another tab, so it is seen now and kept.
    files.keep(new Set(files.live()), new Set([opened[0]!.id]));
    clock.now += 1;
    const newest = files.grant(path.join(root, "remembered/one-more.txt"), "text")!;
    expect(newest).not.toBeNull();
    expect(forgot).toHaveBeenCalledExactlyOnceWith([opened[1]!.id]);
    expect(files.live()).not.toContain(opened[1]!.id);
    expect(files.live()).toContain(opened[0]!.id);
    expect(files.live().length).toBe(MAX_REMEMBERED_FILES);
  });

  it("reads back only what this app wrote: a malformed store is left out whole, a malformed file alone", () => {
    const id = "a".repeat(32);
    expect(parseRemembered({ version: 2, files: [] })).toBeNull();
    expect(parseRemembered("nonsense")).toBeNull();
    expect(parseRemembered({ version: 1, files: [
      { id, kind: "text", path: path.join(root, "ok.txt"), seen: 1 },
      { id: "not-hex", kind: "text", path: path.join(root, "x.txt"), seen: 1 },
      { id, kind: "audio", path: path.join(root, "x.txt"), seen: 1 },
      { id, kind: "text", path: "relative/x.txt", seen: 1 },
      { id, kind: "text", path: path.join(root, "x.txt"), seen: "now" },
    ] })).toEqual({ files: [{ id, kind: "text", path: path.join(root, "ok.txt"), seen: 1 }], skipped: 4 });
    const log = vi.fn();
    expect(remembered({ log, store: memory({ unreadable: "not JSON" }) }).live()).toEqual([]);
    expect(log).toHaveBeenCalledWith("external.remembered_unreadable", {});
  });
});

// hided's answer to the window's registration, `places` in hided/src/outside_files.rs.
describe("ExternalFiles taking over the files hided granted while no window was open", () => {
  const grants = ["a", "b", "c"].map((letter) => letter.repeat(32)) as [string, string, string];
  const answer = (files: unknown) => parseHandedOver({ outside_files: files }, (wire) => wire);

  it("holds each asleep under hided's grant, shows it when its tab is shown, and opens the file again by the same grant", async () => {
    const log = vi.fn();
    const clock = { now: 1 };
    const files = remembered({ log, now: () => clock.now });
    const notes = file("handed/notes.txt", "opened with no window");
    files.adopt(answer([{ id: grants[0], kind: "text", path: notes, seen: 5 }]));
    expect(files.live()).toEqual([grants[0]]);
    expect(files.get(grants[0])).toMatchObject({ name: "notes.txt", awake: null });
    files.keep(new Set([grants[0]]));
    // One handed over while its open was under way outlives a sync sent before the core had its tab, and other files opened
    // meanwhile; a later sync that still names no tab lets go of it.
    files.adopt(answer([{ id: grants[1], kind: "text", path: file("handed/late.txt", "x"), seen: 5 }]));
    files.keep(new Set([grants[0]]));
    expect(files.live()).toEqual(grants.slice(0, 2));
    clock.now += UNNAMED_GRANT_GRACE_MS;
    const other = files.grant(file("handed/other.txt", "x"), "text")!;
    expect(files.live()).toEqual([...grants.slice(0, 2), other.id]);
    files.keep(new Set([grants[0], other.id]));
    expect(files.live()).toEqual([grants[0], other.id]);
    expect(await files.read(grants[0])).toEqual({ bytes: new Uint8Array(Buffer.from("opened with no window")) });
    expect(await agentOpen(files, notes, false)).toMatchObject({ grant: { id: grants[0] } });
    expect(JSON.stringify(log.mock.calls)).not.toContain("handed");
  });

  it("leaves a file it remembers as it is, however often it is handed over", async () => {
    const files = remembered();
    const mine = files.grant(file("handed/mine.txt", "mine"), "text")!;
    files.adopt(answer([{ id: mine.id, kind: "text", path: file("handed/other.txt", "other"), seen: 5 }]));
    expect(files.get(mine.id)).toMatchObject({ name: "mine.txt" });
    expect(files.get(mine.id)?.awake).not.toBeNull();
  });

  it("forgets the files seen longest ago past the cap and tells the window, whose tabs of them close", () => {
    const forgot = vi.fn();
    const files = remembered({ forgot });
    const many = Array.from({ length: MAX_REMEMBERED_FILES + 1 }, (_, n) => ({ id: n.toString(16).padStart(32, "0"), kind: "text", path: path.join(root, `many-${n}.txt`), seen: n }));
    files.adopt(answer(many));
    expect(files.live()).toHaveLength(MAX_REMEMBERED_FILES);
    expect(forgot).toHaveBeenCalledWith([many[0]!.id]);
  });

  it("takes only whole entries, spells their paths this system's way, and nothing from a daemon that answers nothing", () => {
    const entry = { id: grants[0], kind: "text", path: "/x/y.txt", seen: 1 };
    const native = (wire: string) => (wire === entry.path ? path.join(root, "y.txt") : null);
    expect(parseHandedOver({ outside_files: [entry, { ...entry, path: "/no/such/spelling" }, { ...entry, id: "short" }, { ...entry, kind: "app" }, null] }, native))
      .toEqual([{ ...entry, path: path.join(root, "y.txt") }]);
    for (const nothing of [null, {}, { outside_files: "x" }]) expect(parseHandedOver(nothing, native)).toEqual([]);
  });
});

describe("ExternalFiles reads that outlive the file's waking", () => {
  it("gives nothing of a read that was under way when the file fell asleep or its tab closed", async () => {
    for (const end of ["asleep", "forgotten"] as const) {
      const clock = { now: 1 };
      const log = vi.fn();
      const files = remembered({ log, now: () => clock.now });
      const notes = files.grant(file(`racing/${end}.txt`, "secret words"), "text")!;
      let release!: () => void;
      const gate = new Promise<void>((done) => { release = done; });
      const open = fsp.open;
      const opened = vi.spyOn(fsp, "open").mockImplementationOnce(async (...args: Parameters<typeof fsp.open>) => {
        await gate;
        return open(...args);
      });
      const reading = files.readPart(notes.id, null, 1024);
      await vi.waitFor(() => expect(opened).toHaveBeenCalled());
      if (end === "asleep") {
        for (let n = 0; n < MAX_AWAKE_FILES; n += 1) {
          clock.now += 1;
          files.grant(path.join(root, `racing/filler-${n}.txt`), "text");
        }
        expect(files.get(notes.id)?.awake).toBeNull();
      } else {
        clock.now += UNNAMED_GRANT_GRACE_MS;
        files.keep(new Set());
        expect(files.get(notes.id)).toBeUndefined();
      }
      release();
      expect(await reading).toEqual({ failure: "grant_gone" });
      expect(log).toHaveBeenCalledWith("external.read_dropped", { grant: notes.id, kind: "text" });
      opened.mockRestore();
    }
  });
});

describe("ExternalFiles wakes on a file system that stops answering", () => {
  it("answers a tab as unreadable once its judge is late, and starts no more judges than the cap until the file system answers", async () => {
    vi.useFakeTimers();
    try {
      const clock = { now: 1 };
      const log = vi.fn();
      const files = remembered({ log, now: () => clock.now });
      const hung = Array.from({ length: MAX_WAKES_JUDGING + 1 }, (_, n) => files.grant(path.join(root, `hung/f${n}.txt`), "text")!);
      const healthy = files.grant(file("hung-healthy.txt", "fine"), "text")!;
      for (let n = 0; n < MAX_AWAKE_FILES; n += 1) {
        clock.now += 1;
        files.grant(path.join(root, `hung-filler/f${n}.txt`), "text");
      }
      const answers: (() => void)[] = [];
      const realpath = fsp.realpath;
      const judged = vi.spyOn(fsp, "realpath").mockImplementation(((target: string) =>
        // The file system answers at last that the file is not there, with no further work to wait on.
        target.includes(`${path.sep}hung${path.sep}`) ? new Promise((_, fail) => answers.push(() => fail(Object.assign(new Error("gone"), { code: "ENOENT" })))) : realpath(target)) as typeof fsp.realpath);
      const waiting = hung.slice(0, MAX_WAKES_JUDGING).map(({ id }) => files.wake(id));
      // Past the cap a wake answers at once, without touching the file system.
      expect(await files.wake(hung[MAX_WAKES_JUDGING]!.id)).toEqual({ failure: "unreadable" });
      expect(log).toHaveBeenCalledWith("external.wake_failed", { grant: hung[MAX_WAKES_JUDGING]!.id, kind: "text", reason: "busy" });
      await vi.advanceTimersByTimeAsync(WAKE_JUDGE_MS);
      expect(await Promise.all(waiting)).toEqual(Array(MAX_WAKES_JUDGING).fill({ failure: "unreadable" }));
      // The late judges still count until the file system answers them.
      expect(await files.wake(healthy.id)).toEqual({ failure: "unreadable" });
      for (const answer of answers) answer();
      await vi.advanceTimersByTimeAsync(0);
      expect(await files.wake(healthy.id)).toEqual({ awake: true });
      judged.mockRestore();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("ExternalFiles opens that never became a tab", () => {
  it("lets go of a grant no sync ever named once its grace is over, before it puts a tab's file to sleep", () => {
    const clock = { now: 1 };
    const files = remembered({ now: () => clock.now });
    const tabs = Array.from({ length: MAX_AWAKE_FILES - 1 }, (_, n) => {
      clock.now += 1;
      return files.grant(path.join(root, `orphans/tab-${n}.txt`), "text")!;
    });
    files.keep(new Set(tabs.map(({ id }) => id)));
    // An open the core refused: granted, never a tab.
    const refused = files.grant(path.join(root, "orphans/refused.txt"), "text")!;
    clock.now += UNNAMED_GRANT_GRACE_MS;
    files.grant(path.join(root, "orphans/next.txt"), "text");
    expect(files.get(refused.id)).toBeUndefined();
    for (const { id } of tabs) expect(files.get(id)?.awake).not.toBeNull();
  });

  it("wakes an open retried after its grace, whose grant no sync named, rather than letting it go", async () => {
    const clock = { now: 1 };
    const files = remembered({ now: () => clock.now });
    const retried = file("orphans/retried.txt", "retried");
    const first = files.grant(retried, "text")!;
    for (let n = 0; n < MAX_AWAKE_FILES; n += 1) {
      clock.now += 1;
      files.grant(path.join(root, `orphans/before-retry-${n}.txt`), "text");
    }
    expect(files.get(first.id)?.awake).toBeNull();
    clock.now += UNNAMED_GRANT_GRACE_MS;
    expect(files.grant(retried, "text")).toEqual(first);
    expect(files.get(first.id)?.awake).not.toBeNull();
    expect(await files.read(first.id)).toEqual({ bytes: new Uint8Array(Buffer.from("retried")) });
  });

  it("keeps a tab's grant opened again even when no sync names it yet, as a sync that leaves it out decides", () => {
    const clock = { now: 1 };
    const files = remembered({ now: () => clock.now });
    const shown = files.grant(path.join(root, "orphans/shown.txt"), "text")!;
    files.keep(new Set([shown.id]));
    expect(files.grant(path.join(root, "orphans/shown.txt"), "text")).toEqual(shown);
    clock.now += UNNAMED_GRANT_GRACE_MS;
    files.grant(path.join(root, "orphans/other.txt"), "text");
    expect(files.get(shown.id)).toBeDefined();
  });
});
