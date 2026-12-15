import { describe, expect, it } from "vitest";
import type { AdNode, AdRect, AdSnapshot } from "../agentDesktop";
import { cardOf, changedFact, finalOf, type Final, type FinalPress } from "./final";
import { reachOf } from "./reach";
import { openedOver, receiptOf } from "./receipt";

const WINDOW = { id: "w-1", pid: 7, title: "나와의 채팅", app_name: "KakaoTalk", bounds: { x: 0, y: 0, width: 800, height: 600 }, is_focused: false };
let place = 0;
const at = (): AdRect => ({ x: 10, y: (place = (place + 4) % 560), width: 200, height: 3 });
const node = (role: string, name: string, children: AdNode[] = [], more: Partial<AdNode> = {}): AdNode => ({ ref_id: `@s1:${role}-${name}`, role, name, bounds: at(), ...(children.length > 0 ? { children } : {}), ...more });
const button = (name: string, more: Partial<AdNode> = {}): AdNode => node("button", name, [], { available_actions: ["Click"], ...more });
const box = (name: string, value: string, more: Partial<AdNode> = {}): AdNode => node("textfield", name, [], { value, available_actions: ["SetValue", "TypeText"], ...more });
const text = (value: string): AdNode => ({ role: "statictext", value, bounds: at() });
const page = (...children: AdNode[]): AdNode => ({ role: "window", name: "", bounds: WINDOW.bounds, children: [{ role: "webarea", bounds: WINDOW.bounds, children }] });
const named = (tree: AdNode, name: string): AdNode => {
  const all = (one: AdNode): AdNode[] => [one, ...(one.children ?? []).flatMap(all)];
  return all(tree).find((one) => one.name === name && one.ref_id)!;
};
const snapshot = (tree: AdNode): AdSnapshot => ({ app: "A", snapshot_id: "s1", complete: true, tree });
const judge = (tree: AdNode, control: string, press: FinalPress = { kind: "click" }, said = false): Promise<Final | null> =>
  finalOf(tree, press, named(tree, control), said, (target, sending) => reachOf(snapshot(tree), target, [], undefined, sending));
const kindOf = async (tree: AdNode, control: string, press?: FinalPress, said?: boolean) => (await judge(tree, control, press, said))?.kind ?? null;
const RETURN: FinalPress = { kind: "press", key: "return" };

