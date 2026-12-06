import { describe, expect, it } from "vitest";
import { agentReference, mentionCandidates, referenceLands, referenceText, threadReference, threadsLand } from "./agentReference";
import type { SnapshotRest } from "./snapshot";

const reviewer = { pane_id: "w9J:p52", given_name: "reviewer", agent_kind: "codex", identity_label: "가입 페이지 문구 수정" };

describe("an agent reference", () => {
  it("names the agent, its pane id and its task on one line", () => {
    expect(agentReference(reviewer)).toBe("@reviewer (pane w9J:p52 · 가입 페이지 문구 수정)");
  });

  it("falls back to the agent's kind when Herdr knows it by no name", () => {
    expect(agentReference({ ...reviewer, given_name: undefined })).toBe("@codex (pane w9J:p52 · 가입 페이지 문구 수정)");
  });

  it("writes a device pane's full address, so a reader on another machine finds that pane", () => {
    expect(agentReference({ ...reviewer, pane_id: "remote:mini:pane:w2:p7" })).toBe("@reviewer (pane remote:mini:pane:w2:p7 · 가입 페이지 문구 수정)");
  });

  it("never carries a line break, which would submit the prompt it is typed into", () => {
    const text = agentReference({ ...reviewer, identity_label: "첫 줄\n둘째 줄\r\t끝" });
    expect(text).toBe("@reviewer (pane w9J:p52 · 첫 줄 둘째 줄 끝)");
  });

  it("cuts a long task to one short line", () => {
    const text = agentReference({ ...reviewer, identity_label: "가".repeat(200) });
    expect(text).toBe(`@reviewer (pane w9J:p52 · ${"가".repeat(79)}…)`);
  });

  it("names a shell pane by its title, and by its id alone when that is its title", () => {
    expect(referenceText("build", "w9J:p3")).toBe("@build (pane w9J:p3)");
    expect(referenceText("w9J:p3", "w9J:p3")).toBe("@pane w9J:p3");
  });
});

describe("where a reference can be typed", () => {
  const miniRow = (pane_id: string) => ({ pane_id, device_id: "mini" });
  const rest = { navigator: { devices: [{ id: "local", kind: "local" }] }, status: { remote: [{ target_id: "mini", session: { workspaces: [], agents: [miniRow("remote:mini:pane:w2:p7"), miniRow("remote:mini:pane:w2:p1")] } }] } } as unknown as SnapshotRest;

  it("lands in another pane on the same device", () => {
    expect(referenceLands(rest, "w9J:p52", "w9J:p1")).toBe(true);
    expect(referenceLands(rest, "remote:mini:pane:w2:p7", "remote:mini:pane:w2:p1")).toBe(true);
  });

  it("lands a device pane's full address in a pane of this machine, which takes it as given", () => {
    expect(referenceLands(rest, "remote:mini:pane:w2:p7", "w9J:p1")).toBe(true);
  });

  it("refuses the pane it names and a bare id typed into a device's pane, where it would name another pane", () => {
    expect(referenceLands(rest, "w9J:p52", "w9J:p52")).toBe(false);
    expect(referenceLands(rest, "w9J:p52", "remote:mini:pane:w2:p1")).toBe(false);
  });

  it("offers a pane of this machine its own agents and the devices' agents, and a device's pane only its device's", () => {
    const agents = [{ pane_id: "w9J:p1" }, { pane_id: "w9J:p52" }, { pane_id: "remote:mini:pane:w2:p7" }, { pane_id: "remote:mini:pane:w2:p1" }];
    expect(mentionCandidates(rest, agents, "w9J:p1").map((agent) => agent.pane_id)).toEqual(["w9J:p52", "remote:mini:pane:w2:p7", "remote:mini:pane:w2:p1"]);
    expect(mentionCandidates(rest, agents, "remote:mini:pane:w2:p1").map((agent) => agent.pane_id)).toEqual(["remote:mini:pane:w2:p7"]);
  });

  // Mission-132 thread-chips: a pane's `@` offers this machine's Hide Bot threads only where their reference is read.
  it("offers this machine's threads to a pane of this machine, and none to a device's pane or before this machine's id is known", () => {
    expect(threadsLand(rest, "w9J:p1")).toBe(true);
    expect(threadsLand(rest, "remote:mini:pane:w2:p1")).toBe(false);
    expect(threadsLand(null, "w9J:p1")).toBe(false);
  });
});

// The operator's ask (mission-132): a Hide Bot thread's `이름·ID 복사` copies it in a pane reference's shape, its
// address `(thread <n>, device <id>)` being what an agent gives to `hide thread read <n> --device <id>`, which refuses
// on another machine rather than read that machine's thread of the same number.
describe("a thread reference", () => {
  it("names the bot, the thread's number and title, then its address", () => {
    expect(threadReference("Hide Bot", 11, "나 세금떄문에.. 지금 절세할수있는거 올해꺼 좀 찾아볼래?", "14ad0319")).toBe("@Hide Bot #11 나 세금떄문에.. 지금 절세할수있는거 올해꺼 좀 찾아볼래? (thread 11, device 14ad0319)");
  });

  it("keeps to one short line whatever the title holds, the address always whole", () => {
    expect(threadReference("Hide", 3, "첫 줄\n둘째 줄", "mac")).toBe("@Hide #3 첫 줄 둘째 줄 (thread 3, device mac)");
    expect(threadReference("Hide", 3, "가".repeat(200), "mac")).toBe(`@${`Hide #3 ${"가".repeat(200)}`.slice(0, 79)}… (thread 3, device mac)`);
  });
});
