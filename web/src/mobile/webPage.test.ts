// @vitest-environment jsdom
// A page of the internet from the phone (mission-177 c2): the app's in-app browser where the app has one, else the phone's browser.
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const app = vi.hoisted(() => ({ inApp: true, platform: "ios" }));
vi.mock("./appHost", () => ({ appHost: () => app.inApp, appPlatform: () => (app.inApp ? app.platform : null) }));
import { nativeAddress, openWebPage, underWebPage } from "./webPage";

const URL_ = "https://docs.example.com/start";
let outside: string[];
let calls: unknown[][];

/** The app's bridge, its `HideApp` listing `methods` as Capacitor does; `answer` is what `openWeb` does. */
function bridge(methods: string[], answer: () => Promise<unknown> = () => Promise.resolve({})) {
  vi.stubGlobal("Capacitor", { PluginHeaders: [{ name: "HideApp", methods: methods.map((name) => ({ name })) }], nativePromise: (...call: unknown[]) => { calls.push(call); return answer(); } });
}

beforeEach(() => {
  app.inApp = true;
  app.platform = "ios";
  outside = [];
  calls = [];
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) { outside.push(this.href); });
});
afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); });

it("opens in the app's own browser when the app has one, the address spelled as Android takes it", async () => {
  bridge(["info", "openWeb"]);
  openWebPage("https://docs.example.com/a b?q={x}|^y");
  await vi.waitFor(() => expect(calls).toHaveLength(1));
  const [plugin, method, options] = calls[0] as [string, string, { url: string }];
  expect([plugin, method]).toEqual(["HideApp", "openWeb"]);
  expect(options.url).not.toMatch(/[ |^{}]/);
  expect(decodeURIComponent(options.url)).toBe("https://docs.example.com/a b?q={x}|^y");
  expect(outside).toEqual([]);
});

it("counts the iPhone's page as covered from the browser's opening until the page is seen again, and Android's never", async () => {
  let visibility = "visible";
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  const turn = (next: string) => { visibility = next; document.dispatchEvent(new Event("visibilitychange")); };
  bridge(["openWeb"]);
  openWebPage(URL_);
  expect(underWebPage()).toBe(true);
  turn("hidden");
  expect(underWebPage()).toBe(true);
  // The person leaves the app from the browser and comes back to it: the page is hidden throughout.
  document.dispatchEvent(new Event("pause"));
  expect(underWebPage()).toBe(false);
  document.dispatchEvent(new Event("resume"));
  expect(underWebPage()).toBe(true);
  turn("visible");
  expect(underWebPage()).toBe(false);
  app.platform = "android";
  openWebPage(URL_);
  await vi.waitFor(() => expect(calls).toHaveLength(2));
  expect(underWebPage()).toBe(false);
});

it("leaves for the phone's browser from an older app, whose plugin lists no such call, and from a plain browser", () => {
  bridge(["info", "takeLink"]);
  openWebPage(URL_);
  app.inApp = false;
  bridge(["openWeb"]);
  openWebPage(URL_);
  expect(calls).toEqual([]);
  expect(outside).toEqual([URL_, URL_]);
});

it.each([["unavailable", [URL_]], ["refused_address", [URL_]], ["busy", []]] as const)("falls back to the phone's browser after `%s` only where nothing opened", async (code, left) => {
  bridge(["openWeb"], () => Promise.reject(Object.assign(new Error(code), { code })));
  openWebPage(URL_);
  await vi.waitFor(() => expect(calls).toHaveLength(1));
  await Promise.resolve();
  await vi.waitFor(() => expect(outside).toEqual(left));
  // Busy: an earlier page still covers this one.
  expect(underWebPage()).toBe(code === "busy");
  document.dispatchEvent(new Event("visibilitychange"));
});

it("falls back, and throws at no one, for an address that is none", async () => {
  bridge(["openWeb"]);
  expect(() => openWebPage("https://")).not.toThrow();
  await vi.waitFor(() => expect(outside).toHaveLength(1));
  expect(calls).toEqual([]);
});

it("changes nothing a parser reads: an address already spelled is the same address", () => {
  expect(nativeAddress("https://example.com/a%7Cb?x=%5E")).toBe("https://example.com/a%7Cb?x=%5E");
});
