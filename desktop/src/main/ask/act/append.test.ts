import { describe, expect, it } from "vitest";
import { addedWhole, appendCommand, parseAppended } from "./append";

describe("adding at the end of a box", () => {
  it("takes a helper's answer for what it says, and anything else from one that ran for an add that may have run", () => {
    expect(parseAppended('{"added":[3,5,2]}')).toEqual({ outcome: "added", before: 3, after: 5, units: 2 });
    expect(parseAppended('{"not_run":"kind"}')).toEqual({ outcome: "not_run", why: "kind" });
    expect(parseAppended('{"unknown":"write -25204"}')).toEqual({ outcome: "unknown", why: "write -25204" });
    for (const said of ["", "null", "ok", '{"added":[3,5]}', '{"added":[-1,5,2]}', '{"added":["3",5,2]}']) expect(parseAppended(said).outcome, said).toBe("unknown");
  });

  it("calls an add whole only when the box counts exactly the words more", () => {
    expect(addedWhole({ outcome: "added", before: 3, after: 5, units: 2 })).toBe(true);
    expect(addedWhole({ outcome: "added", before: 3, after: 3, units: 2 })).toBe(false);
    expect(addedWhole({ outcome: "added", before: 0, after: 4, units: 2 })).toBe(false);
  });

  it("asks Windows at the middle of the box, of a window named by digits alone", () => {
    expect(appendCommand("1234", { x: 10, y: 20, width: 100, height: 30 })).toMatch(/\} 1234 60 35$/);
    expect(() => appendCommand("12; calc", { x: 0, y: 0, width: 1, height: 1 })).toThrow();
  });
});
