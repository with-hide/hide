// A draft version for the What's new gallery (`scene=whats-new&feed=draft`):
// the window and the history drawn with a version the releases file does not
// have yet, so a release's main features, its summary line and its scenes are
// reviewed before the release writes them into `web/src/releases.json`. The
// words are the 1.3.0 draft's; its changes and fixes are a few invented rows,
// enough to draw their count and list.

export const DRAFT_ENTRY = {
  version: "1.3.0",
  date: "2026-12-02",
  summary: {
    en: "Much more stable · connecting other computers, agent status and typing were reworked",
    ko: "안정성이 크게 좋아졌어요 · 다른 컴퓨터 연결, 에이전트 상태, 입력을 손봤어요",
    "zh-CN": "稳定性大幅提升 · 改进了其他电脑的连接、智能体状态和输入",
    ja: "安定性が大きく向上しました · ほかのコンピュータとの接続、エージェントの状態、入力を見直しました",
  },
  highlights: [
    {
      drawing: "conversation",
      chapter: "conversation",
      settings: null,
      text: {
        en: { title: "Read and answer in a conversation instead of the terminal", line: "Press the speech bubble in a pane's header (⌘J) to read the agent's words clearly, as a conversation. Tool runs fold away, and you answer right there with pictures and files attached." },
        ko: { title: "터미널 대신 대화로 읽고 답하세요", line: "패널 머리의 말풍선(⌘J)을 누르면 에이전트의 말이 대화처럼 또렷하게 보여요. 도구 실행은 접히고, 사진과 파일을 붙여 바로 답해요." },
        "zh-CN": { title: "用对话代替终端来阅读和回答", line: "点窗格标题栏的气泡（⌘J），智能体的话会像对话一样清楚地显示。工具运行会折叠起来，还能附上图片和文件直接回复。" },
        ja: { title: "ターミナルの代わりに会話で読んで答えましょう", line: "ペインの見出しの吹き出し（⌘J）を押すと、エージェントの言葉が会話のようにすっきり読めます。ツールの実行は折りたたまれ、写真やファイルを添えてそのまま返信できます。" },
      },
    },
    {
      drawing: "answer",
      chapter: null,
      settings: null,
      links: [
        { label: { en: "App Store", ko: "App Store", "zh-CN": "App Store", ja: "App Store" }, url: "https://apps.apple.com/app/hide-remote-coding-agents/id6832780181" },
        { label: { en: "Google Play", ko: "Google Play", "zh-CN": "Google Play", ja: "Google Play" }, url: "https://play.google.com/store/apps/details?id=me.grab.hide.android" },
      ],
      text: {
        en: { title: "Install the Hide app for iOS and Android", line: "Get the Hide app from the App Store or Google Play, and answer your agents' questions and send them photos even while you are away." },
        ko: { title: "iOS와 Android 전용 앱을 설치해서 쓰세요", line: "App Store와 Google Play에서 Hide 앱을 받으면, 자리를 비워도 에이전트의 질문에 답하고 사진을 보낼 수 있어요." },
        "zh-CN": { title: "安装 iOS 和 Android 专用应用", line: "从 App Store 或 Google Play 下载 Hide 应用，即使不在电脑前，也能回答智能体的提问、给它发照片。" },
        ja: { title: "iOS と Android の専用アプリを入れて使いましょう", line: "App Store と Google Play で Hide アプリを入れれば、席を外していてもエージェントの質問に答えたり写真を送ったりできます。" },
      },
    },
    {
      drawing: "connect",
      chapter: "connect",
      settings: null,
      text: {
        en: { title: "Two ways to connect another computer", line: "Over SSH, this computer's Hide borrows that device's terminals; as a server, Hide runs there too, with its missions and automations. An SSH device can switch to a server in Settings › Devices." },
        ko: { title: "다른 컴퓨터를 붙이는 방식이 두 가지가 됐어요", line: "SSH 연결은 이 컴퓨터의 Hide가 그 기기의 터미널을 빌려 쓰고, 서버 연결은 그 기기에도 Hide를 둬서 미션과 자동화까지 그 기기에서 돌려요. SSH로 쓰던 기기도 설정 › 기기에서 서버로 바꿀 수 있어요." },
        "zh-CN": { title: "连接其他电脑的方式变成了两种", line: "SSH 连接时，这台电脑的 Hide 借用那台设备的终端；服务器连接时，那台设备上也运行 Hide，任务和自动化都在那台设备上运行。原来用 SSH 的设备，也可以在 设置 › 设备 中改为服务器连接。" },
        ja: { title: "ほかのコンピュータをつなぐ方法が 2 つになりました", line: "SSH 接続ではこのコンピュータの Hide がそのデバイスのターミナルを借りて使い、サーバー接続ではそのデバイスにも Hide を置いて、ミッションや自動化までそのデバイスで動かします。SSH で使っていたデバイスも 設定 › デバイス でサーバーに切り替えられます。" },
      },
    },
  ],
  changes: [
    { kind: "change", text: { en: "A new connection to another computer is ready in seconds, not over a minute.", ko: "다른 컴퓨터에 처음 연결할 때 1분 넘게 걸리던 것이 몇 초로 줄었어요.", "zh-CN": "首次连接其他电脑从一分多钟缩短到几秒。", ja: "ほかのコンピュータへの最初の接続が、1 分以上から数秒になりました。" } },
    { kind: "change", text: { en: "Claude Code, Codex and Antigravity no longer miss their first input when they start.", ko: "Claude Code, Codex, Antigravity가 시작할 때 첫 입력을 놓치지 않아요.", "zh-CN": "Claude Code、Codex 和 Antigravity 启动时不再漏掉第一条输入。", ja: "Claude Code、Codex、Antigravity が起動時に最初の入力を取りこぼさなくなりました。" } },
    { kind: "fix", text: { en: "Keys typed into a server's pane are no longer lost.", ko: "서버 패널에 친 키가 사라지지 않아요.", "zh-CN": "在服务器窗格中输入的按键不再丢失。", ja: "サーバーのペインに打ったキーが消えなくなりました。" } },
    { kind: "fix", text: { en: "An agent that stopped rests at once instead of three seconds later.", ko: "멈춘 에이전트가 3초 뒤가 아니라 바로 쉬어요.", "zh-CN": "停下的智能体会立刻进入休息，而不是三秒后。", ja: "止まったエージェントが 3 秒後ではなくすぐに休みます。" } },
    { kind: "fix", text: { en: "A child agent's question reaches its parent.", ko: "자식 에이전트의 질문이 부모에게 가요.", "zh-CN": "子智能体的提问会传到父智能体。", ja: "子エージェントの質問が親に届きます。" } },
    { kind: "fix", text: { en: "Keys typed right after composing Korean arrive in order.", ko: "한글 조합 직후 친 키가 순서대로 들어가요.", "zh-CN": "韩文输入组合后紧接着输入的按键会按顺序到达。", ja: "ハングルの入力確定直後に打ったキーが順番どおりに入ります。" } },
  ],
};
