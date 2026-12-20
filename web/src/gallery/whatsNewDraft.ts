// Gallery preview for the next release. The patch number only places the
// draft ahead of published entries. The release supplies its version and date.
import releases from "../releases.json";

const latest = releases.versions[0]!.version;
export const DRAFT_ENTRY = {
  version: latest.replace(/\d+$/, (patch) => String(Number(patch) + 1)),
  date: "2026-12-14",
  highlights: [
    {
      drawing: "bot-automation",
      chapter: "automation",
      settings: null,
      measure: "hide_automation_created",
      text: {
        en: { title: "Hand everyday jobs to Hide", line: "Say it in words: Hide watches what you asked for and tells you when it happens, or calls you at the time you named." },
        ko: { title: "Hide에게 할 일을 맡겨요", line: "말로 부탁하면 Hide가 지켜보다가 조건이 맞으면 알려 주고, 정한 시간에 불러 줘요." },
        "zh-CN": { title: "把日常小事交给 Hide", line: "用一句话吩咐，Hide 会帮你盯着，条件满足时告诉你，到了约定的时间叫你。" },
        ja: { title: "日々の用事を Hide に任せられます", line: "言葉で頼むと、Hide が見張って条件を満たしたら知らせ、決めた時間に呼んでくれます。" },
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
      drawing: "voice",
      chapter: null,
      settings: null,
      measure: "hide_feature_used:voice",
      text: {
        en: { title: "Talk to a bot", line: "Speak into a bot’s box and your words turn into text on this computer. Talk mode sends when you pause and reads the answer aloud." },
        ko: { title: "봇에게 말로 해요", line: "봇 입력창에 말하면 이 컴퓨터에서 글자로 바뀌어요. 대화모드는 말을 멈추면 보내고 답을 읽어 줘요." },
        "zh-CN": { title: "直接对机器人说话", line: "对着机器人的输入框说话，文字会在这台电脑上转写出来。对话模式在你停顿时发送，并朗读回答。" },
        ja: { title: "ボットに話しかけられます", line: "ボットの入力欄に話すと、このコンピュータで文字になります。会話モードは話し終えると送り、答えを読み上げます。" },
      },
    },
    {
      drawing: "hide-peek",
      chapter: null,
      settings: "labs",
      measure: "hide_feature_used:hide_peek",
      text: {
        en: { title: "Hide & Peek (Labs)", line: "Call Hide from any app with a shortcut, pick the app you mean or drag over an area, and ask." },
        ko: { title: "Hide & Peek (실험실)", line: "어디서든 단축키로 Hide를 부르고, 다루고 싶은 앱을 선택하거나 드래그로 편하게 구역을 설정해 물어보세요." },
        "zh-CN": { title: "Hide & Peek（实验室）", line: "在任何应用中用快捷键呼出 Hide，选中想问的应用或拖动框选区域，然后提问。" },
        ja: { title: "Hide & Peek（ラボ）", line: "どのアプリからでもショートカットで Hide を呼び、聞きたいアプリを選ぶか範囲をドラッグして質問できます。" },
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
  ],
};
