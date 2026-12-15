import type { Catalog, Catalogs } from "../../schema";

// Flow 9's words (`practice/chapters/connect.ts`).
const en = {
  "practice.connect.title": "Many computers, one team",
  "practice.connect.summary": "Connect a Mac, Windows or Linux computer, and its agents' work and what they leave to check reach you here",
  "practice.connect.add.quest": "Add a device",
  "practice.connect.add.kick": "Add device",
  "practice.connect.add.title": "Press Add device",
  "practice.connect.add.text": "Press **+** at the bottom of the device rail.",
  "practice.connect.ssh.kick": "SSH server",
  "practice.connect.ssh.title": "Pick SSH server",
  "practice.connect.ssh.text": "Press **SSH server** to see the servers in ~/.ssh/config.",
  "practice.connect.host.quest": "Pick a server",
  "practice.connect.host.kick": "Pick a server",
  "practice.connect.host.title": "Pick home-server",
  "practice.connect.host.text": "Choosing it checks whether that server runs Hide.",
  "practice.connect.connect.quest": "Connect as a server",
  "practice.connect.connect.kick": "Connect as a server",
  "practice.connect.connect.title": "Connect it",
  "practice.connect.connect.text": "It runs Hide, so **Connect as a server** connects it without installing anything.",
};

const ko = {
  "practice.connect.title": "여러 컴퓨터, 한 팀",
  "practice.connect.summary": "Mac, Windows, Linux 컴퓨터를 이어서, 그곳 에이전트의 일과 확인할 것을 여기서 받아요",
  "practice.connect.add.quest": "기기 추가",
  "practice.connect.add.kick": "기기 추가",
  "practice.connect.add.title": "기기 추가 누르기",
  "practice.connect.add.text": "왼쪽 기기 줄 맨 아래의 **+**를 눌러요.",
  "practice.connect.ssh.kick": "SSH 서버",
  "practice.connect.ssh.title": "SSH 서버 고르기",
  "practice.connect.ssh.text": "**SSH 서버**를 누르면 ~/.ssh/config에 있는 서버가 보여요.",
  "practice.connect.host.quest": "서버 고르기",
  "practice.connect.host.kick": "서버 고르기",
  "practice.connect.host.title": "home-server 고르기",
  "practice.connect.host.text": "고르면 그 서버에 Hide가 있는지 살펴봐요.",
  "practice.connect.connect.quest": "서버로 연결",
  "practice.connect.connect.kick": "서버로 연결",
  "practice.connect.connect.title": "연결하기",
  "practice.connect.connect.text": "Hide가 있으니 **서버로 연결**을 누르면 설치 없이 바로 이어져요.",
} satisfies Catalog<typeof en>;

const zhCN = {
  "practice.connect.title": "多台电脑，一个团队",
  "practice.connect.summary": "连接一台 Mac、Windows 或 Linux 电脑，它的智能体的工作和待确认都会来到这里",
  "practice.connect.add.quest": "添加设备",
  "practice.connect.add.kick": "添加设备",
  "practice.connect.add.title": "点击添加设备",
  "practice.connect.add.text": "点击左侧设备栏最下方的 **+**。",
  "practice.connect.ssh.kick": "SSH 服务器",
  "practice.connect.ssh.title": "选择 SSH 服务器",
  "practice.connect.ssh.text": "点击 **SSH 服务器**，就能看到 ~/.ssh/config 里的服务器。",
  "practice.connect.host.quest": "选择服务器",
  "practice.connect.host.kick": "选择服务器",
  "practice.connect.host.title": "选择 home-server",
  "practice.connect.host.text": "选中后会查看那台服务器上有没有 Hide。",
  "practice.connect.connect.quest": "作为服务器连接",
  "practice.connect.connect.kick": "作为服务器连接",
  "practice.connect.connect.title": "连接",
  "practice.connect.connect.text": "那里有 Hide，点击 **作为服务器连接** 就能直接连上，无需安装。",
} satisfies Catalog<typeof en>;

const ja = {
  "practice.connect.title": "複数のコンピュータ、ひとつのチーム",
  "practice.connect.summary": "Mac・Windows・Linux のコンピュータをつなぎ、そのエージェントの仕事と確認することをここで受け取ります",
  "practice.connect.add.quest": "デバイスを追加",
  "practice.connect.add.kick": "デバイスを追加",
  "practice.connect.add.title": "デバイスを追加を押す",
  "practice.connect.add.text": "左のデバイス列のいちばん下にある **+** を押します。",
  "practice.connect.ssh.kick": "SSH サーバー",
  "practice.connect.ssh.title": "SSH サーバーを選ぶ",
  "practice.connect.ssh.text": "**SSH サーバー** を押すと ~/.ssh/config にあるサーバーが表示されます。",
  "practice.connect.host.quest": "サーバーを選ぶ",
  "practice.connect.host.kick": "サーバーを選ぶ",
  "practice.connect.host.title": "home-server を選ぶ",
  "practice.connect.host.text": "選ぶと、そのサーバーに Hide があるか確かめます。",
  "practice.connect.connect.quest": "サーバーとして接続",
  "practice.connect.connect.kick": "サーバーとして接続",
  "practice.connect.connect.title": "接続する",
  "practice.connect.connect.text": "Hide があるので **サーバーとして接続** を押すと、何もインストールせずにつながります。",
} satisfies Catalog<typeof en>;

export default { en, ko, "zh-CN": zhCN, ja } satisfies Catalogs<typeof en>;
