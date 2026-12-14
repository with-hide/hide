import { describe, expect, it } from "vitest";
import { parseReleaseFeed } from "../releases";
import releases from "../releases.json";
import { DRAFT_ENTRY } from "./whatsNewDraft";

describe("the What's new draft", () => {
  it("is read whole by the releases file's own rules, so the gallery draws it as the release will", () => {
    const { feed, dropped } = parseReleaseFeed({ ...releases, versions: [DRAFT_ENTRY, ...releases.versions] });
    expect(dropped).toEqual([]);
    expect(feed.versions[0]?.highlights.map((row) => Object.keys(row.text).sort())).toEqual(feed.versions[0]?.highlights.map(() => ["en", "ja", "ko", "zh-CN"]));
    expect(feed.versions[0]?.highlights.length).toBe(DRAFT_ENTRY.highlights.length);
  });
});
