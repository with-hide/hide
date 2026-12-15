// Flow 9: another computer, added over SSH as the What's new devices card
// shows it. The learner presses Add device on the device rail, picks SSH 서버,
// chooses the Host `home-server`, which runs Hide, and presses 서버로 연결: the
// two connect, the window closes and the machine's row in Settings › Devices
// says it is connected. The Hosts and the machine are staged: a practice
// screen reaches none (`../worlds/connect.ts`).

import { chapter } from "../chapter";
import { CONNECT_WORLD, HOST, paired, type ConnectModel } from "../worlds/connect";

export default chapter<ConnectModel>({
  id: "connect",
  number: 9,
  version: 3,
  since: "1.2.12",
  world: CONNECT_WORLD,
  quest: true,
  preview: "switch",
  steps: [
    { id: "add", quest: true, target: "[data-rail-add]", side: "right", scene: 1500, gesture: { click: true }, shown: '[data-add-choice="ssh"]' },
    { id: "ssh", target: '[data-add-choice="ssh"]', side: "left", gesture: { click: true }, shown: `[data-ssh-host="${HOST}"]` },
    // Hide reads the Host once, then says it runs Hide and offers 서버로 연결.
    { id: "host", quest: true, target: `[data-ssh-host="${HOST}"]`, side: "left", gesture: { click: true }, shown: '[data-add-device="connect"]' },
    { id: "connect", quest: true, target: '[data-add-device="connect"]', side: "left", gesture: { click: true }, done: paired },
  ],
});