describe("which steps are hard to undo", () => {
  it("asks for one press of a page where something is written, the send, and for none of its format, attach, emoji, cancel and save buttons", async () => {
    const tools = ["굵게", "파일 첨부", "이모지", "취소", "임시저장"];
    for (const part of ["form", "dialog", "group"]) {
      const tree = page({ role: part, bounds: WINDOW.bounds, children: [box("본문", "쓰던 글", { role: "textarea" }), ...tools.map((name) => button(name)), button("보내기")] });
      const asked = [];
      for (const name of [...tools, "보내기"]) if (await judge(tree, name)) asked.push(name);
      expect(asked, part).toEqual(["보내기"]);
    }
  });

  it("knows the act a control is called by, in each language, with or without something written", async () => {
    const names: Record<string, string[]> = {
      send: ["전송", "메시지 보내기", "Send (Enter)", "送信", "发送"],
      submit: ["제출하기", "게시", "등록", "Submit", "Post", "投稿する", "提交"],
      delete: ["삭제", "대화 삭제", "Delete message", "削除", "删除"],
      pay: ["결제하기", "12,000원 송금", "Buy now", "Place order", "支払う", "立即购买"],
    };
    for (const [kind, all] of Object.entries(names)) for (const name of all) expect(await kindOf(page(button(name)), name), name).toBe(kind);
    // By its description, or drawn inside a control called so.
    expect(await kindOf(page(button("↑", { description: "Send message" })), "↑")).toBe("send");
    expect(await kindOf(page(button("전송", { children: [node("image", "비행기")] })), "비행기")).toBe("send");
    for (const name of ["Sender", "Posts", "Postpone", "답장", "Reply", "다음", "로그인", "저장", "보낸 편지함"]) expect(await kindOf(page(button(name)), name), name).toBeNull();
  });

  it("takes what only opens something for none: a menu, a part it folds, a dialog an ellipsis promises, a compose box", async () => {
    for (const more of [{ role: "menubutton" }, { states: ["haspopup"] }, { states: ["expanded"] }]) expect(await kindOf(page(button("보내기 예약", more)), "보내기 예약")).toBeNull();
    for (const name of ["삭제…", "Delete..."]) expect(await kindOf(page(node("menuitem", name)), name), name).toBeNull();
    expect(await kindOf(page(node("menuitem", "삭제")), "삭제")).toBe("delete");
    // "답장" opens a box where nothing is written, and sends the one beside it where something is.
    const reply = (value: string) => page({ role: "form", bounds: WINDOW.bounds, children: [box("댓글", value), button("답장")] });
    expect([await kindOf(reply(""), "답장"), await kindOf(reply("고마워요"), "답장")]).toEqual([null, "send"]);
    // A box called by the act, and a setting, do nothing that is hard to undo when pressed.
    expect(await kindOf(page(box("메시지 보내기", "")), "메시지 보내기")).toBeNull();
    expect(await kindOf(page(node("checkbox", "삭제할 때 묻기")), "삭제할 때 묻기")).toBeNull();
  });

  it("presses ordinary links, rows and tabs, but one that is the act itself, and one that submits beside something written", async () => {
    const form = (value: string, link: AdNode) => page({ role: "form", bounds: WINDOW.bounds, children: [box("제목", value), link] });
    for (const role of ["link", "row", "listitem", "treeitem"]) {
      for (const name of ["결제 내역", "삭제된 항목", "우편번호 찾기", "보내 주세요"]) expect(await kindOf(form("안녕", node(role, name)), name), `${role} ${name}`).toBeNull();
      expect(await kindOf(page(node(role, "삭제")), "삭제"), role).toBe("delete");
    }
    expect(await kindOf(page(node("tab", "결제")), "결제")).toBeNull();
    // An entry macOS reads as a group is told by its own words or by those in it, as any other.
    for (const name of ["대화를 삭제하는 방법", "알림 설정"]) expect(await kindOf(form("안녕", node("group", name, [], { available_actions: ["Click"] })), name), name).toBeNull();
    for (const [inside, kind] of [[[text("알림 설정")], null], [[], "submit"]] as const) {
      const entry = node("group", "", [...inside], { available_actions: ["Click"] });
      const tree = form("안녕", entry);
      expect((await finalOf(tree, { kind: "click" }, entry, false, (target, sends) => reachOf(snapshot(tree), target, [], undefined, sends)))?.kind ?? null).toBe(kind);
    }
    // `<a href="#" onclick="form.submit()">`: told by its name beside something written, else only by the agent's word.
    expect(await kindOf(form("안녕", node("link", "확인")), "확인")).toBe("submit");
    expect(await kindOf(form("", node("link", "확인")), "확인")).toBeNull();
    expect(await kindOf(form("안녕", node("link", "글 남기기")), "글 남기기")).toBeNull();
    expect(await kindOf(form("안녕", node("link", "글 남기기")), "글 남기기", undefined, true)).toBe("submit");
    expect(await kindOf(page(button("켜기")), "켜기", undefined, true)).toBe("step");
  });

  it("asks for a button whose name says nothing, or could mean anything, only beside something written", async () => {
    for (const name of ["↑", "확인", "OK", "완료"]) {
      const tree = (value: string) => page({ role: "form", bounds: WINDOW.bounds, children: [box("본문", value), button(name)] });
      expect([await kindOf(tree("글"), name), await kindOf(tree(""), name)], name).toEqual(["submit", null]);
    }
    const dialog = (words: string) => page({ role: "dialog", bounds: WINDOW.bounds, children: [text(words), button("확인"), button("취소")] });
    expect(await kindOf(dialog("정말 삭제할까요?"), "확인")).toBe("delete");
    expect(await kindOf(dialog("정말 삭제할까요?"), "취소")).toBeNull();
    expect(await kindOf(dialog("새 버전이 있어요"), "확인")).toBeNull();
  });

  it("takes Return in a box for what the button beside it does, a search for none, and Delete on an item for a delete", async () => {
    const chat = page({ role: "group", bounds: WINDOW.bounds, children: [box("메시지", "안녕"), button("전송")] });
    for (const key of ["return", "shift+enter", "cmd+return"]) expect(await judge(chat, "메시지", { kind: "press", key }), key).toMatchObject({ kind: "send", label: "전송", press: { kind: "click" }, control: { name: "전송" } });
    const form = page({ role: "form", bounds: WINDOW.bounds, children: [box("이름", "김"), button("등록")] });
    expect(await judge(form, "이름", RETURN)).toMatchObject({ kind: "submit", label: "등록" });
    const search = page({ role: "search", bounds: WINDOW.bounds, children: [box("q", "단축키"), button(" ")] }, box("검색", "단축키"));
    for (const name of ["q", "검색"]) expect(await kindOf(search, name, RETURN), name).toBeNull();
    expect(await kindOf(search, " ")).toBeNull();
    const bar: AdNode = { role: "window", bounds: WINDOW.bounds, children: [{ role: "toolbar", bounds: at(), children: [box("주소", "example.test/a")] }, { role: "webarea", bounds: at(), value: "https://example.test/a" }] };
    expect(await kindOf(bar, "주소", RETURN)).toBeNull();
    const list = page(node("list", "파일", [node("row", "사진 1", [text("사진 1")])]));
    expect(await kindOf(list, "사진 1", { kind: "press", key: "cmd+backspace" })).toBe("delete");
    expect(await kindOf(chat, "메시지", { kind: "press", key: "backspace" })).toBeNull();
    for (const key of ["tab", "escape", "a", "cmd+a", "cmd+b"]) expect(await kindOf(chat, "메시지", { kind: "press", key }), key).toBeNull();
    // An app's own shortcut may reach what is written anywhere in the window.
    expect(await kindOf(chat, "메시지", { kind: "press", key: "cmd+shift+d" })).toBe("submit");
  });

  it("takes a chat window's one box for what its named send button sends, though the two share only the window", async () => {
    const tree: AdNode = { role: "window", name: "나와의 채팅", bounds: WINDOW.bounds, children: [node("list", "대화", [node("row", "", [text("안녕")])]), box("", "내일 봐요", { role: "textarea", ref_id: "@s1:box" }), button("전송")] };
    expect((await judge(tree, "전송"))?.boxes.map((one) => one.line.at(-1)!.value)).toEqual(["내일 봐요"]);
  });
});

