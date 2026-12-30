// Gallery preview for the next release. The patch number only places the
// draft ahead of published entries. The release supplies its version and date.
import releases from "../releases.json";

const latest = releases.versions[0]!.version;
export const DRAFT_ENTRY = {
  version: latest.replace(/\d+$/, (patch) => String(Number(patch) + 1)),
  date: "2026-12-31",
  highlights: [
    {
      drawing: "limit-continue",
      chapter: null,
      settings: "agents",
      measure: "hide_feature_used:limit_continue",
      text: {
        en: { title: "Work goes on past a usage limit", line: "Add an account in Settings › Agents and turn on its switch: at a limit the conversation goes on in the next one by itself. With none left, press Continue to hand the work to another agent." },
        ko: { title: "사용 한도에 걸려도 일이 멈추지 않아요", line: "설정 › 에이전트에서 계정을 추가하고 '한도에 걸리면 다음 계정으로'를 켜면 대화 그대로 이어 가요. 남은 계정이 없으면 '이어하기'로 다른 에이전트에게 넘기세요." },
        "zh-CN": { title: "达到用量上限，工作也不会停", line: "在 设置 › 智能体 中添加账号并打开开关，达到上限时对话会自动在下一个账号中继续。没有可用账号时，按“继续”交给其他智能体。" },
        ja: { title: "使用上限に達しても仕事は止まりません", line: "設定 › エージェントでアカウントを追加してスイッチを入れると、上限に達したとき会話が次のアカウントで続きます。残りがなければ「続ける」で別のエージェントに任せられます。" },
      },
    },
  ],
  changes: [
    { kind: "change", text: {
      en: "Every agent can have several accounts, and what each has left stands beside it in Settings.",
      ko: "모든 에이전트에 계정을 여러 개 둘 수 있고, 얼마나 남았는지 설정에서 바로 보여요.",
      "zh-CN": "每个智能体都可以添加多个账号，剩余用量直接显示在设置中。",
      ja: "どのエージェントにも複数のアカウントを追加でき、残量が設定に表示されます。",
    } },
  ],
};
