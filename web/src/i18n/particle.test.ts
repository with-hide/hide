import { expect, it } from "vitest";
import { withParticle } from "./particle";

it("puts the Korean particle a name's last sound takes on it, and leaves a name alone in the other languages", () => {
  expect(["마케팅", "운영", "리뷰", "Hide", "Kevin", "봇 3", "봇 2"].map((name) => withParticle(name, "subject", "ko"))).toEqual(["마케팅이", "운영이", "리뷰가", "Hide가", "Kevin이", "봇 3이", "봇 2가"]);
  expect([withParticle("마케팅", "with", "ko"), withParticle("리뷰", "with", "ko")]).toEqual(["마케팅과", "리뷰와"]);
  expect(["Codex", "Pi", "Kevin", "서울"].map((name) => withParticle(name, "toward", "ko"))).toEqual(["Codex로", "Pi로", "Kevin으로", "서울로"]);
  expect(withParticle("마케팅", "subject", "en")).toBe("마케팅");
});
