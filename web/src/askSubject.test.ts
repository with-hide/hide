import { describe, expect, it } from "vitest";
import { askParts } from "./components/agent-tree";
import { askSubjectLead, askSubjectNotice } from "./askSubject";
import { lineText } from "./agentRow";
import { createInterfaceI18n } from "./i18n/instance";

const decision = { cause: "mission_decision", line: "뼈대의 check 줄을 건너뛸까요?" } as const;

describe("a mission decision laid on its Conductor's row (needs-you-cleanup B1, B9)", () => {
  it("says the decision's line with no verb before it", async () => {
    const { t: ko } = await createInterfaceI18n("ko");
    expect(askParts(ko, { verb: "answer", what: null, more: 0, subject: decision })).toEqual({ lead: null, text: decision.line, tail: null });
    const agent = { status_code: "question" as const };
    expect(lineText(ko, agent, { text: "", mode: "request", subject: decision })).toBe(decision.line);
  });

  it("counts the other asks under the same root after the one that waited longest", async () => {
    const { t: ko } = await createInterfaceI18n("ko");
    expect(askParts(ko, { verb: "answer", what: "어느 쪽으로 갈까요?", more: 2 })).toEqual({ lead: null, text: "어느 쪽으로 갈까요?", tail: "외 2건" });
    expect(askParts(ko, { verb: "answer", what: null, more: 1, subject: { cause: "plan_review", steps: 3 } })).toEqual({ lead: null, text: "작업 단계 검토 · 3단계", tail: "외 1건" });
  });
});

describe("a mission node raised to the operator, laid on its Conductor's row (PRD mission-node-simple B14)", () => {
  it("says the node and why, in every language", async () => {
    const { t: ko } = await createInterfaceI18n("ko");
    const { t: en } = await createInterfaceI18n("en");
    const raised = { cause: "mission_attention", node: "device-row-simple", reason: "merged_unproven" } as const;
    expect(askParts(ko, { verb: "answer", what: null, more: 0, subject: raised })).toEqual({ lead: null, text: "device-row-simple · PR 머지됨, 통과 안 된 완료 기준이 있음", tail: null });
    expect(askParts(en, { verb: "answer", what: null, more: 0, subject: { ...raised, reason: "worker_ended" } })).toEqual({ lead: null, text: "device-row-simple · Worker ended with work left", tail: null });
  });

  it("says a refused close as work done with check records missing, and how many nodes lack one when the core counted", async () => {
    const { t: ko } = await createInterfaceI18n("ko");
    const { t: en } = await createInterfaceI18n("en");
    const refused = { cause: "mission_attention", node: "calls", reason: "close_refused" } as const;
    expect(askParts(ko, { verb: "answer", what: null, more: 0, subject: refused }).text).toBe("calls · 작업은 끝남 · 확인 기록 빠짐");
    expect(askParts(ko, { verb: "answer", what: null, more: 0, subject: { ...refused, unmet: 3 } }).text).toBe("calls · 작업은 끝남 · 확인 기록 빠짐 3개");
    expect(askParts(en, { verb: "answer", what: null, more: 0, subject: { ...refused, unmet: 3 } }).text).toBe("calls · Work is done · 3 check records missing");
  });
});

describe("a brief or a letter the agent has not confirmed, laid on its row", () => {
  it("says it is not known whether the input went in and to check the terminal, as a stuck mission worker's cause does (B4), not received only when its composer held it, and when its typings are used up, in every language", async () => {
    const brief = { cause: "input_unconfirmed", input: "brief", spent: false, held: false } as const;
    const words = {
      en: ["not known whether the sent text went in · check in the terminal", "Brief not received", "retries used up"],
      ko: ["보낸 글이 들어갔는지 모름 · 터미널에서 확인", "브리프 못 받음", "재시도 다 씀"],
      "zh-CN": ["不知道发送的内容是否已输入 · 请在终端中确认", "未收到简报", "重试已用完"],
      ja: ["送った文が入ったか不明 · ターミナルで確認", "ブリーフ未受信", "再試行を使い切り"],
    } as const;
    for (const [language, [unknown, held, spent]] of Object.entries(words)) {
      const { t } = await createInterfaceI18n(language as keyof typeof words);
      expect(askParts(t, { verb: "answer", what: null, more: 0, subject: brief }), language).toEqual({ lead: null, text: unknown, tail: null });
      expect(askParts(t, { verb: "answer", what: null, more: 0, subject: { ...brief, input: "letter" } }).text, language).toBe(unknown);
      expect(askParts(t, { verb: "answer", what: null, more: 0, subject: { ...brief, held: true } }).text, language).toBe(held);
      expect(askParts(t, { verb: "answer", what: null, more: 0, subject: { ...brief, spent: true } }).text, language).toBe(`${unknown} · ${spent}`);
      // The same words the mission's 내 차례 and lists give the cause.
      expect(unknown, language).toBe(t("mission.turn.cause.input_unconfirmed"));
    }
  });
});

