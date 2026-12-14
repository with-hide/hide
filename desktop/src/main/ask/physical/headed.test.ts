import { expect, it } from "vitest";
import { headedArgs } from "./headed";

// agent-desktop 1.4.1 refuses `--timeout-ms` on focus-window, mouse-click, mouse-wheel and mouse-move (a live
// candidate's every headed call failed with it): only the commands that take it get it.
it("passes agent-desktop's own deadline only to the commands that take one", () => {
  expect(headedArgs(["list-windows"], 4000)).toEqual(["list-windows", "--timeout-ms", "4000"]);
  expect(headedArgs(["snapshot", "--headed"], 4000)).toEqual(["snapshot", "--timeout-ms", "4000", "--headed"]);
  for (const command of ["focus-window", "mouse-click", "mouse-wheel", "mouse-move"]) {
    expect(headedArgs([command, "--headed", "--xy=1,2"], 4000)).toEqual([command, "--headed", "--xy=1,2"]);
  }
});
