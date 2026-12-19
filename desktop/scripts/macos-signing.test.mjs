import path from "node:path";
import { describe, expect, it } from "vitest";
import { developerIdOptions, staple } from "./macos-signing.mjs";
import { LIVE_SPEECH_HELPER, NOTIFICATION_HELPER } from "./macos-helpers.mjs";
import { APP_IDENTITY } from "./app-identity.mjs";

/** A stapler answering `statuses` in order, recording each call and each pause. */
function stapler(...statuses) {
  const calls = [];
  const pauses = [];
  const run = (target) => {
    calls.push(target);
    return { status: statuses[calls.length - 1] };
  };
  return { calls, pauses, options: { run, pause: (seconds) => pauses.push(seconds) } };
}

describe("staple", () => {
  it("fetches the ticket again after Apple's ticket service drops the connection", () => {
    const fake = stapler(68, 65, 0);
    staple("/out/hide.app", fake.options);
    expect(fake.calls).toEqual(["/out/hide.app", "/out/hide.app", "/out/hide.app"]);
    expect(fake.pauses).toEqual([10, 20]);
  });

  it("fails after the sixth try that cannot fetch the ticket", () => {
    const fake = stapler(68, 68, 68, 68, 68, 68, 0);
    expect(() => staple("/out/hide.dmg", fake.options)).toThrow("exit 68 after 6 tries");
    expect(fake.calls).toHaveLength(6);
    expect(fake.pauses).toEqual([10, 20, 40, 80, 160]);
  });

  it("fails at once when the target itself cannot be stapled", () => {
    const fake = stapler(1, 0);
    expect(() => staple("/out/hide.app", fake.options)).toThrow("exit 1 after 1 try");
    expect(fake.pauses).toEqual([]);
  });
});

describe("developerIdOptions", () => {
  it("signs hide-live-speech and hide-notification-status under the app's bundle identifier with executable entitlements", () => {
    const options = developerIdOptions(
      { identity: "Developer ID Application: Test (TEAM123456)" },
      ["hided", "hide"],
      "/entitlements",
      { [NOTIFICATION_HELPER]: APP_IDENTITY.identifier, [LIVE_SPEECH_HELPER]: APP_IDENTITY.identifier },
      { hided: APP_IDENTITY.identifier },
    );
    expect(options.osxSign.optionsForFile(`/out/hide.app/Contents/MacOS/${LIVE_SPEECH_HELPER}`)).toEqual({
      entitlements: path.join("/entitlements", "executable.plist"),
      additionalArguments: ["--identifier", APP_IDENTITY.identifier],
    });
    expect(options.osxSign.optionsForFile(`/out/hide.app/Contents/MacOS/${NOTIFICATION_HELPER}`)).toEqual({
      entitlements: path.join("/entitlements", "executable.plist"),
      additionalArguments: ["--identifier", APP_IDENTITY.identifier],
    });
  });
});
