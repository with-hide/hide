import type { Catalog, Catalogs } from "../../schema";

// The words (`practice/chapters/find.ts`).
const en = {
  "practice.find.title": "Find earlier work",
  "practice.find.summary": "Open yesterday's talk and its pull request again from search",
  "practice.find.type.quest": "Search by a word",
  "practice.find.type.title": "Search by a word you remember",
  "practice.find.type.text": "Type anything you said to an agent yesterday, here **login**.",
  "practice.find.pick.title": "Open yesterday's talk",
  "practice.find.pick.text": "A talk stays even after its agent is closed. Press ⏎.",
  "practice.find.pr.quest": "Open the PR it made",
  "practice.find.pr.title": "Open the PR it made",
  "practice.find.pr.text": "The record keeps what the talk left. Press the PR.",
  "practice.find.star.quest": "Keep one for later",
  "practice.find.star.title": "Keep what you want to see again",
  "practice.find.star.text": "Right-click the row and send it to Revisit.",
};

const ko = {
  "practice.find.title": "지난 일 찾기",
  "practice.find.summary": "어제 한 대화와 PR을 검색으로 다시 열어요",
  "practice.find.type.quest": "기억나는 말로 찾기",
  "practice.find.type.title": "기억나는 말로 찾으세요",
  "practice.find.type.text": "어제 에이전트에게 했던 말을 아무거나 쳐요. 여기서는 **login**이에요.",
  "practice.find.pick.title": "어제 대화를 여세요",
  "practice.find.pick.text": "에이전트를 닫아도 대화는 남아 있어요. ⏎로 열어요.",
  "practice.find.pr.quest": "그때 만든 PR 열기",
  "practice.find.pr.title": "그때 만든 PR도 열어요",
  "practice.find.pr.text": "기록에 그 대화가 남긴 결과가 있어요. PR을 누르세요.",
  "practice.find.star.quest": "나중에 볼 일 모으기",
  "practice.find.star.title": "다시 볼 일은 따로 모아 둬요",
  "practice.find.star.text": "줄을 우클릭해서 **다시 볼 것**으로 보내요.",
} satisfies Catalog<typeof en>;

const zhCN = {
  "practice.find.title": "找以前的工作",
  "practice.find.summary": "用搜索重新打开昨天的对话和 PR",
  "practice.find.type.quest": "用记得的词找",
  "practice.find.type.title": "用记得的词去找",
  "practice.find.type.text": "输入昨天对智能体说过的任何话，这里是 **login**。",
  "practice.find.pick.title": "打开昨天的对话",
  "practice.find.pick.text": "智能体关了，对话也还在。按 ⏎ 打开。",
  "practice.find.pr.quest": "打开当时做的 PR",
  "practice.find.pr.title": "打开它当时做的 PR",
  "practice.find.pr.text": "记录里有那次对话留下的结果。点 PR。",
  "practice.find.star.quest": "留着以后看",
  "practice.find.star.title": "把想再看的留起来",
  "practice.find.star.text": "右键点这一行，放进“稍后再看”。",
} satisfies Catalog<typeof en>;

const ja = {
  "practice.find.title": "前の仕事を探す",
  "practice.find.summary": "昨日の会話と PR を検索で開き直します",
  "practice.find.type.quest": "覚えている言葉で探す",
  "practice.find.type.title": "覚えている言葉で探します",
  "practice.find.type.text": "昨日エージェントに言った言葉なら何でも。ここでは **login** です。",
  "practice.find.pick.title": "昨日の会話を開きます",
  "practice.find.pick.text": "エージェントを閉じても会話は残ります。⏎ で開きます。",
  "practice.find.pr.quest": "そのとき作った PR を開く",
  "practice.find.pr.title": "そのとき作った PR も開きます",
  "practice.find.pr.text": "記録にその会話の結果が残っています。PR を押してください。",
  "practice.find.star.quest": "あとで見るものを集める",
  "practice.find.star.title": "もう一度見たいものを取っておきます",
  "practice.find.star.text": "行を右クリックして「あとで見る」に送ります。",
} satisfies Catalog<typeof en>;

export default { en, ko, "zh-CN": zhCN, ja } satisfies Catalogs<typeof en>;
