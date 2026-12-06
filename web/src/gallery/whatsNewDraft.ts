// A draft version for the What's new gallery (`scene=whats-new&feed=draft`):
// the window and the history drawn with a version the releases file does not
// have yet, so a release's main features, its summary line and its scenes are
// reviewed before the release writes them into `web/src/releases.json`. The
// words are the draft of 1.4.0, the version after 1.3.2 (1.3.3 is skipped):
// Hide Bot (beta) and the improved phone app as its main features, and its
// changes and fixes from main since v1.3.2, conversation mode first. Hide Bot's
// line does not say where it is turned on yet; that is written once
// mission-133 moves it to Settings › Bots.

export const DRAFT_ENTRY = {
  version: "1.4.0",
  date: "2026-12-06",
  summary: null,
  highlights: [
    {
      drawing: "hide-bots",
      chapter: "hide-bots",
      settings: null,
      measure: "hide_desk_bot_created",
      text: {
        en: { title: "Hide Bot (beta): make as many bots as you need", line: "Each bot has its own room, face and agent. Its overview shows what it did in the last seven days, and an automation can post to its room at a set time for the bot to answer." },
        ko: { title: "Hide Bot (베타): 봇을 필요한 만큼 만들어 쓰세요", line: "봇마다 방, 얼굴, 에이전트가 따로 있어요. 개요에서 최근 7일 동안 한 일을 보고, 자동화가 정한 시간에 봇 방에 글을 올리면 봇이 거기서 답해요." },
        "zh-CN": { title: "Hide Bot（测试版）：按需创建多个机器人", line: "每个机器人都有自己的房间、头像和智能体。概览会显示它最近 7 天做了什么，自动化还能在设定时间给机器人的房间发帖，由机器人在那里回答。" },
        ja: { title: "Hide Bot（ベータ）：ボットを必要なだけ作れます", line: "ボットごとに部屋、顔、エージェントが別々にあります。概要で最近 7 日間にしたことがわかり、自動化が決めた時間にボットの部屋へ投稿すると、ボットがそこで答えます。" },
      },
    },
    {
      drawing: "answer",
      chapter: null,
      settings: null,
      measure: "hide_feature_used:phone_answer",
      links: [
        { label: { en: "App Store", ko: "App Store", "zh-CN": "App Store", ja: "App Store" }, url: "https://apps.apple.com/app/hide-remote-coding-agents/id6832780181" },
        { label: { en: "Google Play", ko: "Google Play", "zh-CN": "Google Play", ja: "Google Play" }, url: "https://play.google.com/store/apps/details?id=me.grab.hide.android" },
      ],
      text: {
        en: { title: "The phone app now looks like the desktop", line: "It opens on every computer's notifications, with Notifications, Bots, Agents, Missions and PRs as its tabs. Rows and conversations look as they do on the desktop, and one QR pairs a phone." },
        ko: { title: "폰 앱이 데스크톱과 같아졌어요", line: "앱을 열면 모든 컴퓨터의 알림이 한 번에 보이고, 아래 탭은 알림 · 봇 · 에이전트 · 미션 · PR이에요. 목록과 대화가 데스크톱과 똑같이 보이고, QR 하나로 폰을 연결해요." },
        "zh-CN": { title: "手机应用和桌面端一样了", line: "打开应用就能看到所有电脑的通知，底部标签是 通知 · 机器人 · 智能体 · 任务 · PR。列表和对话与桌面端看起来一样，扫一个二维码就能连接手机。" },
        ja: { title: "スマホアプリがデスクトップと同じになりました", line: "アプリを開くとすべてのコンピュータの通知がまとめて見え、下のタブは 通知 · ボット · エージェント · ミッション · PR です。一覧と会話はデスクトップと同じ見た目になり、QR ひとつでスマホを接続できます。" },
      },
    },
    // The third main feature, external connections, is added after mission-133 merges.
  ],
  changes: [
    { kind: "change", text: { en: "In a conversation, an agent's steps (thoughts, commands, new sessions) stand on one thin line beside its words, so you see at a glance what it did and where its answer starts.", ko: "대화에서 에이전트가 한 일(생각, 명령 실행, 새 세션)이 말 옆의 가는 선 하나에 모여, 무엇을 했고 답이 어디서 시작하는지 한눈에 보여요.", "zh-CN": "在对话中，智能体做的事（思考、运行命令、新会话）会排在它的话旁边的一条细线上，一眼就能看出它做了什么、回答从哪里开始。", ja: "会話では、エージェントがしたこと（考え、コマンドの実行、新しいセッション）が言葉の横の細い線ひとつにまとまり、何をしたか、答えがどこから始まるかがひと目でわかります。" } },
    { kind: "change", text: { en: "Letters sent and received sit on that line too, with the other session's name in bright text, and a reply says who it went to.", ko: "주고받은 편지도 그 선 위에 보이고, 상대 세션 이름이 또렷하게 보이며 답장은 누구에게 갔는지 알려 줘요.", "zh-CN": "收发的信件也显示在这条线上，对方会话的名字会醒目显示，回信会标明发给了谁。", ja: "やり取りした手紙もその線の上に並び、相手のセッションの名前がはっきり見え、返信は誰に送ったかを示します。" } },
    { kind: "change", text: { en: "A grey divider marks where an agent summarized its conversation, and a turn you stopped shows as a grey step instead of a red end.", ko: "에이전트가 대화를 요약한 자리에 회색 구분선이 생기고, 도중에 멈춘 차례는 빨간 종료 대신 회색 단계로 보여요.", "zh-CN": "智能体总结对话的位置会出现一条灰色分隔线，中途停下的回合会显示为灰色步骤，而不是红色的结束。", ja: "エージェントが会話を要約した場所に灰色の区切り線が入り、途中で止めた番は赤い終了ではなく灰色のステップとして表示されます。" } },
    { kind: "change", text: { en: "An agent's question is said in one sentence that makes sense on its own, the same on every screen.", ko: "에이전트의 질문을 따로 읽어도 이해되는 한 문장으로, 모든 화면에서 똑같이 보여 줘요.", "zh-CN": "智能体的提问会用一句单独读也能看懂的话来表达，在每个画面中都一样。", ja: "エージェントの質問は、それだけで読んでもわかる1文で、どの画面でも同じように表示されます。" } },
    { kind: "fix", text: { en: "A link in a conversation opens the way a terminal's link does: a click opens it in Hide and ⌘-click in the system's app, and a setting can swap the two for web links.", ko: "대화 속 링크도 터미널 링크처럼 열려요. 클릭하면 Hide 안에서, ⌘-클릭하면 컴퓨터의 기본 앱에서 열리고, 웹 링크는 설정에서 둘을 바꿀 수 있어요.", "zh-CN": "对话中的链接和终端里的链接打开方式一样：点击会在 Hide 中打开，⌘-点击会用系统的应用打开；网页链接可以在设置中对调这两种方式。", ja: "会話の中のリンクもターミナルのリンクと同じように開きます。クリックで Hide の中に、⌘-クリックでコンピュータの既定のアプリで開き、Web リンクは設定で2つを入れ替えられます。" } },
    { kind: "change", text: { en: "Settings › Devices shows every device as one row with one line and one button, and Add device starts from three choices: Phone, SSH server or Computer with Hide.", ko: "설정 › 기기에서 모든 기기가 한 줄과 버튼 하나로 보이고, 기기 추가는 폰 · SSH 서버 · Hide가 있는 컴퓨터 세 가지 중에서 골라요.", "zh-CN": "在 设置 › 设备 中，每台设备都显示为一行，附一句说明和一个按钮；“添加设备”从三种选择开始：手机、SSH 服务器、装有 Hide 的电脑。", ja: "設定 › デバイス では、すべてのデバイスが1行と1つのボタンで表示され、デバイスの追加は スマホ · SSH サーバー · Hide のあるコンピューター の3つから選びます。" } },
    { kind: "change", text: { en: "Usage counts every device and paired computer you connect, not only this one.", ko: "사용량에 이 컴퓨터뿐 아니라 연결한 모든 기기와 컴퓨터의 사용량이 함께 잡혀요.", "zh-CN": "用量统计不只包括这台电脑，也包括你连接的所有设备和电脑。", ja: "使用量に、このコンピュータだけでなく接続したすべてのデバイスとコンピュータの分も含まれます。" } },
    { kind: "change", text: { en: "Search (⌘K) finds missions and automations from every screen, and shows four results of each kind with the rest one press away.", ko: "검색(⌘K)이 어느 화면에서든 미션과 자동화를 찾고, 종류마다 네 개씩 보여 준 뒤 나머지는 한 번 눌러 펼쳐요.", "zh-CN": "搜索（⌘K）在任何画面都能找到任务和自动化，每类先显示四条，其余的按一下即可展开。", ja: "検索（⌘K）がどの画面からでもミッションと自動化を見つけ、種類ごとに4件ずつ表示し、残りはひと押しで開けます。" } },
    { kind: "change", text: { en: "Rename a mission or one of its steps from the ⋯ menu on its map.", ko: "미션 지도의 ⋯ 메뉴에서 미션이나 그 단계의 이름을 바꿀 수 있어요.", "zh-CN": "可以在任务地图的 ⋯ 菜单中重命名任务或其中的步骤。", ja: "ミッションのマップの ⋯ メニューから、ミッションやそのステップの名前を変えられます。" } },
    { kind: "fix", text: { en: "An agent in a pane keeps its session when Hide restarts right after it started, so it carries on with its work.", ko: "에이전트가 시작하자마자 Hide가 다시 켜져도 패널의 에이전트가 세션을 잃지 않고 하던 일을 이어 가요.", "zh-CN": "智能体刚启动时 Hide 就重新启动，窗格中的智能体也不会丢失会话，可以继续手头的工作。", ja: "エージェントが始まった直後に Hide が再起動しても、ペインのエージェントはセッションを失わず、作業を続けられます。" } },
  ],
};
