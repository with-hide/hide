// A draft version for the What's new gallery (`scene=whats-new&feed=draft`):
// the window and the history drawn with a version the releases file does not
// have yet, so a release's main features, its summary line and its scenes are
// reviewed before the release writes them into `web/src/releases.json`. The
// words are the draft of the version after 1.3.2, with many Hide Bots (PRD
// Hide Bot 2) as its main feature; its changes and fixes are a few invented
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
        en: { title: "Make as many Hide Bots as you need", line: "Press + beside Bots in the sidebar to make a bot with its own room, face and agent. Each room keeps its own posts, and its overview gathers the missions, sessions and files that bot started. Turn Hide Bot on in Settings › Labs." },
        ko: { title: "Hide Bot을 필요한 만큼 만들어 쓰세요", line: "사이드바 봇 옆의 +로 방, 얼굴, 에이전트가 따로 있는 봇을 만들어요. 방마다 글이 따로 쌓이고, 개요에 그 봇이 띄운 미션, 세션, 파일이 모여요. 설정 › Labs에서 Hide Bot을 켜세요." },
        "zh-CN": { title: "按需创建多个 Hide Bot", line: "点侧边栏机器人旁的 +，创建一个有独立房间、头像和智能体的机器人。每个房间的帖子各自保存，概览会汇集这个机器人启动的任务、会话和文件。请在 设置 › Labs 中打开 Hide Bot。" },
        ja: { title: "Hide Bot を必要なだけ作れます", line: "サイドバーのボットの横の + から、部屋、顔、エージェントが別々のボットを作れます。部屋ごとに投稿がたまり、概要にそのボットが始めたミッション、セッション、ファイルが集まります。設定 › Labs で Hide Bot をオンにしてください。" },
      },
    },
  ],
  changes: [
    { kind: "change", text: { en: "A thread's session tabs slide sideways instead of folding away.", ko: "스레드의 세션 탭이 접히지 않고 옆으로 밀려요.", "zh-CN": "讨论串的会话标签页会横向滑动，而不是折叠起来。", ja: "スレッドのセッションタブが折りたたまれず、横にスライドします。" } },
    { kind: "fix", text: { en: "A session chip in a thread opens a quick look that goes back to the thread.", ko: "스레드 속 세션 칩이 스레드로 돌아올 수 있는 잠깐 보기로 열려요.", "zh-CN": "讨论串中的会话标签会以快速查看打开，可以返回讨论串。", ja: "スレッド内のセッションチップが、スレッドに戻れるクイックビューで開きます。" } },
  ],
};
