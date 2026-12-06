// A draft version for the What's new gallery (`scene=whats-new&feed=draft`):
// the window and the history drawn with a version the releases file does not
// have yet, so a release's main features, its summary line and its scenes are
// reviewed before the release writes them into `web/src/releases.json`. The
// words are the draft of 1.4.0, the version after 1.3.2 (1.3.3 is skipped):
// handing work to a Hide Bot (beta) and the new phone app as its main
// features, a summary line, and its changes and fixes from main since v1.3.2,
// conversation mode first, each one plain sentence. Hide Bot's line does not
// say where it is turned on yet; that is written once mission-133 moves it to
// Settings › Bots.

export const DRAFT_ENTRY = {
  version: "1.4.0",
  date: "2026-12-06",
  summary: {
    en: "Hand work to a bot (beta) · a new phone app · easier-to-read conversations",
    ko: "봇에게 일 맡기기 (베타) · 새로워진 폰 앱 · 더 읽기 쉬운 대화",
    "zh-CN": "把工作交给机器人（测试版） · 焕然一新的手机应用 · 更易读的对话",
    ja: "ボットに仕事を任せる（ベータ） · 新しいスマホアプリ · 読みやすくなった会話",
  },
  highlights: [
    {
      drawing: "hide-bots",
      chapter: "hide-bots",
      settings: null,
      measure: "hide_desk_bot_created",
      text: {
        en: { title: "Hand your work to a bot (beta)", line: "Say what you need, and the bot starts sessions and missions with the right agent and sees them through. Each bot has its own memory, so it remembers what it learned whichever agent runs it." },
        ko: { title: "일은 봇에게 맡겨 보세요 (베타)", line: "말로 맡기면 봇이 알맞은 에이전트로 세션과 미션을 띄우고 끝까지 챙겨요. 봇마다 기억이 따로 있어서, 어떤 에이전트로 돌려도 전에 배운 것을 기억해요." },
        "zh-CN": { title: "把工作交给机器人吧（测试版）", line: "用一句话交代，机器人就会用合适的智能体启动会话和任务，并跟进到底。每个机器人都有自己的记忆，无论用哪个智能体运行，都记得之前学到的东西。" },
        ja: { title: "仕事はボットに任せましょう（ベータ）", line: "言葉で頼めば、ボットが合ったエージェントでセッションとミッションを立ち上げ、最後まで見届けます。ボットごとに記憶があるので、どのエージェントで動かしても前に学んだことを覚えています。" },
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
        en: { title: "The phone app is new", line: "The home screen, the bottom tabs and the conversation now look like the desktop." },
        ko: { title: "폰 앱이 새로워졌어요", line: "첫 화면, 아래 탭, 대화 모양이 데스크톱처럼 바뀌었어요." },
        "zh-CN": { title: "手机应用焕然一新", line: "首页、底部标签和对话的样子都和桌面端一样了。" },
        ja: { title: "スマホアプリが新しくなりました", line: "最初の画面、下のタブ、会話の見た目がデスクトップと同じになりました。" },
      },
    },
    // The third main feature, external connections, is added after mission-133 merges.
  ],
  changes: [
    { kind: "change", text: { en: "What an agent did gathers on one thin line beside the conversation, easy to see at a glance.", ko: "에이전트가 한 일이 대화 옆 가는 선 하나에 모여 한눈에 보여요.", "zh-CN": "智能体做的事会汇集在对话旁的一条细线上，一目了然。", ja: "エージェントがしたことが会話の横の細い線にまとまり、ひと目で分かります。" } },
    { kind: "change", text: { en: "Letters sent and received appear on that line with the other session's name.", ko: "주고받은 편지도 그 선 위에 상대 이름과 함께 보여요.", "zh-CN": "收发的信件也会和对方的名字一起显示在这条线上。", ja: "やり取りした手紙も、相手の名前と一緒にその線の上に表示されます。" } },
    { kind: "change", text: { en: "Where an agent summarized its conversation, and a turn you stopped, are marked in grey.", ko: "대화를 요약한 자리와 도중에 멈춘 차례가 회색으로 표시돼요.", "zh-CN": "对话被总结的位置和中途停下的回合会以灰色标出。", ja: "会話を要約した場所と、途中で止めた番が灰色で示されます。" } },
    { kind: "change", text: { en: "An agent's question reads as one sentence that makes sense on its own, on every screen.", ko: "에이전트의 질문이 어느 화면에서든 따로 읽어도 이해되는 한 문장으로 보여요.", "zh-CN": "智能体的提问在每个画面都是一句单独读也能看懂的话。", ja: "エージェントの質問は、どの画面でもそれだけで分かる1文で表示されます。" } },
    { kind: "fix", text: { en: "A link in a conversation opens just like a link in the terminal.", ko: "대화 속 링크가 터미널 링크와 똑같이 열려요.", "zh-CN": "对话中的链接和终端里的链接打开方式一样。", ja: "会話の中のリンクがターミナルのリンクと同じように開きます。" } },
    { kind: "change", text: { en: "Every device is one row in the device list, and adding a device is simpler.", ko: "기기 목록이 기기마다 한 줄로 정리되고, 기기 추가가 더 쉬워졌어요.", "zh-CN": "设备列表中每台设备一行，添加设备也更简单了。", ja: "デバイス一覧がデバイスごとに1行にまとまり、デバイスの追加も簡単になりました。" } },
    { kind: "change", text: { en: "Usage counts every device you connect, not only this computer.", ko: "사용량에 연결한 모든 기기의 사용량이 함께 잡혀요.", "zh-CN": "用量会把你连接的所有设备都算进去。", ja: "使用量に、接続したすべてのデバイスの分も含まれます。" } },
    { kind: "change", text: { en: "Search finds missions and automations from any screen.", ko: "검색이 어느 화면에서든 미션과 자동화까지 찾아요.", "zh-CN": "在任何画面都能搜索到任务和自动化。", ja: "検索がどの画面からでもミッションと自動化まで見つけます。" } },
    { kind: "change", text: { en: "Rename a mission or its steps from its map.", ko: "미션 지도에서 미션과 단계의 이름을 바꿀 수 있어요.", "zh-CN": "可以在任务地图上重命名任务和步骤。", ja: "ミッションのマップで、ミッションとステップの名前を変えられます。" } },
    { kind: "fix", text: { en: "When Hide restarts, an agent keeps its session and carries on.", ko: "Hide가 다시 켜져도 에이전트가 세션을 잃지 않고 이어서 일해요.", "zh-CN": "Hide 重新启动后，智能体也不会丢失会话，会接着工作。", ja: "Hide が再起動しても、エージェントはセッションを失わずに作業を続けます。" } },
  ],
};
