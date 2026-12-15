import { expect, it } from "vitest";
import { botConnections, outsideReaches, sentenceText } from "./externalTools";
import { createInterfaceI18n } from "./i18n/instance";
import type { InterfaceLanguage } from "./i18n/locale";
import type { AccessConnection, AccessSection } from "./snapshot";

const link = (id: string, name: string, mode: AccessConnection["mode"]): AccessConnection => ({
  id, name, mode, program: null, created_ms: 0, last_used_ms: 0, post_count: 0, agent_count: 0, mission_count: 0,
} as AccessConnection);
const section = (over: Partial<AccessSection>): AccessSection => ({ machine: "m", limit: 16, pending: [], invites: [], connections: [], ...over });

it("gives a bot its own connections and codes, and says an outside AI reaches it only through them (B1, B5, B13)", () => {
  const access = section({
    connections: [link("c1", "Hermes", { kind: "bot", bot: "b1" }), link("c2", "orca", { kind: "bot", bot: "b2" })],
    invites: [{ id: "i1", name: "new", mode: { kind: "bot", bot: "b1" }, created_ms: 0, expires_ms: 1 }],
  });
  expect(botConnections(access, "b1").connections.map((row) => row.id)).toEqual(["c1"]);
  expect(botConnections(access, "b1").invites.map((row) => row.id)).toEqual(["i1"]);
  expect(outsideReaches(access, "b1")).toBe(true);
  expect(outsideReaches(access, "b3")).toBe(false);
  expect(outsideReaches(section({ connections: [link("c3", "all", { kind: "full" })] }), "b3")).toBe(false);
  expect(outsideReaches(null, "b1")).toBe(false);
});

it("builds one pasteable bot connect sentence for any computer with macOS/Linux and Windows install lines in every language", async () => {
  const code = "hb1-eyJ2IjoxLCJyb29tIjoiYWJjX2RlZi0xMjMifQ";
  const cases: readonly [InterfaceLanguage, string, string][] = [
    ["en", "Lectures", "any computer"],
    ["ko", "강의준비", "어느 컴퓨터에서나"],
    ["zh-CN", "课程准备", "任何电脑"],
    ["ja", "講義準備", "どのコンピュータ"],
  ];
  for (const [language, bot, anyComputer] of cases) {
    const i18n = await createInterfaceI18n(language);
    const t = i18n.getFixedT(language);
    const sentence = sentenceText(bot, code, t);
    const lead = t("externalTools.sentence.lead.bot", { bot });
    expect(sentence, `${language} sentence names the bot`).toContain(bot);
    expect(sentence, `${language} sentence says any computer`).toContain(anyComputer);
    expect(sentence, `${language} sentence includes sh installer`).toContain("curl -fsSL https://withhide.dev/cli | sh");
    expect(sentence, `${language} sentence includes PowerShell installer`).toContain("irm https://withhide.dev/cli.ps1 | iex");
    expect(sentence, `${language} sentence includes join code`).toContain(`hide bot join ${code}`);
    expect(sentence, `${language} sentence includes guide`).toContain("hide guide bots");
    expect(sentence, `${language} sentence is one block without newlines`).not.toContain("\n");
    expect(sentence, `${language} sentence has no leftover placeholders`).not.toMatch(/\{\{.*\}\}/);
    expect(lead, `${language} lead names the bot`).toContain(bot);
    expect(lead, `${language} lead has no leftover placeholders`).not.toMatch(/\{\{.*\}\}/);
  }
});
