import { expect, it } from "vitest";
import { saysMore, whyAsked } from "./whyAsked";

const question = { text: "토스와 카카오페이 중 무엇을 먼저 붙일까요?", quote: "어느 쪽을 먼저 할까요?" };
const lit = (why: ReturnType<typeof whyAsked>) => why?.asks && why.words.slice(why.asks.from, why.asks.to);

it("takes the paragraph that holds the question's sentence, its marks dropped", () => {
  const why = whyAsked("문서를 읽었어요.\n\n둘 다 하루쯤 걸려요. **어느 쪽을 먼저 할까요?**\n\n추천은 토스예요.", question);
  expect([why?.lead, why?.words, lit(why), saysMore(why!)]).toEqual([null, "둘 다 하루쯤 걸려요. 어느 쪽을 먼저 할까요?", "어느 쪽을 먼저 할까요?", true]);
});

it("adds the paragraph before when the question stands alone, and no table or heading as one", () => {
  const alone = whyAsked("둘 다 하루쯤 걸려요.\n\n어느 쪽을 먼저 할까요?", question);
  expect([alone?.lead, alone?.words, saysMore(alone!)]).toEqual(["둘 다 하루쯤 걸려요.", "어느 쪽을 먼저 할까요?", false]);
  const table = whyAsked("| 토스 | 하루 |\n| --- | --- |\n\n어느 쪽을 먼저 할까요?", question);
  expect([table?.lead, saysMore(table!)]).toEqual([null, true]);
});

it("says nothing for a message that does not hold the sentence, whose paragraphs are about something else, or an empty one", () => {
  expect(whyAsked("문서를 읽었어요.\n\n첫 화면을 공개할까요?", question)).toBeNull();
  expect(whyAsked(" \n\n---\n", question)).toBeNull();
});
