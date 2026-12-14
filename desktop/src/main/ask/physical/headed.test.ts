import { expect, it } from "vitest";
import { headedArgs } from "./headed";

// agent-desktop 1.4.1 refuses `--timeout-ms` on focus-window, mouse-click, mouse-wheel, mouse-move and press (a live
// candidate's every headed call failed with it): only the commands that take it get it.
it("passes agent-desktop's own deadline only to the commands that take one", () => {
  expect(headedArgs(["list-windows"], 4000)).toEqual(["list-windows", "--timeout-ms", "4000"]);
  expect(headedArgs(["type", "--headed", "--", "@r1:2", "hi"], 4060)).toEqual(["type", "--timeout-ms", "4060", "--headed", "--", "@r1:2", "hi"]);
  for (const command of ["focus-window", "mouse-click", "mouse-wheel", "mouse-move", "press"]) {
    expect(headedArgs([command, "--headed", "--xy=1,2"], 4000)).toEqual([command, "--headed", "--xy=1,2"]);
  }
});
