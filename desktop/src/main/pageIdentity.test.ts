import { describe, expect, it } from "vitest";
import { pageUserAgent } from "./pageIdentity";

// Electron 44.9.3's own user agent in a build named hide, as its pages sent it
// on macOS; on Windows and Linux Electron puts that system's frozen part
// between the parentheses, as Chrome does.
const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) hide/1.5.4-main.057ccc67 Chrome/152.0.7977.167 Electron/44.9.3 Safari/537.36";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) hide/1.5.4 Chrome/152.0.7977.167 Electron/44.9.3 Safari/537.36";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) hide/1.5.4 Chrome/152.0.7977.167 Electron/44.9.3 Safari/537.36";

describe("pageUserAgent", () => {
  it.each([
    ["macOS", MAC, "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) hide/1.5.4-main.057ccc67 Chrome/152.0.7977.167 Safari/537.36"],
    ["Windows", WINDOWS, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) hide/1.5.4 Chrome/152.0.7977.167 Safari/537.36"],
    ["Linux", LINUX, "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) hide/1.5.4 Chrome/152.0.7977.167 Safari/537.36"],
  ])("on %s keeps Hide's name and the Chromium version and leaves only the Electron token out", (_system, agent, page) => {
    expect(pageUserAgent(agent)).toBe(page);
  });

  it("takes out a prerelease Electron's token whole", () => {
    expect(pageUserAgent(MAC.replace("Electron/44.9.3", "Electron/45.0.0-beta.1"))).toBe(pageUserAgent(MAC));
  });

  it("refuses an agent with no Electron token, or two, rather than pass on words it did not expect", () => {
    expect(() => pageUserAgent(pageUserAgent(MAC))).toThrow(/one Electron token/);
    expect(() => pageUserAgent(MAC.replace("Safari", "Electron/44.9.3 Safari"))).toThrow(/one Electron token/);
  });
});
