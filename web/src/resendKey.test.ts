import { expect, it } from "vitest";
import { resendKey } from "./resendKey";

it("sends the same thing again with its first key until the core takes it, and anything changed with a new one", () => {
  const keys = resendKey();
  const first = keys.of("post: 배포 점검해 줘");
  expect(keys.of("post: 배포 점검해 줘")).toBe(first);
  const changed = keys.of("post: 배포 점검해 줘, 서명도");
  expect(changed).not.toBe(first);
  expect(keys.of("post: 배포 점검해 줘, 서명도")).toBe(changed);
  keys.taken();
  expect(keys.of("post: 배포 점검해 줘, 서명도")).not.toBe(changed);
});
