import { describe, expect, it } from "vitest";
import { framesCommand, handleOf, parseFrames } from "./winFrames";

describe("Windows' visible frames", () => {
  // report-round3-context's window at 150%: GetWindowRect [260,180,622,526], DWM frame [269,180,604,517].
  it("reads PowerShell's frames by window id, and leaves out what is not a frame", () => {
    const { frames, topmost } = parseFrames('{"657970":[269,180,604,517,0],"88":[10,10,300,200,1],"12":[0,0,0,0,0],"13":"x","14":[1,1,9,9]}\r\n');
    expect(new Map(frames)).toEqual(new Map([["w-657970", { x: 269, y: 180, width: 604, height: 517 }], ["w-88", { x: 10, y: 10, width: 300, height: 200 }]]));
    // A window always on top is told apart: the list puts it before the app in front.
    expect([...topmost]).toEqual(["w-88"]);
    expect(parseFrames("Add-Type : error").frames.size).toBe(0);
    expect(parseFrames("").frames.size).toBe(0);
  });

  it("asks about window handles only, as a script block's arguments", () => {
    expect(handleOf("w-657970")).toBe("657970");
    expect(handleOf("w-abc")).toBeNull();
    expect(framesCommand(["1", "22"]).endsWith(" } 1 22")).toBe(true);
    expect(() => framesCommand(["1; Remove-Item x"])).toThrow();
  });
});
