import { expect, it } from "vitest";
import { contextShown } from "./context-meter";

it("shows a lasting conversation's reported share from 80 percent and never invents a reading", () => {
  const below = { used: 79, size: 100 };
  const warning = { used: 80, size: 100 };
  expect(contextShown(null, true)).toBeNull();
  expect(contextShown(below, true)).toBeNull();
  expect(contextShown(warning, true)).toEqual(warning);
  expect(contextShown(below, false)).toEqual(below);
});
