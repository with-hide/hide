import { legacyAgentRow } from "../test/legacyAgentRow";
import { describe, expect, it, vi } from "vitest";
import type { Actions } from "./actions";
import { initializeInterfaceI18n } from "./i18n/instance";
import { chooseSessionItem, sessionMenu, sessionResolvable, type SessionMenuOffer } from "./sessionMenu";

const { t } = initializeInterfaceI18n("en");
const agent = legacyAgentRow({ id: "a", pane_id: "p1", identity_label: "배포 전 확인", agent_kind: "claude", mark: "quiet", group: "done", status_code: "done" as const, changed_at_unix_ms: null, emphasized: false, unread: false, session_id: "0b5e-session" });
const root: SessionMenuOffer = { record: true, root: true, resolvable: true, disabled: false, archive: { kind: "offered", unavailable: null } };
const drawn = (menu: ReturnType<typeof sessionMenu>) =>
  [menu.record, ...menu.actions, ...(menu.archive ? [menu.archive] : [])].flatMap((item) => [...(item.separated ? ["─"] : []), item.unavailable === null ? item.label : `${item.label} (off)`]);

describe("the session's menu items, shared by the 태스크 and 프로젝트 lists", () => {
  it("offers a root its record, 다시 볼 것, 해결 and 세션 보관 in three sections", () => {
    expect(drawn(sessionMenu(agent, root, t))).toEqual(["View record", "─", "Revisit later", "Resolve", "─", "Archive session"]);
  });

  it("says 다시 볼 것에서 빼기 on a starred root and offers 치우기 on a read ask", () => {
    expect(sessionMenu({ ...agent, revisit: { starred: true, read_ask: false, since_unix_ms: 1 } }, root, t).actions[0]).toMatchObject({ id: "revisit", label: "Done revisiting", icon: "unstar" });
    expect(drawn(sessionMenu({ ...agent, revisit: { starred: false, read_ask: true, since_unix_ms: 1 } }, root, t))).toEqual(["View record", "─", "Revisit later", "Put away", "Resolve", "─", "Archive session"]);
  });

  it("offers a row that is not a root only its record, whatever archiveOffer says", () => {
    expect(drawn(sessionMenu(agent, { ...root, root: false, resolvable: false, archive: { kind: "offered", unavailable: "x" } }, t))).toEqual(["View record"]);
  });

  it("draws the session's actions disabled on a device that is not connected, and the record by whether there is one", () => {
    expect(drawn(sessionMenu(agent, { ...root, disabled: true }, t))).toEqual(["View record", "─", "Revisit later (off)", "Resolve (off)", "─", "Archive session"]);
    expect(sessionMenu(agent, { ...root, record: false }, t).record.unavailable).toBe("");
    expect(sessionMenu(agent, { ...root, archive: { kind: "offered", unavailable: "Archived with its top session" } }, t).archive?.unavailable).toBe("Archived with its top session");
  });

  it("does not offer 해결 on work that runs or waits on an approval", () => {
    expect(sessionResolvable(agent)).toBe(true);
    expect(sessionResolvable({ ...agent, activity: "working" })).toBe(false);
    expect(sessionResolvable({ ...agent, demand: "approval" })).toBe(false);
  });

  it("does what each item names, from either list", () => {
    const actions = { starSession: vi.fn(), finishRevisit: vi.fn(), resolveSession: vi.fn(), archiveSession: vi.fn() } as unknown as Actions;
    const openRecord = vi.fn();
    chooseSessionItem("record", agent, actions, openRecord);
    chooseSessionItem("revisit", agent, actions, null);
    chooseSessionItem("revisit", { ...agent, revisit: { starred: true, read_ask: false, since_unix_ms: 1 } }, actions, null);
    chooseSessionItem("put_away", agent, actions, null);
    chooseSessionItem("resolve", agent, actions, null);
    chooseSessionItem("archive", agent, actions, null);
    expect(openRecord).toHaveBeenCalledOnce();
    expect(actions.starSession).toHaveBeenCalledExactlyOnceWith("p1");
    expect(actions.finishRevisit).toHaveBeenCalledTimes(2);
    expect(actions.resolveSession).toHaveBeenCalledExactlyOnceWith("p1");
    expect(actions.archiveSession).toHaveBeenCalledExactlyOnceWith("p1");
  });
});
