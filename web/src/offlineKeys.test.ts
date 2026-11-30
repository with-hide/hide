import { describe, expect, it } from "vitest";
import { offlineKeys } from "./offlineKeys";

describe("keys typed while the page's socket is not open", () => {
  it("tell the operator once until the socket opens again, and only for typing", () => {
    let told = 0;
    const keys = offlineKeys(() => (told += 1));
    keys.dropped("view");
    expect(told).toBe(0);
    keys.dropped("key");
    keys.dropped("key");
    expect(told).toBe(1);
    keys.opened();
    keys.dropped("key");
    expect(told).toBe(2);
  });
});
