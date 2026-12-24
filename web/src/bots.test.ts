import { describe, expect, it } from "vitest";

import { wireWords } from "../test/wireWords";
import { BOT_ANIMALS, BOT_COLORS, botLook, deskBotFace } from "./bots";

describe("a bot's face", () => {
  it("lists the animals and colours in the core's order, which the name's hash indexes", () => {
    expect([...BOT_ANIMALS]).toEqual(wireWords("DeskBotAnimal"));
    expect([...BOT_COLORS]).toEqual(wireWords("DeskBotColor"));
  });

  // The same names and answers as the core's `a_bot_s_face_is_its_name_s_until_one_is_picked`, every animal and every
  // colour among them: every screen, the phone and the core read one face from a name.
  it("reads the animal and colour the core reads from the same name", () => {
    const faces = { Reviewer: ["cat", "teal"], 리뷰어: ["rabbit", "coral"], 크리에이터: ["cat", "slate"], 빌드: ["penguin", "sage"], Guide: ["penguin", "lavender"], Music: ["koala", "charcoal"], 요리: ["fox", "mustard"], QA: ["otter", "coral"], Travel: ["frog", "coral"] };
    for (const [name, [animal, color]] of Object.entries(faces)) expect(botLook(name), name).toEqual({ animal, color });
    expect([new Set(Object.values(faces).map(([animal]) => animal)).size, new Set(Object.values(faces).map(([, color]) => color)).size]).toEqual([BOT_ANIMALS.length, BOT_COLORS.length]);
  });

  it("is Hide's icon for the default bot, else the picture given, else the look picked or its name's", () => {
    const photo = { name: "me.png", bytes: 10, path: "/sent/hide-s1-0.png" };
    const picked = { animal: "otter", color: "sage" } as const;
    expect(deskBotFace({ default: true, name: "Hide", look: null, photo })).toEqual({ kind: "hide" });
    expect(deskBotFace({ default: false, name: "Reviewer", look: picked, photo })).toEqual({ kind: "photo", photo });
    expect(deskBotFace({ default: false, name: "Reviewer", look: picked, photo: null })).toEqual({ kind: "look", look: picked });
    expect(deskBotFace({ default: false, name: "Reviewer", look: null, photo: null })).toEqual({ kind: "look", look: { animal: "cat", color: "teal" } });
  });
});
