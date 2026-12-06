import { describe, expect, it } from "vitest";
import { historyVersions, mergeRecord, parseReleaseFeed, unseen, whatsNewOffer, type ReleaseFeed, type WhatsNewRecord } from "./releases";

const words = (title: string) => ({ en: { title, line: `${title} line` } });
const version = (v: string, highlights: string[], changes = 1) => ({
  version: v,
  date: "2026-11-20",
  highlights: highlights.map((title) => ({ drawing: "mission", chapter: null, settings: null, text: words(title) })),
  changes: Array.from({ length: changes }, (_, at) => ({ kind: at % 2 ? "fix" : "change", text: { en: `${v} change ${at}` } })),
});
const feedOf = (...versions: ReturnType<typeof version>[]): ReleaseFeed => parseReleaseFeed({ schema: 1, versions }).feed;

describe("parseReleaseFeed", () => {
  it("refuses a file of another shape number, so an old app never misreads a new layout", () => {
    expect(() => parseReleaseFeed({ schema: 2, versions: [] })).toThrow("schema 2");
    expect(() => parseReleaseFeed([])).toThrow("not an object");
  });

  it("drops one wrong version and keeps the rest, newest first (B22)", () => {
    const { feed, dropped } = parseReleaseFeed({
      schema: 1,
      versions: [version("1.2.9", ["a"]), { ...version("1.2.10", ["b"]), date: "yesterday" }, version("1.2.11", ["c"]), version("1.2.11-rc.1", [])],
    });
    expect(feed.versions.map((row) => row.version)).toEqual(["1.2.11", "1.2.9"]);
    expect(dropped).toEqual([{ version: "1.2.10", reason: "date" }, { version: "1.2.11-rc.1", reason: "version" }]);
  });

  it("refuses a version naming more than four main features", () => {
    const { dropped } = parseReleaseFeed({ schema: 1, versions: [version("1.2.11", ["a", "b", "c", "d", "e"])] });
    expect(dropped).toEqual([{ version: "1.2.11", reason: "highlights" }]);
  });

  it("keeps a language's words only when they are well formed, English being required", () => {
    const row = { ...version("1.2.11", []), changes: [{ kind: "fix", text: { en: "Fixed", ko: "고침", ja: "" } }] };
    const { feed } = parseReleaseFeed({ schema: 1, versions: [row] });
    expect(feed.versions[0]!.changes[0]!.text).toEqual({ en: "Fixed", ko: "고침" });
    expect(parseReleaseFeed({ schema: 1, versions: [{ ...row, changes: [{ kind: "fix", text: { ko: "고침" } }] }] }).dropped[0]!.reason).toBe("changes");
  });

  it("reads a version's optional summary line in its languages, and drops a version whose line is wrong", () => {
    const summary = { en: "Much more stable", ko: "안정성이 크게 좋아졌어요", ja: "" };
    const { feed, dropped } = parseReleaseFeed({ schema: 1, versions: [{ ...version("1.3.0", ["a"]), summary }, version("1.2.13", []), { ...version("1.2.12", []), summary: { ko: "영어 없음" } }] });
    expect(feed.versions.map((row) => [row.version, row.summary])).toEqual([["1.3.0", { en: "Much more stable", ko: "안정성이 크게 좋아졌어요" }], ["1.2.13", null]]);
    expect(dropped).toEqual([{ version: "1.2.12", reason: "summary" }]);
  });

  it("reads a feature's optional links, https only and at most two, and drops a version whose link is wrong", () => {
    const store = { label: { en: "App Store", ko: "App Store" }, url: "https://apps.apple.com/app/hide/id1" };
    const linked = (v: string, links: unknown) => ({ ...version(v, []), highlights: [{ ...version(v, ["a"]).highlights[0]!, links }] });
    const { feed, dropped } = parseReleaseFeed({
      schema: 1,
      versions: [linked("1.3.0", [store]), version("1.2.13", ["plain"]), linked("1.2.12", [{ ...store, url: "http://apps.apple.com/" }]), linked("1.2.11", [store, store, store]), linked("1.2.10", [{ label: { ko: "앱" }, url: store.url }])],
    });
    expect(feed.versions.map((row) => [row.version, row.highlights[0]!.links])).toEqual([["1.3.0", [store]], ["1.2.13", []]]);
    expect(dropped.map((row) => [row.version, row.reason])).toEqual([["1.2.12", "highlights"], ["1.2.11", "highlights"], ["1.2.10", "highlights"]]);
  });

  it("keeps the newest hundred versions", () => {
    const many = Array.from({ length: 105 }, (_, at) => version(`1.0.${at}`, []));
    const { feed } = parseReleaseFeed({ schema: 1, versions: many });
    expect(feed.versions).toHaveLength(100);
    expect(feed.versions.at(-1)!.version).toBe("1.0.5");
  });
});

const rec = (shown: string | null, seen: string | null, opened: string[] = []): WhatsNewRecord => ({ shown, seen, opened });

