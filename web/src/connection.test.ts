import { describe, expect, it } from "vitest";
import { createInterfaceI18n } from "./i18n/instance";
import {
  BACKOFF_MAX_MS,
  BACKOFF_START_MS,
  connectionAfterHealthFails,
  connectionNote,
  nextBackoff,
} from "./connection";

describe("connection machine", () => {
  it("caps backoff at 30s", () => {
    let value = BACKOFF_START_MS;
    for (let i = 0; i < 12; i += 1) value = nextBackoff(value);
    expect(value).toBe(BACKOFF_MAX_MS);
  });

  it("goes gone after three health failures", () => {
    expect(connectionAfterHealthFails(2)).toBe("reconnecting");
    expect(connectionAfterHealthFails(3)).toBe("gone");
  });

  const own = { refused: false, link: null, coreMachine: "", shownAs: null };

  it("says nothing while live, and what the operator runs once the daemon is gone or refused it", async () => {
    const { t } = await createInterfaceI18n("ko");
    expect(connectionNote({ ...own, connection: "live" }, t)).toBeNull();
    expect(connectionNote({ ...own, connection: "reconnecting" }, t)).toEqual({ kind: "reconnecting", text: "다시 연결하는 중", asks: false });
    expect(connectionNote({ ...own, connection: "gone" }, t)).toEqual({ kind: "gone", text: "연결 끊김 - hide 명령을 다시 실행하세요", asks: true });
    expect(connectionNote({ ...own, connection: "gone", refused: true }, t)).toEqual({ kind: "refused", text: "연결 거부됨 - hide 명령을 다시 실행하세요", asks: true });
  });

  it("names this computer as the window that shows its screen does", async () => {
    const { t } = await createInterfaceI18n("ko");
    expect(connectionNote({ ...own, connection: "reconnecting", shownAs: "Mac mini" }, t)?.text).toBe("Mac mini에 다시 연결하는 중");
  });
});
