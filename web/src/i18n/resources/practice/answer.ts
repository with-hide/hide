import type { Catalog, Catalogs } from "../../schema";

// Flow 8's words (`practice/chapters/answer.ts`).
const en = {
  "practice.answer.title": "From your phone",
  "practice.answer.summary": "Answer an agent's question from your phone while you are away",
  "practice.answer.row.title": "An agent asks while you are away",
  "practice.answer.row.text": "**Review fixes** asks which way to go. It waits in Needs You, and the same question is on your phone.",
  "practice.answer.pick.quest": "Pick a choice",
  "practice.answer.pick.title": "A press only marks it",
  "practice.answer.pick.text": "Press **Split into two PRs**. Nothing is sent yet, so a slip costs nothing.",
  "practice.answer.answer.quest": "Send it with Answer",
  "practice.answer.answer.title": "Send your choice",
  "practice.answer.answer.text": "Press **Answer**. Your computer picks that choice on the agent's own screen, with the keys its screen takes.",
  "practice.answer.keys.title": "The agent's screen moves by itself",
  "practice.answer.keys.text": "↓ to the second row, then Enter: the same keys you would press. Wait a moment.",
  "practice.answer.end.title": "Work from anywhere",
  "practice.answer.end.text": "Pair your phone in **Settings › Devices › + Add device › Phone**. You can send photos and files with a reply too.",
};

const ko = {
  "practice.answer.title": "폰에서 하기",
  "practice.answer.summary": "자리를 비워도 폰에서 에이전트의 질문에 답해요",
  "practice.answer.row.title": "자리를 비운 사이 에이전트가 물어요",
  "practice.answer.row.text": "**Review fixes**가 어느 쪽으로 할지 물어요. 내 차례에 뜨고, 같은 질문이 폰에도 와 있어요.",
  "practice.answer.pick.quest": "선택지 고르기",
  "practice.answer.pick.title": "누르면 표시만 돼요",
  "practice.answer.pick.text": "**Split into two PRs**를 눌러요. 아직 보내지 않으니 잘못 눌러도 괜찮아요.",
  "practice.answer.answer.quest": "답하기로 보내기",
  "practice.answer.answer.title": "고른 답 보내기",
  "practice.answer.answer.text": "**답하기**를 눌러요. 컴퓨터가 에이전트 화면에서 그 선택지를 그 화면의 키로 골라요.",
  "practice.answer.keys.title": "에이전트 화면이 알아서 움직여요",
  "practice.answer.keys.text": "↓로 두 번째 줄, 그다음 Enter. 직접 누를 때와 같은 키예요. 잠깐 기다려요.",
  "practice.answer.end.title": "어디서든 이어서 해요",
  "practice.answer.end.text": "**설정 › 기기 › + 기기 추가 › 폰**에서 연결해요. 답할 때 사진과 파일도 보낼 수 있어요.",
} satisfies Catalog<typeof en>;

const zhCN = {
  "practice.answer.title": "在手机上操作",
  "practice.answer.summary": "离开电脑时，也能在手机上回答智能体的提问",
  "practice.answer.row.title": "你不在时智能体提问了",
  "practice.answer.row.text": "**Review fixes** 在问要怎么做。它在“轮到你”里等着，同一个问题也到了你的手机上。",
  "practice.answer.pick.quest": "选一个选项",
  "practice.answer.pick.title": "点一下只是标记",
  "practice.answer.pick.text": "点 **Split into two PRs**。还没有发送，点错也没关系。",
  "practice.answer.answer.quest": "用“回答”发送",
  "practice.answer.answer.title": "发送你的选择",
  "practice.answer.answer.text": "点 **回答**。电脑会在智能体自己的屏幕上，用它的按键选中这个选项。",
  "practice.answer.keys.title": "智能体的屏幕自己动了",
  "practice.answer.keys.text": "↓ 到第二行，再按 Enter，和你亲手按的键一样。稍等一下。",
  "practice.answer.end.title": "随时随地接着做",
  "practice.answer.end.text": "在 **设置 › 设备 › + 添加设备 › 手机** 连接手机。回复时也可以附上照片和文件。",
} satisfies Catalog<typeof en>;

const ja = {
  "practice.answer.title": "スマホから使う",
  "practice.answer.summary": "席を外していても、スマホからエージェントの質問に答えます",
  "practice.answer.row.title": "席を外している間にエージェントが尋ねます",
  "practice.answer.row.text": "**Review fixes** がどちらで進めるか尋ねています。「自分の番」に出て、同じ質問がスマホにも届いています。",
  "practice.answer.pick.quest": "選択肢を選ぶ",
  "practice.answer.pick.title": "押しても印が付くだけです",
  "practice.answer.pick.text": "**Split into two PRs** を押します。まだ送らないので、押し間違えても大丈夫です。",
  "practice.answer.answer.quest": "「回答」で送る",
  "practice.answer.answer.title": "選んだ答えを送る",
  "practice.answer.answer.text": "**回答** を押します。コンピュータがエージェント自身の画面で、その画面のキーを使ってその選択肢を選びます。",
  "practice.answer.keys.title": "エージェントの画面がひとりでに動きます",
  "practice.answer.keys.text": "↓ で 2 行目へ、続けて Enter。自分で押すのと同じキーです。少し待ちます。",
  "practice.answer.end.title": "どこからでも続けられます",
  "practice.answer.end.text": "**設定 › デバイス › + デバイスを追加 › スマートフォン** でつなぎます。返信に写真やファイルも付けられます。",
} satisfies Catalog<typeof en>;

export default { en, ko, "zh-CN": zhCN, ja } satisfies Catalogs<typeof en>;
