import type { Catalog, Catalogs } from "../../schema";

// Flow 10's words (`practice/chapters/attachments.ts`).
const en = {
  "practice.attachments.title": "Send files from your phone",
  "practice.attachments.summary": "Attach a photo and a log on your phone, and the agent reads them on your computer",
  "practice.attachments.phone.title": "An agent reported while you were away",
  "practice.attachments.phone.text": "**Memory use** measured the smaller buffer. You have yesterday's screenshot and today's log on your phone.",
  "practice.attachments.attach.quest": "Attach files with +",
  "practice.attachments.attach.title": "Pick photos and files",
  "practice.attachments.attach.text": "Press **+** at the start of the reply field. Here it picks a screenshot, a log and a large trace for you.",
  "practice.attachments.files.title": "Each file waits on the bar",
  "practice.attachments.files.text": "A photo shows its thumbnail and a file its name and size; × takes one off. A file over 10 MB is left out with one line. Wait for the log to finish.",
  "practice.attachments.send.quest": "Send the words and files",
  "practice.attachments.send.title": "One message",
  "practice.attachments.send.text": "Press send. Your words and both files go as one message, the files under your words.",
  "practice.attachments.typed.title": "The agent gets the files' paths",
  "practice.attachments.typed.text": "Your computer types where each file is saved before your words, so the agent opens them like any file. Wait a moment.",
  "practice.attachments.end.title": "Show an agent what you see",
  "practice.attachments.end.text": "Pair your phone in **Settings › Devices › + Add device › Phone**. Each file can be up to 10 MB, and a photo is made smaller before it goes. Thumbnails stay on that phone.",
};

const ko = {
  "practice.attachments.title": "폰에서 파일 보내기",
  "practice.attachments.summary": "폰에서 사진과 로그를 붙이면 컴퓨터의 에이전트가 읽어요",
  "practice.attachments.phone.title": "자리를 비운 사이 에이전트가 보고했어요",
  "practice.attachments.phone.text": "**메모리 사용량**이 버퍼를 줄인 결과를 쟀어요. 폰에는 어제 찍은 화면과 오늘 로그가 있어요.",
  "practice.attachments.attach.quest": "+로 파일 붙이기",
  "practice.attachments.attach.title": "사진과 파일 고르기",
  "practice.attachments.attach.text": "답장 칸 앞의 **+**를 눌러요. 여기서는 스크린샷, 로그, 큰 trace를 대신 골라요.",
  "practice.attachments.files.title": "파일마다 답장 칸 위에서 기다려요",
  "practice.attachments.files.text": "사진은 미리보기로, 파일은 이름과 크기로 보여요. ×로 하나만 뺄 수 있어요. 10 MB가 넘는 파일은 한 줄 안내와 함께 빠져요. 로그가 다 올라갈 때까지 기다려요.",
  "practice.attachments.send.quest": "말과 파일 보내기",
  "practice.attachments.send.title": "한 번에 보내요",
  "practice.attachments.send.text": "보내기를 눌러요. 말과 두 파일이 한 메시지로 함께 가고, 파일은 내 말 아래에 붙어요.",
  "practice.attachments.typed.title": "에이전트가 파일 경로를 받아요",
  "practice.attachments.typed.text": "컴퓨터가 파일마다 저장된 경로를 말 앞에 입력해요. 에이전트는 다른 파일처럼 열어 봐요. 잠깐 기다려요.",
  "practice.attachments.end.title": "보고 있는 걸 에이전트에게 보여 줘요",
  "practice.attachments.end.text": "**설정 › 기기 › + 기기 추가 › 폰**에서 폰을 연결해요. 파일 하나는 10 MB까지 보낼 수 있고, 사진은 줄여서 보내요. 미리보기는 그 폰에만 남아요.",
} satisfies Catalog<typeof en>;

const zhCN = {
  "practice.attachments.title": "从手机发送文件",
  "practice.attachments.summary": "在手机上附上照片和日志，电脑上的智能体会读取它们",
  "practice.attachments.phone.title": "你不在时智能体汇报了",
  "practice.attachments.phone.text": "**内存用量** 测了缩小缓冲区后的结果。你的手机上有昨天的截图和今天的日志。",
  "practice.attachments.attach.quest": "用 + 附加文件",
  "practice.attachments.attach.title": "选择照片和文件",
  "practice.attachments.attach.text": "点回复栏开头的 **+**。这里会替你选好一张截图、一个日志和一个很大的 trace。",
  "practice.attachments.files.title": "每个文件都在回复栏上等着",
  "practice.attachments.files.text": "照片显示缩略图，文件显示名称和大小；点 × 只移除那一个。超过 10 MB 的文件会被留下，并显示一行说明。等日志上传完。",
  "practice.attachments.send.quest": "发送文字和文件",
  "practice.attachments.send.title": "作为一条消息发送",
  "practice.attachments.send.text": "点发送。文字和两个文件作为一条消息一起发出，文件显示在你的文字下方。",
  "practice.attachments.typed.title": "智能体收到文件路径",
  "practice.attachments.typed.text": "电脑会在你的文字前输入每个文件的保存位置，智能体像打开其他文件一样打开它们。稍等一下。",
  "practice.attachments.end.title": "把你看到的给智能体看",
  "practice.attachments.end.text": "在 **设置 › 设备 › + 添加设备 › 手机** 连接手机。每个文件最多 10 MB，照片会先缩小再发送。缩略图只留在那部手机上。",
} satisfies Catalog<typeof en>;

const ja = {
  "practice.attachments.title": "スマホからファイルを送る",
  "practice.attachments.summary": "スマホで写真とログを添付すると、コンピュータのエージェントが読みます",
  "practice.attachments.phone.title": "席を外している間にエージェントが報告しました",
  "practice.attachments.phone.text": "**メモリ使用量** がバッファを小さくした結果を測りました。スマホには昨日のスクリーンショットと今日のログがあります。",
  "practice.attachments.attach.quest": "+ でファイルを添付する",
  "practice.attachments.attach.title": "写真とファイルを選ぶ",
  "practice.attachments.attach.text": "返信欄の先頭の **+** を押します。ここではスクリーンショット、ログ、大きな trace を代わりに選びます。",
  "practice.attachments.files.title": "ファイルごとに返信欄の上で待ちます",
  "practice.attachments.files.text": "写真はサムネイル、ファイルは名前とサイズで表示されます。× でひとつだけ外せます。10 MB を超えるファイルは 1 行の案内とともに外れます。ログのアップロードが終わるまで待ちます。",
  "practice.attachments.send.quest": "言葉とファイルを送る",
  "practice.attachments.send.title": "ひとつのメッセージで",
  "practice.attachments.send.text": "送信を押します。言葉と 2 つのファイルが 1 つのメッセージとして一緒に届き、ファイルは自分の言葉の下に付きます。",
  "practice.attachments.typed.title": "エージェントがファイルのパスを受け取ります",
  "practice.attachments.typed.text": "コンピュータが言葉の前に各ファイルの保存先を入力します。エージェントはほかのファイルと同じように開きます。少し待ちます。",
  "practice.attachments.end.title": "見ているものをエージェントに見せる",
  "practice.attachments.end.text": "**設定 › デバイス › + デバイスを追加 › スマートフォン** でスマホをつなぎます。ファイルは 1 つ 10 MB まで、写真は小さくしてから送ります。サムネイルはそのスマホにだけ残ります。",
} satisfies Catalog<typeof en>;

export default { en, ko, "zh-CN": zhCN, ja } satisfies Catalogs<typeof en>;
