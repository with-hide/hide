import { describe, expect, it } from "vitest";
import { patchLines } from "../editor/patch";
import { addChunk, beginAssembly, clampOffset, diffRows, finishAssembly, LOOK_IMAGE_CAP, LOOK_TEXT_CAP, resultContent, splitPath, countState, zoomBy } from "./lookContent";
import { replyAbout, splitLooks, type LookHead, type LookResultState, type LookRow } from "./protocol";

const head = (over: Partial<LookHead> = {}): LookHead => ({ type: "look_head", request_id: "r", view_id: "v", mode: "text", size: 3, total: 3, truncated: false, chunks: 1, ...over });
const b64 = (bytes: number[]) => btoa(String.fromCharCode(...bytes));
const utf8 = (text: string) => b64([...new TextEncoder().encode(text)]);

describe("a read put back from its chunks", () => {
  it("refuses a head that claims more than its cap or contradicts itself", () => {
    expect(beginAssembly(head({ size: LOOK_TEXT_CAP + 1, chunks: 11 }))).toBeNull();
    expect(beginAssembly(head({ mode: "image", size: LOOK_IMAGE_CAP + 1, chunks: 103 }))).toBeNull();
    expect(beginAssembly(head({ size: 0, chunks: 1 }))).toBeNull();
    expect(beginAssembly(head({ size: 5, chunks: 0 }))).toBeNull();
    expect(beginAssembly(head({ size: 5, chunks: 100000 }))).toBeNull();
    expect(beginAssembly(head({ mode: "image", size: LOOK_IMAGE_CAP, chunks: 103 }))).not.toBeNull();
  });

  it("puts a page's screenshot back with its address, time and device, and refuses one that does not say them", () => {
    const page = (over: Partial<LookHead> = {}) => head({ mode: "page", size: 4, chunks: 1, url: "http://localhost:5173/", taken_at: 1_700_000_000_000, taken_by: "local", ...over });
    expect(beginAssembly(page({ size: LOOK_IMAGE_CAP + 1, chunks: 103 }))).toBeNull();
    expect(beginAssembly(page({ url: undefined }))).toBeNull();
    expect(beginAssembly(page({ taken_at: undefined }))).toBeNull();
    expect(beginAssembly(page({ taken_by: undefined }))).toBeNull();
    const done = finishAssembly(addChunk(beginAssembly(page())!, 0, b64([0xff, 0xd8, 0xff, 0xe0]))!);
    expect(done).toMatchObject({ state: "shot", address: "http://localhost:5173/", takenAt: 1_700_000_000_000, takenBy: "local", size: 4 });
    // Bytes that are no image are no screenshot.
    expect(finishAssembly(addChunk(beginAssembly(page())!, 0, b64([1, 2, 3, 4]))!)).toBeNull();
  });

  it("puts an HTML file back as one document under the image cap, never as text", () => {
    const html = '<p>안녕</p><img src="data:image/png;base64,AAAA">';
    const size = new TextEncoder().encode(html).length;
    expect(beginAssembly(head({ mode: "html", size: LOOK_IMAGE_CAP + 1, chunks: 103 }))).toBeNull();
    expect(beginAssembly(head({ mode: "html", size: LOOK_TEXT_CAP + 1, chunks: 11 }))).not.toBeNull();
    const done = finishAssembly(addChunk(beginAssembly(head({ mode: "html", size, chunks: 1 }))!, 0, utf8(html))!);
    expect(done).toEqual({ state: "html", document: html, size });
  });

  it("puts a PDF back as its bytes under the image cap, and refuses bytes that are none", () => {
    const pdf = [...new TextEncoder().encode("%PDF-1.7\n"), 0xe2, 0xe3];
    const read = (bytes: number[]) => finishAssembly(addChunk(beginAssembly(head({ mode: "pdf", size: bytes.length, total: bytes.length }))!, 0, b64(bytes))!);
    expect(read(pdf)).toEqual({ state: "pdf", bytes: Uint8Array.from(pdf), size: pdf.length });
    expect(read([1, 2, 3])).toBeNull();
    expect(beginAssembly(head({ mode: "pdf", size: LOOK_IMAGE_CAP, chunks: 103 }))).not.toBeNull();
    expect(beginAssembly(head({ mode: "pdf", size: LOOK_IMAGE_CAP + 1, chunks: 103 }))).toBeNull();
  });

  it("reads a changed file's hunks as the desktop numbers its lines, and says when they were cut", () => {
    const read = (text: string, truncated: boolean) => {
      const size = new TextEncoder().encode(text).length;
      return finishAssembly(addChunk(beginAssembly(head({ mode: "diff", size, total: size, truncated }))!, 0, utf8(text))!);
    };
    expect(read("@@ -4,2 +4,2 @@ fn a()\n 가\n-old\n+new\n\\ No newline at end of file\n", true)).toEqual({
      state: "code",
      cut: true,
      lines: [
        { kind: "hunk", text: "@@ -4,2 +4,2 @@ fn a()", oldLine: null, newLine: null },
        { kind: "context", text: " 가", oldLine: 4, newLine: 4 },
        { kind: "removed", text: "-old", oldLine: 5, newLine: null },
        { kind: "added", text: "+new", oldLine: null, newLine: 5 },
        { kind: "meta", text: "\\ No newline at end of file", oldLine: null, newLine: null },
      ],
    });
    // A rename has no line to show.
    expect(finishAssembly(beginAssembly(head({ mode: "diff", size: 0, total: 0, chunks: 0 }))!)).toEqual({ state: "code", lines: [], cut: false });
  });

  it("takes chunks in order only, and never more bytes than the head said", () => {
    const start = beginAssembly(head({ size: 6, chunks: 2 }))!;
    expect(addChunk(start, 1, utf8("abc"))).toBeNull();
    const one = addChunk(start, 0, utf8("abc"))!;
    expect(addChunk(one, 0, utf8("abc"))).toBeNull();
    expect(addChunk(one, 1, utf8("abcd"))).toBeNull();
    expect(addChunk(one, 2, utf8("a"))).toBeNull();
    expect(finishAssembly(one)).toBeNull();
    expect(finishAssembly(addChunk(one, 1, utf8("def"))!)).toMatchObject({ state: "text", text: "abcdef" });
  });

  it("decodes Korean text across chunk boundaries and drops the half of a character the cap cut", () => {
    const bytes = [...new TextEncoder().encode("가나")];
    const cut = bytes.slice(0, 5);
    const whole = addChunk(beginAssembly(head({ size: 6, chunks: 1 }))!, 0, b64(bytes))!;
    expect(finishAssembly(whole)).toMatchObject({ text: "가나", truncated: false });
    const half = addChunk(beginAssembly(head({ size: 5, total: 900, truncated: true, chunks: 1 }))!, 0, b64(cut))!;
    expect(finishAssembly(half)).toEqual({ state: "text", markdown: false, text: "가", truncated: true });
  });

  it("calls a Markdown read a document to draw", () => {
    const done = addChunk(beginAssembly(head({ mode: "markdown", size: 2, chunks: 1 }))!, 0, utf8("# "))!;
    expect(finishAssembly(done)).toMatchObject({ state: "text", markdown: true });
  });

  it("makes an image of bytes that name a format and nothing of any other", () => {
    const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    const done = addChunk(beginAssembly(head({ mode: "image", size: 8, chunks: 1 }))!, 0, b64(png))!;
    expect(finishAssembly(done)).toEqual({ state: "image", url: `data:image/png;base64,${b64(png)}`, size: 8 });
    const text = addChunk(beginAssembly(head({ mode: "image", size: 5, chunks: 1 }))!, 0, utf8("hello"))!;
    expect(finishAssembly(text)).toBeNull();
  });

  it("draws a vector image as an image, which is how a page's content policy keeps its scripts out", () => {
    const svg = '<?xml version="1.0"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>';
    const done = addChunk(beginAssembly(head({ mode: "image", size: svg.length, chunks: 1 }))!, 0, utf8(svg))!;
    expect(finishAssembly(done)).toMatchObject({ state: "image", url: expect.stringMatching(/^data:image\/svg\+xml;base64,/) });
  });

  it("finishes an empty file as an empty text", () => {
    expect(finishAssembly(beginAssembly(head({ size: 0, total: 0, chunks: 0 }))!)).toMatchObject({ state: "text", text: "" });
  });
});

