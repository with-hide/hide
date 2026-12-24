import type { Catalog, Catalogs } from "../../schema";

// Flow 6's words (`practice/chapters/focus.ts`).
const en = {
  "practice.focus.title": "See an agent beside its work",
  "practice.focus.summary": "When an agent makes something, keep its terminal beside the result and watch it change as the agent works",
  "practice.focus.enter.quest": "Turn on focus mode",
  "practice.focus.enter.title": "Turn on focus mode",
  "practice.focus.enter.text": "The ◧ icon shows on an agent's pane head once it opens something. Press it, or press ⌘. in the agent.",
  "practice.focus.band.title": "This band shows the mode",
  "practice.focus.band.text": "It stays up while you are in focus mode. The page the agent opened comes up beside it by itself.",
  "practice.focus.live.title": "The page changes as it works",
  "practice.focus.live.text": "As the agent edits, the page beside it changes right away, so you watch it while it works.",
  "practice.focus.fold.quest": "Hide the side screen",
  "practice.focus.fold.title": "Hide the side screen",
  "practice.focus.fold.text": "The ✕ at the top right or ⌘E hides it, and the terminal takes the width. Press ⌘E again to bring it back.",
  "practice.focus.leave.quest": "Leave focus mode",
  "practice.focus.leave.title": "Leave focus mode",
  "practice.focus.leave.text": "Both agents are side by side again.",
};

const ko = {
  "practice.focus.title": "에이전트와 결과물 나란히 보기",
  "practice.focus.summary": "에이전트가 무언가 만들 때, 터미널과 결과물을 나란히 놓고 고치는 대로 바뀌는 걸 봐요",
  "practice.focus.enter.quest": "집중 모드 켜기",
  "practice.focus.enter.title": "집중 모드 켜기",
  "practice.focus.enter.text": "에이전트가 무언가 열면 칸 위쪽에 ◧ 아이콘이 생겨요. 그 아이콘을 누르거나, 에이전트에서 ⌘.를 눌러요.",
  "practice.focus.band.title": "이 띠가 집중 모드예요",
  "practice.focus.band.text": "집중 모드인 동안 이 띠가 떠 있어요. 에이전트가 연 페이지는 옆에 저절로 떠요.",
  "practice.focus.live.title": "고치는 대로 바뀌어요",
  "practice.focus.live.text": "에이전트가 고치는 대로 옆 페이지가 바로 바뀌어서, 작업하는 모습을 지켜볼 수 있어요.",
  "practice.focus.fold.quest": "옆 화면 숨기기",
  "practice.focus.fold.title": "옆 화면 숨기기",
  "practice.focus.fold.text": "옆 화면은 오른쪽 위 ✕나 ⌘E로 숨길 수 있어요. ⌘E를 다시 누르면 돌아와요.",
  "practice.focus.leave.quest": "집중 모드 나가기",
  "practice.focus.leave.title": "집중 모드 나가기",
  "practice.focus.leave.text": "두 에이전트가 다시 나란히 보여요.",
} satisfies Catalog<typeof en>;

const zhCN = {
  "practice.focus.title": "并排看智能体和它的成果",
  "practice.focus.summary": "智能体做东西时，把终端和成果并排放着，看成果随修改而变化",
  "practice.focus.enter.quest": "开启专注模式",
  "practice.focus.enter.title": "开启专注模式",
  "practice.focus.enter.text": "智能体打开了内容后，窗格顶部会出现 ◧ 图标。按这个图标，或在智能体里按 ⌘.。",
  "practice.focus.band.title": "这条横栏表示专注模式",
  "practice.focus.band.text": "专注模式期间它一直在。智能体打开的页面会自动显示在旁边。",
  "practice.focus.live.title": "页面随修改而变化",
  "practice.focus.live.text": "智能体一边修改，旁边的页面就立刻跟着变，你可以边做边看。",
  "practice.focus.fold.quest": "隐藏侧屏",
  "practice.focus.fold.title": "隐藏侧屏",
  "practice.focus.fold.text": "按右上角的 ✕ 或 ⌘E 隐藏侧屏，终端会占满宽度。再按 ⌘E 就回来了。",
  "practice.focus.leave.quest": "退出专注模式",
  "practice.focus.leave.title": "退出专注模式",
  "practice.focus.leave.text": "两个智能体又并排显示了。",
} satisfies Catalog<typeof en>;

const ja = {
  "practice.focus.title": "エージェントと成果物を並べて見る",
  "practice.focus.summary": "エージェントが何かを作るとき、ターミナルと成果物を並べて、直すそばから変わるのを見ます",
  "practice.focus.enter.quest": "集中モードをオンにする",
  "practice.focus.enter.title": "集中モードをオンにする",
  "practice.focus.enter.text": "エージェントが何かを開くと、ペインの上に ◧ アイコンが出ます。それを押すか、エージェントで ⌘. を押します。",
  "practice.focus.band.title": "この帯が集中モードの印です",
  "practice.focus.band.text": "集中モードの間はこの帯が出ています。エージェントが開いたページは横に自動で表示されます。",
  "practice.focus.live.title": "直すそばからページが変わります",
  "practice.focus.live.text": "エージェントが直すそばから横のページがすぐ変わるので、作業の様子を見ていられます。",
  "practice.focus.fold.quest": "横の画面を隠す",
  "practice.focus.fold.title": "横の画面を隠す",
  "practice.focus.fold.text": "右上の ✕ か ⌘E で隠すと、ターミナルが幅いっぱいになります。もう一度 ⌘E で戻ります。",
  "practice.focus.leave.quest": "集中モードを終える",
  "practice.focus.leave.title": "集中モードを終える",
  "practice.focus.leave.text": "二つのエージェントがまた並んで見えます。",
} satisfies Catalog<typeof en>;

export default { en, ko, "zh-CN": zhCN, ja } satisfies Catalogs<typeof en>;
