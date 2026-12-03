// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readScanned, scanInApp } from "./ScanQr";

const t = ((key: string) => key) as never;

function scannerRejects(code: string) {
  vi.stubGlobal("location", { ...window.location, protocol: "capacitor:" });
  vi.stubGlobal("Capacitor", { nativePromise: async () => { throw Object.assign(new Error(code), { code }); }, addListener: () => ({ remove: () => undefined }) });
}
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