describe("whatsNewOffer", () => {
  const feed = feedOf(version("1.2.8", ["eight"]), version("1.2.9", ["nine-a", "nine-b"]), version("1.2.10", ["ten-a", "ten-b"]), version("1.2.11", ["eleven"]), version("1.2.12", [], 2));

  it("offers the new version's main features once, after a one-step update (B1)", () => {
    const result = whatsNewOffer(feed, "1.2.11", rec("1.2.10", "1.2.10"));
    expect(result).toMatchObject({ kind: "show", offer: { from: null, to: "1.2.11", highlights: [{ version: "1.2.11", text: { en: { title: "eleven" } } }] }, save: { shown: "1.2.11" } });
    expect(whatsNewOffer(feed, "1.2.11", rec("1.2.11", "1.2.10"))).toEqual({ kind: "none" });
  });

  it("carries each offered version's summary line, newest first, and none for a version without one", () => {
    const lined = feedOf({ ...version("1.2.9", ["nine"]), summary: { en: "nine line" } } as never, version("1.2.10", ["ten"]), { ...version("1.2.11", ["eleven"]), summary: { en: "eleven line" } } as never);
    expect(whatsNewOffer(lined, "1.2.11", rec("1.2.8", "1.2.8"))).toMatchObject({ kind: "show", offer: { summaries: [{ version: "1.2.11", text: { en: "eleven line" } }, { version: "1.2.9", text: { en: "nine line" } }] } });
    expect(whatsNewOffer(lined, "1.2.10", rec("1.2.9", "1.2.9"))).toMatchObject({ kind: "show", offer: { summaries: [] } });
  });

  it("opens nothing for a version with no main features and records it, so a later version does not reach back (B6)", () => {
    expect(whatsNewOffer(feed, "1.2.12", rec("1.2.11", "1.2.11"))).toEqual({ kind: "quiet", save: { shown: "1.2.12" } });
  });

  it("merges skipped versions newest first, at most four, with the version it came from (B9)", () => {
    const result = whatsNewOffer(feed, "1.2.11", rec("1.2.8", "1.2.8"));
    expect(result.kind).toBe("show");
    if (result.kind !== "show") return;
    expect(result.offer.from).toBe("1.2.8");
    expect(result.offer.highlights.map((row) => [row.version, row.text.en.title])).toEqual([["1.2.11", "eleven"], ["1.2.10", "ten-a"], ["1.2.10", "ten-b"], ["1.2.9", "nine-a"]]);
    expect(result.offer.changes).toHaveLength(3);
  });

  it("opens nothing on a preview or development build (B7)", () => {
    expect(whatsNewOffer(feed, "1.2.11-rc.1", null)).toEqual({ kind: "none" });
    expect(whatsNewOffer(feed, "0.4.0-main.f77c2a43", null)).toEqual({ kind: "none" });
  });

  it("offers an app from before this window only its own version, marking only it new (B8)", () => {
    const result = whatsNewOffer(feed, "1.2.11", null);
    expect(result).toMatchObject({ kind: "show", offer: { from: null, highlights: [{ version: "1.2.11" }] }, save: { shown: "1.2.11", seen: "1.2.10" } });
  });

  it("waits while the file does not have the running version yet (B11)", () => {
    expect(whatsNewOffer(feed, "1.2.13", rec("1.2.12", "1.2.12"))).toEqual({ kind: "none" });
  });
});

describe("mergeRecord", () => {
  const feed = feedOf(version("1.2.8", []), version("1.2.9", []), version("1.2.10", []), version("1.2.11", []));
  const merged = (before: WhatsNewRecord | null, update: Record<string, unknown>) => mergeRecord(before, update, feed, "1.2.11");

  it("moves the closed window forward only and keeps the history's record apart", () => {
    expect(merged(rec("1.2.10", "1.2.9"), { shown: "1.2.11" })).toEqual({ record: rec("1.2.11", "1.2.9") });
    expect(merged(rec("1.2.11", "1.2.9"), { shown: "1.2.10", seen: "1.2.8" })).toEqual({ record: rec("1.2.11", "1.2.9") });
  });

  it("takes NEW off only the version opened, and folds a run of opened versions into seen (B17)", () => {
    const skipped = rec("1.2.11", "1.2.8");
    const first = merged(skipped, { opened: "1.2.11" });
    expect(first).toEqual({ record: rec("1.2.11", "1.2.8", ["1.2.11"]) });
    if (!("record" in first)) return;
    expect(["1.2.9", "1.2.10", "1.2.11"].map((v) => unseen(v, first.record))).toEqual([true, true, false]);
    const second = merged(first.record, { opened: "1.2.9" });
    expect(second).toEqual({ record: rec("1.2.11", "1.2.9", ["1.2.11"]) });
    if (!("record" in second)) return;
    expect(merged(second.record, { opened: "1.2.10" })).toEqual({ record: rec("1.2.11", "1.2.11") });
  });

  it("refuses a value that is no release version, or one past the version the app runs", () => {
    expect(merged(rec("1.2.10", null), { shown: "../../etc" })).toEqual({ refused: "version" });
    expect(merged(rec("1.2.10", null), { opened: "1.2.11-rc.1" })).toEqual({ refused: "version" });
    expect(merged(rec("1.2.10", null), { shown: "99.0.0" })).toEqual({ refused: "ahead" });
  });
});

describe("historyVersions", () => {
  const feed = feedOf(version("1.2.10", ["a"]), version("1.2.11", ["b"]), version("1.2.12", []));

  it("lists versions up to the one in use, below it for a preview build (B7, B18)", () => {
    expect(historyVersions(feed, "1.2.11").map((row) => row.version)).toEqual(["1.2.11", "1.2.10"]);
    expect(historyVersions(feed, "1.2.11-rc.2").map((row) => row.version)).toEqual(["1.2.10"]);
  });

  it("lists every version on a development build", () => {
    expect(historyVersions(feed, "0.4.0-main.f77c2a43")).toHaveLength(3);
  });
});

describe("unseen", () => {
  it("marks versions not opened in the history yet, and none before any record exists (B17)", () => {
    expect(unseen("1.2.11", rec("1.2.11", "1.2.10"))).toBe(true);
    expect(unseen("1.2.10", rec("1.2.11", "1.2.10"))).toBe(false);
    expect(unseen("1.2.11", rec("1.2.11", "1.2.9", ["1.2.11"]))).toBe(false);
    expect(unseen("1.2.11", null)).toBe(false);
  });
});
