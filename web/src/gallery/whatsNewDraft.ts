// A draft version for the What's new gallery (`scene=whats-new&feed=draft`):
// the window and the history drawn with a version the releases file does not
// have yet, so a release's main features, its summary line and its scenes are
// reviewed before the release writes them into `web/src/releases.json`. The
// words are the draft of the version after 1.3.2, with many Hide Bots (PRD
// Hide Bot 2) and bot automations (PRD bot-automation) as its main features; its changes and fixes are a few invented
// rows, enough to draw their count and list.

export const DRAFT_ENTRY = {
  version: "1.3.3",
  date: "2026-12-03",
  summary: null,
  highlights: [
    {
      drawing: "hide-bots",
      chapter: "hide-bots",
      settings: null,
      measure: "hide_desk_bot_created",
      text: {
        en: { title: "Make as many Hide Bots as you need", line: "Press + beside Bots in the sidebar for a bot with its own room, face and agent. Its overview gathers the missions, sessions and files it started. Hide Bot is on from the start; its switch moved from Labs to Settings › Bots." },
        ko: { title: "Hide Bot을 필요한 만큼 만들어 쓰세요", line: "사이드바 봇 옆의 +로 방, 얼굴, 에이전트가 따로 있는 봇을 만들어요. 방마다 글이 따로 쌓이고, 개요에 그 봇이 띄운 미션, 세션, 파일이 모여요. Hide Bot은 처음부터 켜져 있고, 스위치는 실험실에서 설정 › 봇으로 옮겼어요." },
        "zh-CN": { title: "按需创建多个 Hide Bot", line: "点侧边栏机器人旁的 +，创建一个有独立房间、头像和智能体的机器人。每个房间的帖子各自保存，概览会汇集这个机器人启动的任务、会话和文件。Hide Bot 默认开启，开关已从实验室移到 设置 › 机器人。" },
        ja: { title: "Hide Bot を必要なだけ作れます", line: "サイドバーのボットの横の + から、部屋、顔、エージェントが別々のボットを作れます。部屋ごとに投稿がたまり、概要にそのボットが始めたミッション、セッション、ファイルが集まります。Hide Bot は最初からオンで、スイッチはラボから 設定 › ボット に移りました。" },
      },
    },
    {
      drawing: "bot-automation",
      chapter: "automation",
      settings: null,
      measure: "hide_automation_created",
      text: {
        en: { title: "Let an automation post to a bot", line: "Pick Bot under Runs, and at its time the task goes up as a new post in that bot's room, where the bot answers it. A bot can make one when you ask. Hide Bot is on from the start; its switch moved from Labs to Settings › Bots." },
        ko: { title: "자동화가 봇 방에 글을 올려요", line: "자동화 폼의 실행할 것에서 봇을 고르면, 정한 시간에 할 일이 그 봇 방에 새 글로 올라가고 봇이 거기서 답해요. 봇에게 부탁해서 만들 수도 있어요. Hide Bot은 처음부터 켜져 있고, 스위치는 실험실에서 설정 › 봇으로 옮겼어요." },
        "zh-CN": { title: "让自动化给机器人发帖", line: "在自动化表单的“运行”中选择“机器人”，到了设定时间，任务会作为新帖子发到该机器人的房间，由机器人在那里回答。也可以请机器人帮你创建。Hide Bot 默认开启，开关已从实验室移到 设置 › 机器人。" },
        ja: { title: "自動化がボットの部屋に投稿します", line: "自動化のフォームの「実行するもの」で「ボット」を選ぶと、決めた時間にタスクがそのボットの部屋に新しい投稿として書かれ、ボットがそこで答えます。ボットに頼んで作ってもらうこともできます。Hide Bot は最初からオンで、スイッチはラボから 設定 › ボット に移りました。" },
      },
    },
  ],
  changes: [
    { kind: "change", text: { en: "A thread's session tabs slide sideways instead of folding away.", ko: "스레드의 세션 탭이 접히지 않고 옆으로 밀려요.", "zh-CN": "讨论串的会话标签页会横向滑动，而不是折叠起来。", ja: "スレッドのセッションタブが折りたたまれず、横にスライドします。" } },
    { kind: "fix", text: { en: "A session chip in a thread opens a quick look that goes back to the thread.", ko: "스레드 속 세션 칩이 스레드로 돌아올 수 있는 잠깐 보기로 열려요.", "zh-CN": "讨论串中的会话标签会以快速查看打开，可以返回讨论串。", ja: "スレッド内のセッションチップが、スレッドに戻れるクイックビューで開きます。" } },
  ],
};
