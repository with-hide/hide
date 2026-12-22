import { describe, expect, it } from "vitest";
import { initializeInterfaceI18n } from "../i18n/instance";
import { GROUP_TITLE, REFUSAL_NOTICE, inputFailure, noticeText, type Refusal } from "./protocol";
import { startFailure } from "./start";
import { keyName } from "./terminalKeys";

const korean = initializeInterfaceI18n("ko").getFixedT(null, "translation");
const english = initializeInterfaceI18n("en").getFixedT(null, "translation");
const japanese = initializeInterfaceI18n("ja").getFixedT(null, "translation");

describe("the phone's key tables", () => {
  it("names the five groups with the desktop 태스크 list's words, 쉬는 중 last", () => {
    expect(Object.values(GROUP_TITLE).map(korean)).toEqual(["내 차례", "읽을 것", "다시 볼 것", "작업 중", "쉬는 중"]);
    expect(Object.values(GROUP_TITLE).map(english)).toEqual(["Needs You", "Unread", "Revisit", "Working", "Resting"]);
    expect(Object.values(GROUP_TITLE).every((key) => key.startsWith("taskLens.group."))).toBe(true);
  });

  it("names the quick keys by what they press", () => {
    const keys = ["enter", "escape", "up", "down", "ctrl_c", "tab", "shift_tab", "left", "right"];
    expect(keys.map((key) => keyName(key, korean))).toEqual(["Enter", "Escape", "위 화살표", "아래 화살표", "Ctrl-C", "Tab", "Shift+Tab", "왼쪽 화살표", "오른쪽 화살표"]);
    expect(keys.map((key) => keyName(key, english))).toEqual(["Enter", "Escape", "Up arrow", "Down arrow", "Ctrl-C", "Tab", "Shift+Tab", "Left arrow", "Right arrow"]);
  });

  it("carries the reply and start limits as formatted numbers", () => {
    expect(noticeText(korean, inputFailure("too_long"))).toBe("답장은 한 번에 2,000자까지 보낼 수 있어요.");
    expect(noticeText(japanese, inputFailure("too_long"))).toBe("返信は一度に2,000文字まで送信できます。");
    expect(noticeText(english, inputFailure("too_long"))).toBe("Replies can contain up to 2,000 characters at a time.");
    expect(noticeText(korean, startFailure("too_long"))).toBe("할 일은 4,000자까지 적을 수 있어요.");
    expect(noticeText(english, startFailure("too_long"))).toBe("Tasks can contain up to 4,000 characters.");
  });

  it("states the phone limit the Mac enforces and shows one line for each refusal", () => {
    expect(noticeText(korean, REFUSAL_NOTICE.phone_limit)).toBe("폰은 4대까지 연결할 수 있어요. Mac의 설정 > 기기에서 연결을 하나 해제하세요.");
    const refusals: Refusal[] = ["code_expired", "phone_limit", "revoked", "mobile_off", "no_credential"];
    expect(refusals.map((refusal) => noticeText(english, REFUSAL_NOTICE[refusal]))).toEqual([
      "The code expired. Reopen the QR code on your Mac.",
      "You can connect up to 4 phones. Disconnect one in Settings > Devices on your Mac.",
      "This phone's connection was revoked. Reopen the QR code on your Mac.",
      "Not connected · Hide on your computer is off. Retrying",
      "Scan the QR code from Settings > Devices > Add device > Phone on your Mac.",
    ]);
  });

  it("answers an unknown reason with the generic failure, never a raw code", () => {
    expect(noticeText(korean, inputFailure("something.new"))).toBe("보내지 못했어요. 다시 보내세요.");
    expect(noticeText(english, inputFailure(null))).toBe("Couldn't send your reply. Try again.");
    expect(noticeText(english, startFailure("something.new"))).toBe("Couldn't start the agent. Try again.");
  });
});
