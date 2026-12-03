import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { BOT_ANIMALS, BOT_COLORS, botLook, deskBotFace } from "./bots";

const contract = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../contracts/snapshot-wire-enums.json"), "utf8")) as { desk_bot_animal: string[]; desk_bot_color: string[] };

describe("a bot's face", () => {
  it("lists the animals and colours in the core's order, which the name's hash indexes", () => {
    expect([...BOT_ANIMALS]).toEqual(contract.desk_bot_animal);
    expect([...BOT_COLORS]).toEqual(contract.desk_bot_color);
  });

  // The same names and answers as the core's `a_bot_s_face_is_its_name_s_until_one_is_picked`: every screen, the
  // phone and the core read one face from a name.
  it("reads the animal and colour the core reads from the same name", () => {
    expect(botLook("Reviewer")).toEqual({ animal: "cat", color: "teal" });
    expect(botLook("리뷰어")).toEqual({ animal: "rabbit", color: "coral" });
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
