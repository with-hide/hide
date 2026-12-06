// @vitest-environment jsdom
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { initSync, type PairingQr } from "../../../hide-relay-protocol/web";
import computerQr from "../../../hide-relay-protocol/tests/fixtures/pairing-qr.json";
import { mobileRelayCatalogs } from "../i18n/resources/mobileRelay";
import { followNativeLinks } from "./nativeLink";
import { readScanned, scanInApp } from "./ScanQr";

// The decoder every pairing uses, the phone build's own module, read from disk where a page fetches it.
vi.mock("./relayRuntime", () => ({
  relayReady: async () => initSync({ module: fs.readFileSync(path.resolve(__dirname, "../../../hide-relay-protocol/pkg/relay_bg.wasm")) }),
}));

const t = ((key: string) => key) as never;

function onPlatform(platform: "ios" | "android", nativePromise: (plugin: string, method: string) => Promise<unknown>) {
  vi.stubGlobal("location", platform === "ios" ? { ...window.location, protocol: "capacitor:" } : { ...window.location, protocol: "https:", origin: "https://localhost" });
  vi.stubGlobal("Capacitor", { getPlatform: () => platform, nativePromise, addListener: () => ({ remove: () => undefined }) });
}
function scannerRejects(code: string, platform: "ios" | "android" = "ios") {
  onPlatform(platform, async () => { throw Object.assign(new Error(code), { code }); });
}
/** Words that would send the person to a camera permission, in every language the page speaks. */
const PERMISSION = /권한|허용|permission|allow|access|許可|权限|允许/i;
beforeEach(() => vi.unstubAllGlobals());
afterEach(() => vi.unstubAllGlobals());

describe("the app's QR scanner failures", () => {
  it("says the camera is busy when another screen holds it, not that a permission is missing", async () => {
    scannerRejects("busy");
    const fail = vi.fn();
    await scanInApp(t, vi.fn(), fail);
    expect(fail).toHaveBeenCalledWith("cameraBusy");
  });

  it("keeps the camera message for a camera that cannot be used, and says nothing when the person closes it", async () => {
    const fail = vi.fn();
    scannerRejects("camera_unavailable");
    await scanInApp(t, vi.fn(), fail);
    expect(fail).toHaveBeenCalledWith("cameraError");
    fail.mockClear();
    scannerRejects("cancelled");
    await scanInApp(t, vi.fn(), fail);
    expect(fail).not.toHaveBeenCalled();
  });
});

describe("Android's scanner that did not open", () => {
  it("says why for each answer of the app (still fetched, Play services, anything else) and never names a permission", async () => {
    const fail = vi.fn();
    for (const [code, error] of [["scanner_downloading", "scannerDownloading"], ["play_services_missing", "scannerNoPlayServices"], ["scanner_failed", "scannerFailed"],
      // An Android app from before these answers said `unavailable` for every failure.
      ["unavailable", "scannerFailed"], ["something_new", "scannerFailed"]] as const) {
      scannerRejects(code, "android");
      await scanInApp(t, vi.fn(), fail);
      expect(fail).toHaveBeenLastCalledWith(error);
    }
    for (const [language, words] of Object.entries(mobileRelayCatalogs)) {
      for (const key of ["scannerDownloading", "scannerNoPlayServices", "scannerFailed", "scannerPaste"] as const) {
        const line = (words as Record<string, string>)[`mobile.relay.${key}`];
        expect(line, `${language} ${key}`).toBeTruthy();
        expect(line, `${language} ${key}`).not.toMatch(PERMISSION);
      }
    }
    // The wording the operator approved for a scanner still being fetched.
    expect(mobileRelayCatalogs.ko["mobile.relay.scannerDownloading"]).toBe("스캐너를 준비하고 있어요. 잠시 뒤 다시 누르거나 폰 카메라로 QR을 찍어 주세요.");
  });

  it("leaves the iPhone's camera wording as it was, since iOS does ask for the camera", async () => {
    const fail = vi.fn();
    scannerRejects("unavailable", "ios");
    await scanInApp(t, vi.fn(), fail);
    expect(fail).toHaveBeenLastCalledWith("cameraError");
    expect(mobileRelayCatalogs.ko["mobile.relay.cameraError"]).toBe("카메라를 사용할 수 없어요. 권한을 켜거나 QR 링크를 붙여넣으세요.");
  });
});

describe("a code that is not a Hide pairing link", () => {
  it("comes back from the app's scanner as why only, so the page says it instead of the camera reopening", async () => {
    const fail = vi.fn();
    scannerRejects("not_hide_qr");
    await scanInApp(t, vi.fn(), fail);
    expect(fail).toHaveBeenLastCalledWith("notHideQr");
    scannerRejects("old_hide_qr");
    await scanInApp(t, vi.fn(), fail);
    expect(fail).toHaveBeenLastCalledWith("oldHideQr");
  });

  it("is told apart in the browser by the rule the app's scanners use", () => {
    // The QR a Mac on Tailscale showed before one QR served every phone (hided's v1, the /m/ page).
    expect(readScanned("https://mac.tail1234.ts.net/m/#pair=eyJ2IjoxLCJjb2RlIjoiYyJ9")).toBe("oldHideQr");
    for (const text of ["WIFI:S:home;T:WPA;P:secret;;", "https://example.com/", "https://example.com/#pair=abc", "https://example.com/m/#pair=a.b",
      "http://mac.tail1234.ts.net/m/#pair=abc", "https://mac.tail1234.ts.net/m/#pair=" + "a".repeat(1024)]) expect(readScanned(text)).toBe("notHideQr");
    // A link of Hide's own origin that does not decode is a broken Hide link, not a stranger's code.
    expect(readScanned("https://app.withhide.dev/#pair=abc")).toBe("qrError");
  });
});

describe("the QR a computer draws", () => {
  // The pairing it carries, from the fixture made without Hide's code (hide-relay-protocol/tests/fixtures/README.md).
  const pairing: PairingQr = { v: 2, name: computerQr.name, device_key: computerQr.device_key, noise_key: computerQr.noise_key, room: computerQr.room, code: computerQr.code };

  it("reaches the pairing screen whole from either app's scanner, as the same pairing a link that opened the app gives", async () => {
    for (const platform of ["ios", "android"] as const) {
      onPlatform(platform, async (plugin, method) => {
        if (plugin === "HideScanner" && method === "scan") return { value: computerQr.link };
        if (plugin === "HideApp" && method === "takeLink") return { link: computerQr.link };
        throw new Error(`${plugin}.${method}`);
      });
      const onPair = vi.fn();
      const fail = vi.fn();
      await scanInApp(t, onPair, fail);
      expect(fail, platform).not.toHaveBeenCalled();
      expect(onPair, platform).toHaveBeenCalledWith(pairing);
      const linked = await new Promise((resolve, reject) => {
        const stop = followNativeLinks((pair, link) => { stop(); resolve({ pair, link }); }, reject);
      });
      expect(linked, platform).toEqual({ pair: pairing, link: computerQr.link });
    }
    // The browser's own camera reads it by the same rule.
    expect(readScanned(computerQr.link)).toEqual(pairing);
  });
});