describe("what the card holds", () => {
  const cardFor = async (tree: AdNode, control: string, press?: FinalPress) => cardOf(WINDOW, snapshot(tree), (await judge(tree, control, press))!);

  it("carries every box that goes with a form whole, says when it cannot, and never what a password box holds", async () => {
    const parts = [box("이름", "김 하나"), box("내용", "첫 줄\n\n  둘째 줄 ", { role: "textarea" }), box("메모", "")];
    const form = (...more: AdNode[]) => page({ role: "form", bounds: WINDOW.bounds, children: [...parts, ...more, button("제출")] });
    expect(await cardFor(form(), "제출")).toMatchObject({ kind: "submit", whole: true, texts: [{ name: "이름", text: "김 하나" }, { name: "내용", text: "첫 줄\n\n  둘째 줄 " }] });
    const secret = await cardFor(form(box("비밀번호", "••••", { states: ["secure"] })), "제출");
    expect(secret.texts.at(-1)).toEqual({ name: "비밀번호", text: null });
    expect(JSON.stringify(secret)).not.toContain("••••");
    expect((await cardFor(form(box("링크", "", { value: undefined, children: [node("group", "")] })), "제출")).whole).toBe(false);
    expect((await cardFor(form(box("긴 글", "가".repeat(17_000))), "제출")).whole).toBe(false);
    // Nothing to read beside a send: said, not left out.
    expect(await cardFor(page(button("전송")), "전송")).toMatchObject({ texts: [], whole: false });
  });

  it("names the row a delete is for, and holds the same button of another row for another screen", async () => {
    const list = (...names: string[]) => ((place = 0), page(node("list", "파일", names.map((name, n) => node("listitem", "", [text(name), button("삭제", { bounds: { x: 300, y: 40 + n * 40, width: 60, height: 30 } })], { bounds: { x: 0, y: 40 + n * 40, width: 400, height: 30 } })))));
    const asked = await cardFor(list("사진 1", "사진 2"), "삭제");
    expect(asked).toMatchObject({ kind: "delete", about: "사진 1", item: "사진1삭제", whole: true });
    const same = await cardFor(list("사진 1", "사진 2"), "삭제");
    const other = await cardFor(list("사진 2", "사진 1"), "삭제");
    expect([changedFact(asked.facts, same.facts), changedFact(asked.facts, other.facts)]).toEqual([null, "around"]);
  });

  // As macOS reads a Chromium page: `collapsed` on every part, and a list's entry as a plain group with its bullet.
  it("asks and names the row in a page whose reader folds every part and calls an entry a group", async () => {
    const folded = (tree: AdNode): AdNode => ({ ...tree, states: ["collapsed"], ...(tree.children ? { children: tree.children.map(folded) } : {}) });
    const list = (...names: string[]) => folded(page(node("list", "", names.map((name) => ({ role: "group", bounds: at(), children: [{ role: "unknown", value: "• ", bounds: at() }, text(name), button("삭제")] })))));
    const before = list("사진 1", "사진 2", "사진 3");
    const card = await cardFor(before, "삭제");
    expect(card).toMatchObject({ kind: "delete", about: "사진 1", whole: true });
    expect(receiptOf(card, [], before, list("사진 2", "사진 3"), true)).toContain("no longer");
    expect(await kindOf(folded(page(box("메시지", "안녕"), button("굵게"), button("전송"))), "전송")).toBe("send");
  });

  it("holds another room for another screen, and not a new message in the same one", async () => {
    const room = (name: string, ...said: string[]) => {
      place = 0;
      return page(node("heading", name), node("list", "대화", said.map((one) => node("listitem", "", [text(one)]))), { role: "group", bounds: { x: 0, y: 500, width: 800, height: 90 }, children: [box("메시지", "안녕", { bounds: { x: 0, y: 500, width: 600, height: 40 } }), button("전송", { bounds: { x: 620, y: 500, width: 60, height: 40 } })] });
    };
    const asked = (await cardFor(room("나", "하나"), "전송")).facts;
    expect(changedFact(asked, (await cardFor(room("나", "하나", "둘"), "전송")).facts)).toBeNull();
    expect(changedFact(asked, (await cardFor(room("철수", "하나"), "전송")).facts)).toBe("room");
  });
});

