import { describe, expect, it, vi } from "vitest";
import { AppSystem, parseAsked } from "./appSystem";

describe("which app a window is of", () => {
  it("reads the id and the version the system printed, and nothing else", () => {
    expect(parseAsked('{"id":"com.example.chat","version":"26.9.0"}\n')).toEqual({ id: "com.example.chat", version: "26.9.0" });
    expect(parseAsked('{"id":null,"version":" "}')).toEqual({ id: null, version: null });
    expect(parseAsked("")).toBeNull();
    expect(parseAsked("null")).toBeNull();
  });

  it("tells a Windows app by its program's name without asking the system", async () => {
    const system = new AppSystem("win32", () => ({}));
    expect(await system.identity({ app_name: "KakaoTalk.exe", pid: 0 })).toEqual({ key: "kakaotalk.exe", name: "KakaoTalk.exe" });
    await system.stop();
  });

  it.runIf(process.platform === "darwin")("asks macOS for a running app's bundle id and version", async () => {
    const { execFileSync } = await import("node:child_process");
    const pid = Number(execFileSync("/usr/bin/pgrep", ["-x", "Finder"], { encoding: "utf8" }).split("\n")[0]);
    const system = new AppSystem("darwin", () => ({ PATH: "/usr/bin:/bin" }));
    // A machine under load may not answer in time; one that did not is asked again, as the next pick does.
    await vi.waitFor(async () => expect((await system.identity({ app_name: "Finder", pid }))?.key).toBe("com.apple.finder"), { timeout: 20_000, interval: 100 });
    expect(await system.version({ app_name: "Finder", pid })).toMatch(/^\d+\./);
    expect(await system.identity({ app_name: "Gone", pid: 2 ** 22 })).toBeNull();
    await system.stop();
  }, 30_000);
});
