import { describe, expect, it } from "vitest";
import type { Peer } from "./pairing";
import { chosenItems, copyGroups, copyingPeer, copyOutcome, firstChoice, followUpLines, type SettingsCopyRow } from "./settingsCopy";
import { blankPeer } from "./blankRows";

// The rules come from docs/ui-behavior/settings.md, Copying settings from the window's computer, and mockup v3 (mission-121).

const peer = (over: Partial<Peer> = {}): Peer => ({ ...blankPeer(), key: "aa", device_id: "mbp", name: "MacBook Pro", connected: true, settings_copy: true, opened_by: "active", ...over });

const rows: SettingsCopyRow[] = [
  { item: "appearance", same: false, outcome: null },
  { item: "sleep_after", same: true, outcome: null },
  { item: "labs", same: false, outcome: null },
  { item: "agents", same: false, outcome: null, not_installed: ["grok"] },
  { item: "profiles", same: false, outcome: null },
];

describe("the button", () => {
  it("shows only on another computer's screen whose Hide and this one's both copy, while it is connected", () => {
    expect(copyingPeer([peer()], "aa")?.name).toBe("MacBook Pro");
    // A computer's own window learns no viewer key.
    expect(copyingPeer([peer()], null)).toBeNull();
    // Either side runs an older Hide.
    expect(copyingPeer([peer({ settings_copy: false })], "aa")).toBeNull();
    expect(copyingPeer([peer({ settings_copy: undefined })], "aa")).toBeNull();
    expect(copyingPeer([peer({ connected: false })], "aa")).toBeNull();
    // Another computer than the one whose window shows this screen.
    expect(copyingPeer([peer({ key: "bb" })], "aa")).toBeNull();
    expect(copyingPeer(undefined, "aa")).toBeNull();
  });
});

describe("the preview", () => {
  it("lists the store, agents and profiles as finished on the server and the rest as copied as they are, in the core's order", () => {
    const { asIs, finish } = copyGroups([...rows.slice(0, 3), { item: "skills", same: false, outcome: null }, ...rows.slice(3)]);
    expect(asIs.map((row) => row.item)).toEqual(["appearance", "sleep_after", "labs"]);
    expect(finish.map((row) => row.item)).toEqual(["skills", "agents", "profiles"]);
  });

  it("starts with every item chosen that the server does not have the same already, and never sends one that is the same", () => {
    expect(firstChoice(rows)).toEqual(["appearance", "labs", "agents", "profiles"]);
    // A same row stays out even when something marks it chosen.
    expect(chosenItems(rows, new Set(["sleep_after", "labs", "profiles"] as const))).toEqual(["labs", "profiles"]);
    expect(chosenItems(rows, new Set())).toEqual([]);
  });
});

describe("the result", () => {
  it("counts what was copied and lists each failed item, leaving out what was not chosen", () => {
    const ended: SettingsCopyRow[] = [
      { item: "appearance", same: true, outcome: "copied" },
      { item: "sleep_after", same: true, outcome: null },
      { item: "labs", same: false, outcome: "failed" },
      { item: "agents", same: false, outcome: "copied" },
    ];
    expect(copyOutcome(ended)).toEqual({ copied: ["appearance", "agents"], failed: ["labs"] });
  });

  it("puts each sign-in on its own line and one profile's or MCP server's empty keys on one line", () => {
    const lines = followUpLines([
      { kind: "agent_sign_in", agent: "claude-code" },
      { kind: "profile_variable", agent: "codex", profile: "opengateway", variable: "OPENAI_API_KEY" },
      { kind: "code_host_sign_in", host: "github", command: "gh auth login" },
      { kind: "profile_variable", agent: "codex", profile: "opengateway", variable: "OPENAI_BASE_URL" },
      { kind: "profile_variable", agent: "claude-code", profile: "opengateway", variable: "ANTHROPIC_API_KEY" },
      { kind: "mcp_key", server: "github", key: "GITHUB_TOKEN" },
      { kind: "mcp_key", server: "github", key: "GITHUB_HOST" },
    ]);
    expect(lines).toEqual([
      { kind: "agent_sign_in", agent: "claude-code" },
      { kind: "profile", agent: "codex", profile: "opengateway", variables: ["OPENAI_API_KEY", "OPENAI_BASE_URL"] },
      { kind: "code_host_sign_in", host: "github", command: "gh auth login" },
      // The same name under another agent is another profile.
      { kind: "profile", agent: "claude-code", profile: "opengateway", variables: ["ANTHROPIC_API_KEY"] },
      { kind: "mcp", server: "github", keys: ["GITHUB_TOKEN", "GITHUB_HOST"] },
    ]);
  });
});

describe("the footer", () => {
  it("names what was left out as the same while there are two at most, and counts them past that", async () => {
    const { clientI18n } = await import("./i18n/translator");
    const { sameNote } = await import("./settingsCopy");
    const language = clientI18n.language;
    await clientI18n.changeLanguage("ko");
    try {
      expect(sameNote(["잠들기"], clientI18n.t)).toBe("잠들기: 이미 같아서 빠졌어요");
      expect(sameNote(["잠들기", "Labs"], clientI18n.t)).toBe("잠들기, Labs: 이미 같아서 빠졌어요");
      expect(sameNote(["화면", "잠들기", "Labs"], clientI18n.t)).toBe("3개는 이미 같아서 빠졌어요");
    } finally {
      await clientI18n.changeLanguage(language);
    }
  });
});