describe("a person's turn an agent declared (PRD ask-human B9, B13)", () => {
  it("says its kind's word and place on a row, and adds the device in a notification, in every language", async () => {
    const { t: ko } = await createInterfaceI18n("ko");
    const { t: en } = await createInterfaceI18n("en");
    const turn = { cause: "human_turn", id: "a.1", kind: "auth", place: "github.com/login", device: "mini" } as const;
    expect(askParts(ko, { verb: "answer", what: null, more: 1, subject: turn })).toEqual({ lead: null, text: "인증 · github.com/login", tail: "외 1건" });
    expect(askParts(en, { verb: "answer", what: null, more: 0, subject: { ...turn, kind: "permission" } }).text).toBe("Permission · github.com/login");
    expect(askSubjectNotice(ko, turn)).toBe("인증 · github.com/login · mini");
    expect(askSubjectNotice(ko, { ...turn, device: undefined })).toBe("인증 · github.com/login");
    expect(askSubjectLead(ko, turn)).toBe("사람 차례");
  });
});

describe("a stop on a screen only a person ends, laid on its row (with-hide/hide#3841)", () => {
  it("says what stopped it on the row's line and in 내 차례, whatever the turn before left as its line, in every language", async () => {
    const { t: ko } = await createInterfaceI18n("ko");
    const { t: en } = await createInterfaceI18n("en");
    const agent = { status_code: "approval" as const };
    const stop = (asks: "another_account" | "refused_send" | "usage_limit") => ({ cause: "screen", asks }) as const;
    expect(lineText(ko, agent, { text: "", mode: "request", subject: stop("another_account") })).toBe("다른 계정 세션이라 멈췄어요");
    expect(lineText(ko, agent, { text: "", mode: "request", subject: stop("refused_send") })).toBe("보낸 말이 거부됐어요");
    expect(askParts(ko, { verb: "approval", what: "이전 턴의 말", more: 0, subject: stop("usage_limit") }).text).toBe("사용 한도에 닿았어요");
    expect(askParts(en, { verb: "approval", what: null, more: 0, subject: stop("another_account") }).text).toBe("Stopped: this session belongs to another account");
    for (const language of ["zh-CN", "ja"] as const) {
      const { t } = await createInterfaceI18n(language);
      for (const asks of ["folder_trust", "sign_in", "another_account", "refused_send", "usage_limit"] as const) {
        expect(askSubjectNotice(t, { cause: "screen", asks })).not.toMatch(/agents\.screen/);
      }
    }
  });
});

describe("a parent that rests without answering its child's question (mission-142)", () => {
  const unanswered = { cause: "child_unanswered", child: "m5-removal-verify" } as const;

  it("says whose question stayed unanswered and what the operator does, never the parent's remaining work, in every language", async () => {
    const words = {
      en: "Stopped without answering · m5-removal-verify's question · open it to have it answer",
      ko: "답하지 않고 멈춤 · m5-removal-verify 질문 · 열어서 답하게 하기",
      "zh-CN": "未回答就停下 · m5-removal-verify的提问 · 打开后让它回答",
      ja: "回答せず停止 · m5-removal-verifyの質問 · 開いて答えさせる",
    } as const;
    for (const [language, text] of Object.entries(words)) {
      const { t } = await createInterfaceI18n(language as keyof typeof words);
      expect(askParts(t, { verb: "answer", what: null, more: 1, subject: unanswered }).text, language).toBe(text);
      expect(askSubjectNotice(t, unanswered), language).toBe(text);
    }
  });

  it("says the operator answers it on the child when the ask is the child's raised question, in every language", async () => {
    const here = { ...unanswered, answer_here: true } as const;
    const words = {
      en: "Stopped without answering · m5-removal-verify's question · open it to answer",
      ko: "답하지 않고 멈춤 · m5-removal-verify 질문 · 열어서 답하기",
      "zh-CN": "未回答就停下 · m5-removal-verify的提问 · 打开后回答",
      ja: "回答せず停止 · m5-removal-verifyの質問 · 開いて答える",
    } as const;
    for (const [language, text] of Object.entries(words)) {
      const { t } = await createInterfaceI18n(language as keyof typeof words);
      expect(askParts(t, { verb: "answer", what: null, more: 0, subject: here }).text, language).toBe(text);
    }
  });

  it("is the line a row draws in place of the parent's own words, on the desktop and on the phone, which draw the same parts", async () => {
    const { t: ko } = await createInterfaceI18n("ko");
    const agent = { status_code: "question" as const };
    const said = "답하지 않고 멈춤 · m5-removal-verify 질문 · 열어서 답하게 하기";
    expect(lineText(ko, agent, { text: "", mode: "request", subject: unanswered })).toBe(said);
    expect(askParts(ko, { verb: "answer", what: "검증 2라운드와 병합이 아직 남았습니다", more: 0, subject: unanswered })).toEqual({ lead: null, text: said, tail: null });
    expect(askSubjectLead(ko, unanswered)).toBeNull();
  });
});