describe("whether it was seen to be done", () => {
  const form = (...more: AdNode[]) => page({ role: "form", bounds: WINDOW.bounds, children: [box("내용", "문의해요", { bounds: { x: 0, y: 0, width: 300, height: 30 } }), button("제출")] }, ...more);
  const seen = async (before: AdNode, control: string, after: AdNode, room = true) => {
    const final = (await judge(before, control))!;
    return receiptOf(cardOf(WINDOW, snapshot(before), final), final.boxes.map((one) => one.line.at(-1)!), before, after, room);
  };

  it("believes a page's own new words that it was received, and no error, no words of a list and none that stood there before", async () => {
    expect(await seen(form(), "제출", page(node("heading", "접수되었습니다")))).toContain("received");
    expect(await seen(form(), "제출", page(text("Thank you! We received your request.")))).toContain("received");
    for (const after of [page(text("제출하지 못했습니다")), page(text("완료")  , text("오류가 났습니다")), form(text("접수되었습니다")), page(), page(node("list", "대화", [node("listitem", "", [text("접수되었습니다")])])), page({ role: "dialog", bounds: at(), children: [text("제출 완료할까요?"), button("확인")] })]) {
      expect(await seen(form(), "제출", after), JSON.stringify(after).slice(0, 160)).toBeNull();
    }
    expect(await seen(form(text("접수 완료")), "제출", page(text("접수 완료")))).toBeNull();
  });

  it("believes a payment only by the page's words, and a step only the agent called final by nothing", async () => {
    expect(await seen(page(button("결제하기")), "결제하기", page(text("결제가 완료되었습니다")))).toContain("received");
    expect(await seen(page(button("결제하기")), "결제하기", page())).toBeNull();
  });

  it("believes a delete by the one item gone, while the others are still there", async () => {
    const list = (...names: string[]) => page(node("list", "파일", names.map((name) => node("listitem", "", [text(name), button("삭제")]))));
    expect(await seen(list("가", "나", "다"), "삭제", list("나", "다"))).toContain("no longer");
    for (const after of [list("가", "나", "다"), list("다"), list(), page()]) expect(await seen(list("가", "나", "다"), "삭제", after)).toBeNull();
  });

  it("finds the app's own question that came up, and none that stood there before", () => {
    const asks: AdNode = { role: "alertdialog", name: "삭제", bounds: at(), children: [] };
    expect(openedOver(page(), page(asks))).toBe(asks);
    expect(openedOver(page(asks), page(asks))).toBeNull();
  });
});