describe("the states that are not content", () => {
  it("maps what hided answers to what the viewer draws", () => {
    expect(resultContent("page", "https://a.example/")).toEqual({ state: "page", url: "https://a.example/", reason: null });
    expect(resultContent("page", "https://a.example/", "window_elsewhere")).toEqual({ state: "page", url: "https://a.example/", reason: "window_elsewhere" });
    expect(resultContent("page", "https://a.example/", "a_later_reason")).toEqual({ state: "page", url: "https://a.example/", reason: null });
    for (const state of ["other", "too_large", "closed", "device_unreachable", "not_found", "outside_roots", "grant_expired", "file_replaced", "no_window", "binary", "list_changed"] as const) expect(resultContent(state, undefined)).toEqual({ state });
    expect(resultContent("budget_spent", undefined, undefined, 1_800_000_000_000)).toEqual({ state: "budget_spent", opensAt: 1_800_000_000_000 });
    expect(resultContent("budget_spent", undefined)).toEqual({ state: "budget_spent", opensAt: null });
    // A state a newer computer sends that this bundle does not know is a read that failed, as an older bundle shows the two above.
    expect(resultContent("a_later_reason" as LookResultState, undefined)).toEqual({ state: "failed" });
    // A refusal, and an older computer's answer for an agent that left its list, is refused: why, with nothing to retry; only the
    // older computer's is one updating it can fix.
    expect(resultContent("refused", undefined)).toEqual({ state: "refused", update: false });
    expect(resultContent("gone", undefined)).toEqual({ state: "refused", update: true });
    // A read that was cut off or that the computer could not answer now is the one failed read, with 다시.
    for (const state of ["failed", "unavailable"] as const) expect(resultContent(state, undefined)).toEqual({ state: "failed" });
  });
});

