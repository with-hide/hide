// A draft version for the What's new gallery (`scene=whats-new&feed=draft`):
// the window and the history drawn with a version the releases file does not
// have yet, so a release's main features, its summary line and its scenes are
// reviewed before the release writes them into `web/src/releases.json`. The
// words are the draft of 1.4.0, the version after 1.3.2 (1.3.3 is skipped):
// four main features, handing work to a Hide Bot (beta), connecting an
// outside tool to a bot, the much improved phone app and connecting devices
// (a phone pairs in the phone card, so the devices card adds a server); a summary
// line; and the other changes and fixes from main since v1.3.2, each one
// plain sentence, conversation mode's among them (operator 2026-12-06: a row,
// not a card). Hide Bot is on from the start, so no line says where to turn
// it on. The connections card has no Try it (operator 2026-12-06).

export const DRAFT_ENTRY = {
  version: "1.4.0",
  date: "2026-12-06",
  summary: {
    en: "Hand work to a bot (beta) · connect tools to a bot · a much better phone app · simpler device connections",
    ko: "봇에게 일 맡기기 (베타) · 봇에 외부 도구 연결 · 크게 좋아진 폰 앱 · 쉬워진 기기 연결",
    "zh-CN": "把工作交给机器人（测试版） · 把外部工具连接到机器人 · 大幅改进的手机应用 · 更简单的设备连接",
    ja: "ボットに仕事を任せる（ベータ） · ボットへの外部ツールの接続 · 大きく良くなったスマホアプリ · 簡単になったデバイス接続",
  },
  highlights: [
    {
      drawing: "hide-bots",
      chapter: "hide-bots",
      settings: null,
      measure: "hide_desk_bot_created",
      text: {
        en: { title: "Hand your work to a bot (beta)", line: "Tell it, or set a time, and the bot does the work and remembers." },
        ko: { title: "일은 봇에게 맡겨 보세요 (베타)", line: "말로 맡기거나 시간을 정해 두면, 봇이 알아서 일하고 기억해요." },
        "zh-CN": { title: "把工作交给机器人吧（测试版）", line: "说一句或定好时间，机器人就自己去做，还会记住。" },
        ja: { title: "仕事はボットに任せましょう（ベータ）", line: "言葉で頼むか時間を決めておけば、ボットが自分で働いて覚えます。" },
      },
    },
    {
      drawing: "connections",
      chapter: null,
      settings: null,
      measure: "hide_bot_connected",
      text: {
        en: { title: "Connect an outside tool to a bot", line: "From the bot’s overview, let a tool hand it work and answer its questions." },
        ko: { title: "외부 도구를 봇에 연결해요", line: "봇 개요에서 연결하면 도구가 그 봇에게 일을 맡기고 질문에 답할 수 있어요." },
        "zh-CN": { title: "把外部工具连接到机器人", line: "在机器人概览中连接后，工具可以把工作交给该机器人并回答它的问题。" },
        ja: { title: "外部ツールをボットに接続できます", line: "ボットの概要から接続すると、そのボットに仕事を任せて質問に答えられます。" },
      },
    },
    {
      drawing: "phone",
      chapter: null,
      settings: null,
      measure: "hide_feature_used:phone_answer",
      links: [
        { label: { en: "App Store", ko: "App Store", "zh-CN": "App Store", ja: "App Store" }, url: "https://apps.apple.com/app/hide-remote-coding-agents/id6832780181" },
        { label: { en: "Google Play", ko: "Google Play", "zh-CN": "Google Play", ja: "Google Play" }, url: "https://play.google.com/store/apps/details?id=me.grab.hide.android" },
      ],
      text: {
        en: { title: "The phone app is much better", line: "The screens look new, one QR connects it, and many bugs are fixed." },
        ko: { title: "폰 앱이 대폭 개선됐어요", line: "화면을 새로 다듬었고, QR 하나로 바로 연결돼요. 버그도 많이 고쳤어요." },
        "zh-CN": { title: "手机应用大幅改进", line: "界面重新打磨，扫一个二维码就能直接连接。还修好了很多问题。" },
        ja: { title: "スマホアプリが大きく良くなりました", line: "画面を新しく整え、QR ひとつですぐつながります。不具合もたくさん直しました。" },
      },
    },
    {
      drawing: "devices",
      chapter: "connect",
      settings: null,
      measure: "hide_device_connected",
      text: {
        en: { title: "Connecting devices is easier", line: "Every device is one row, and adding one is a choice of three." },
        ko: { title: "기기 연결이 쉬워졌어요", line: "기기마다 한 줄로 보이고, 추가는 셋 중 하나만 고르면 돼요." },
        "zh-CN": { title: "连接设备更简单了", line: "每台设备一行，添加时三选一就好。" },
        ja: { title: "デバイスの接続が簡単になりました", line: "デバイスは1台ずつ1行で、追加は3つから選ぶだけです。" },
      },
    },
  ],
  changes: [
    { kind: "change", text: {
      en: "Programs on this computer can now use Hide without a connection. Your bot connections and past posts stay as they are.",
      ko: "이 컴퓨터의 프로그램은 이제 연결 없이 Hide를 쓰고, 기존 봇 연결과 지난 글은 그대로 유지돼요.",
      "zh-CN": "这台电脑上的程序现在无需连接就能使用 Hide，已有的机器人连接和过去的帖子保持不变。",
      ja: "このコンピュータのプログラムは接続なしで Hide を使えるようになり、既存のボット接続と過去の投稿はそのまま残ります。",
    } },
    { kind: "change", text: { en: "In conversation mode, what an agent did and its letters gather on one line beside its words, and a question is one sentence.", ko: "대화 모드에서 에이전트가 한 일과 편지가 말 옆 선 하나에 모이고, 질문은 한 문장으로 보여요.", "zh-CN": "在对话模式中，智能体做的事和信件汇集在话语旁的一条线上，提问只有一句话。", ja: "会話モードで、エージェントがしたことと手紙が言葉の横の1本の線にまとまり、質問は1文で表示されます。" } },
    { kind: "fix", text: { en: "A link in a conversation opens just like a link in the terminal.", ko: "대화 속 링크가 터미널 링크와 똑같이 열려요.", "zh-CN": "对话中的链接和终端里的链接打开方式一样。", ja: "会話の中のリンクがターミナルのリンクと同じように開きます。" } },
    { kind: "change", text: { en: "Search finds missions and automations from any screen.", ko: "검색이 어느 화면에서든 미션과 자동화까지 찾아요.", "zh-CN": "在任何画面都能搜索到任务和自动化。", ja: "検索がどの画面からでもミッションと自動化まで見つけます。" } },
    { kind: "change", text: { en: "Rename a mission or its steps from its map.", ko: "미션 지도에서 미션과 단계의 이름을 바꿀 수 있어요.", "zh-CN": "可以在任务地图上重命名任务和步骤。", ja: "ミッションのマップで、ミッションとステップの名前を変えられます。" } },
    { kind: "fix", text: { en: "When Hide restarts, an agent keeps its session and carries on.", ko: "Hide가 다시 켜져도 에이전트가 세션을 잃지 않고 이어서 일해요.", "zh-CN": "Hide 重新启动后，智能体也不会丢失会话，会接着工作。", ja: "Hide が再起動しても、エージェントはセッションを失わずに作業を続けます。" } },
  ],
};
