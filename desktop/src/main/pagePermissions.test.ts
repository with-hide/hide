import { describe, expect, it } from "vitest";
import { shellCheckAllowed, shellRequestAllowed } from "./pagePermissions";

describe("Hide's own page's permissions", () => {
  it("grants the clipboard and a capture of sound alone", () => {
    expect(shellRequestAllowed("clipboard-read", {})).toBe(true);
    expect(shellRequestAllowed("clipboard-sanitized-write", {})).toBe(true);
    expect(shellRequestAllowed("media", { mediaTypes: ["audio"] })).toBe(true);
    expect(shellCheckAllowed("media", { mediaType: "audio" })).toBe(true);
  });

  it("refuses the camera, a capture that names no kind, and every other permission", () => {
    expect(shellRequestAllowed("media", { mediaTypes: ["video"] })).toBe(false);
    expect(shellRequestAllowed("media", { mediaTypes: ["audio", "video"] })).toBe(false);
    expect(shellRequestAllowed("media", {})).toBe(false);
    expect(shellCheckAllowed("media", { mediaType: "video" })).toBe(false);
    expect(shellCheckAllowed("media", { mediaType: "unknown" })).toBe(false);
    for (const permission of ["display-capture", "geolocation", "notifications", "openExternal", "fullscreen"]) {
      expect(shellRequestAllowed(permission, { mediaTypes: ["audio"] }), permission).toBe(false);
      expect(shellCheckAllowed(permission, { mediaType: "audio" }), permission).toBe(false);
    }
  });
});