describe("a phone bundle and a Mac of another build", () => {
  // The mapping the phone bundle before mission-123 shipped (web/src/mobile/lookContent.ts as released in 1.3.0): the states it
  // names, and a failed read with 다시 for any other. Pinned here so a newer Mac's answers are held against what that bundle does.
  const previousBundle = (state: string): string =>
    ["page", "other", "too_large", "closed", "device_unreachable", "not_found", "outside_roots", "grant_expired", "file_replaced", "no_window"].includes(state) ? state : "failed";
  // What this Mac's scope answers a read it cannot serve (hided/src/mobile/phone.rs `ScopeAnswer`, whose test pins the words).
  const scopeAnswers = ["refused", "unavailable", "closed"] as const;

  it("reads this Mac's answers in an older bundle as it read them before, so nothing new reaches it", () => {
    expect(scopeAnswers.map(previousBundle)).toEqual(["failed", "failed", "closed"]);
    // A View the day has no room for is a read that failed there: said, and asked again when pressed.
    expect(previousBundle("budget_spent")).toBe("failed");
  });

  it("reads this Mac's answers and an older Mac's gone agent in this bundle with a reason, and a retry only where one can help", () => {
    expect(scopeAnswers.map((state) => resultContent(state, undefined))).toEqual([{ state: "refused", update: false }, { state: "failed" }, { state: "closed" }]);
    expect(resultContent("gone", undefined)).toEqual({ state: "refused", update: true });
  });
});

describe("the changed files", () => {
  it("splits a path into its name and folder", () => {
    expect(splitPath("hide-platform/src/path.rs")).toEqual({ name: "path.rs", folder: "hide-platform/src" });
    expect(splitPath("README")).toEqual({ name: "README", folder: "" });
  });

  it("calls a file binary only when hided found git cannot count it, and a new file left uncounted is neither", () => {
    expect(countState({ path: "a.png", status: "modified", added: null, removed: null, binary: true })).toBe("binary");
    expect(countState({ path: "a.rs", status: "modified", added: 0, removed: 0, binary: false })).toBe("counted");
    expect(countState({ path: "src/fresh.ts", status: "untracked", added: null, removed: null, binary: false })).toBe("uncounted");
  });
});

describe("an image zoomed with two fingers", () => {
  it("never gets smaller than the fitted image or larger than the most", () => {
    expect(zoomBy(1, 0.5)).toBe(1);
    expect(zoomBy(2, 1.5)).toBe(3);
    expect(zoomBy(7, 3)).toBe(8);
  });

  it("moves only as far as its edge reaches the frame's", () => {
    expect(clampOffset(500, 1, 400)).toBe(0);
    expect(clampOffset(500, 2, 400)).toBe(200);
    expect(clampOffset(-500, 2, 400)).toBe(-200);
    expect(clampOffset(50, 2, 400)).toBe(50);
  });
});

describe("the list and the reply", () => {
  const row = (id: string, unseen: boolean): LookRow => ({ id, kind: "doc", name: id, unseen, at: 0 });

  it("keeps hided's order within not seen and seen", () => {
    const parts = splitLooks([row("a", false), row("b", true), row("c", false), row("d", true)]);
    expect(parts.unseen.map((view) => view.id)).toEqual(["b", "d"]);
    expect(parts.seen.map((view) => view.id)).toEqual(["a", "c"]);
  });

  it("puts the name of what is on screen in brackets in front of the words, without anything that would refuse the reply", () => {
    expect(replyAbout("경로 구분자 수정", "고쳐 줘")).toBe("[경로 구분자 수정] 고쳐 줘");
    expect(replyAbout("a]b[c\nd", "x")).toBe("[abc d] x");
    expect(replyAbout("n".repeat(100), "x")).toBe(`[${"n".repeat(60)}] x`);
    expect(replyAbout("\n", "x")).toBe("x");
  });
});

describe("a changed file's lines on the phone", () => {
  const rows = (diff: string) => diffRows(patchLines(diff)).map((row) => (row.kind === "line" ? `${row.change} ${row.number} ${row.text}` : row.kind === "gap" ? `gap ${row.count}` : row.kind));

  it("numbers a removed line by its old place and every other by its new one, with no sign in the words", () => {
    expect(rows("@@ -18,2 +18,2 @@ fn a()\n keep\n-old\n+new\n")).toEqual(["context 18 keep", "removed 19 old", "added 19 new"]);
  });

  it("names how many lines between two changes did not change, a side that lost all of its lines counted from the line before", () => {
    expect(rows("@@ -1,1 +1,1 @@\n-a\n+b\n@@ -10,2 +10,0 @@\n-c\n-d\n@@ -20 +18 @@\n-e\n+f\n")).toEqual(["removed 1 a", "added 1 b", "gap 9", "removed 10 c", "removed 11 d", "gap 7", "removed 20 e", "added 18 f"]);
    // Two hunks that touch have nothing between them.
    expect(rows("@@ -1,1 +1,1 @@\n-a\n+b\n@@ -2,1 +2,1 @@\n-c\n+d\n")).not.toContain("gap 0");
  });

  it("says a side ends without a line break, in place of git's own words", () => {
    expect(rows("@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+a\n")).toEqual(["removed 1 a", "no_newline", "added 1 a"]);
  });
});
