import { describe, expect, it } from "vitest";
import type { AdNode, AdRect, AdSnapshot } from "../agentDesktop";
import { cardOf, changedFact, finalOf, sameRoom, type Final, type FinalPress } from "./final";
import { reachOf } from "./reach";
import { openedOver, receiptOf } from "./receipt";
import { confirmWords } from "../physical";
import { MINI_TEXT_MAX } from "../../../../../web/src/ask/hostMini";

const WINDOW = { id: "w-1", pid: 7, title: "나와의 채팅", app_name: "KakaoTalk", bounds: { x: 0, y: 0, width: 800, height: 600 }, is_focused: false };
let place = 0;
const at = (): AdRect => ({ x: 10, y: (place = (place + 4) % 560), width: 200, height: 3 });
const node = (role: string, name: string, children: AdNode[] = [], more: Partial<AdNode> = {}): AdNode => ({ ref_id: `@s1:${role}-${name}`, role, name, bounds: at(), ...(children.length > 0 ? { children } : {}), ...more });
const button = (name: string, more: Partial<AdNode> = {}): AdNode => node("button", name, [], { available_actions: ["Click"], ...more });
const box = (name: string, value: string, more: Partial<AdNode> = {}): AdNode => node("textfield", name, [], { value, available_actions: ["SetValue", "TypeText"], ...more });
const text = (value: string): AdNode => ({ role: "statictext", value, bounds: at() });
const page = (...children: AdNode[]): AdNode => ({ role: "window", name: "", bounds: WINDOW.bounds, children: [{ role: "webarea", bounds: WINDOW.bounds, children }] });
const nodesOf = (tree: AdNode, role: string): AdNode[] => [...(tree.role === role ? [tree] : []), ...(tree.children ?? []).flatMap((child) => nodesOf(child, role))];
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

  it("tells an act from a place that is called after one, by the same rule for a button as for a link", async () => {
    for (const role of ["button", "link", "menuitem", "group"]) {
      const on = (name: string) => kindOf(page(node(role, name, [], { available_actions: ["Click"] })), name);
      for (const name of ["게시판 목록", "결제 내역", "결제 수단", "삭제된 항목", "대화를 삭제하는 방법", "Payment history", "New post", "게시 목록"]) expect(await on(name), `${role} ${name}`).toBeNull();
      for (const [name, kind] of [["결제 10,000원", "pay"], ["10,000원 결제하기", "pay"], ["Pay $10", "pay"], ["Confirm and pay", "pay"], ["전송 ⌘↩", "send"], ["Delete", "delete"], ["Post now", "submit"], ["Post comment", "submit"], ["Send to 김하나", "send"], ["Delete 사진 2", "delete"], ["Delete history", "delete"], ["댓글 게시", "submit"], ["김하나에게 보내기", "send"], ["김하나에게 send", "send"], ["선택한 파일 삭제", "delete"]] as const) expect(await on(name), `${role} ${name}`).toBe(kind);
    }
  });

  it("asks for a sign and for a name that could mean anything though only the page holds both it and what is written", async () => {
    for (const name of ["➤", "OK", "확인"]) expect(await kindOf(page(box("", "쓴 글", { role: "textarea" }), button(name)), name), name).toBe("submit");
    expect(await kindOf(page(box("", "쓴 글", { role: "textarea" }), button("도구")), "도구")).toBeNull();
    // What describes it says nothing more: a shortcut, or anything beside a name that could mean anything.
    for (const name of ["OK", "➤"]) for (const description of ["Ctrl+Enter", "⌘↩", "Return"]) expect(await kindOf(page(box("", "쓴 글", { role: "textarea" }), button(name, { description })), name), `${name} ${description}`).toBe("submit");
    expect(await kindOf(page(box("", "쓴 글", { role: "textarea" }), button("B", { description: "Ctrl+B" })), "B")).toBeNull();
  });

  it("takes a plain Return in a box for the press of the one send, submit or pay button beside it, and keeps the key with none, two or one disabled", async () => {
    const back = async (...children: AdNode[]) => {
      const final = await judge(page({ role: "form", bounds: WINDOW.bounds, children: [box("본문", "글", { role: "textarea" }), ...children] }), "본문", RETURN);
      return [final!.kind, final!.press.kind, final!.control.name];
    };
    for (const [children, asked] of [
      [[button("제출")], ["submit", "click", "제출"]],
      [[button("굵게"), button("전송")], ["send", "click", "전송"]],
      [[button("결제하기")], ["pay", "click", "결제하기"]],
      [[button("삭제")], ["submit", "press", "본문"]],
      [[button("전송"), button("결제하기")], ["submit", "press", "본문"]],
      [[button("전송", { states: ["disabled"] })], ["send", "press", "본문"]],
      [[box("쿠폰", ""), button("적용")], ["submit", "press", "본문"]],
    ] as const)
      expect(await back(...children), JSON.stringify(children.map((one) => one.name))).toEqual(asked);
    // A button that would send another box too, or instead, never stands for the key: a message being edited in a
    // list with the composer below holding a draft of its own, and a box beside another composer's send.
    const edit = page(node("list", "대화", [node("listitem", "", [{ role: "group", bounds: at(), children: [box("Edit message", "x", { role: "textarea" }), button("Cancel"), button("Save")] }])]), { role: "group", bounds: at(), children: [box("Message", "y", { role: "textarea" }), button("Send now")] });
    const two = page({ role: "group", bounds: at(), children: [box("A", "x", { role: "textarea" })] }, { role: "group", bounds: at(), children: [box("B", "y", { role: "textarea" }), button("Send B")] });
    for (const [tree, name] of [[edit, "Edit message"], [two, "A"]] as const) {
      const kept = await judge(tree, name, RETURN);
      expect([kept?.press, kept?.control.name], name).toEqual([RETURN, name]);
    }
    // Slack's composer: a rich editor between its formatting and its actions, whose one send is pressed, not the key.
    const tools = ["Bold", "Attach", "Emoji", "Schedule for later"].map((name) => button(name));
    const slack = page({ role: "group", bounds: WINDOW.bounds, name: "composer", children: [...tools.slice(0, 1), box("Message", "\n", { children: [text("글")] }), ...tools.slice(1), button("Send now")] });
    const sent = await judge(slack, "Message", RETURN);
    expect(sent).toMatchObject({ kind: "send", press: { kind: "click" }, control: { name: "Send now" }, label: "Send now" });
    expect(sent!.boxes.map((one) => one.line.at(-1)!.name)).toEqual(["Message"]);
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

  it("opens a row of a list without asking, whatever words it holds, and still asks for a real send and a delete button in it", async () => {
    // A chat list as an app's own window reads it (macOS KakaoTalk): a row, its cell, and boxes that only show the chat's name and its latest line.
    const shows = (value: string): AdNode => node("textfield", "", [], { value, states: ["readonly"], available_actions: ["RightClick", "SetFocus"] });
    const chat = (title: string, preview: string, more: AdNode[] = []): AdNode => ({
      role: "window",
      name: "",
      bounds: WINDOW.bounds,
      children: [
        node("table", "", [node("row", title, [node("cell", title, [shows(title), shows(preview), text("오후 3:12"), ...more], { available_actions: ["Click"] })], { available_actions: ["Click"] })]),
        box("", "쓰던 글", { role: "textarea", states: ["focused"] }),
        button("전송"),
      ],
    });
    for (const [title, preview] of [["나와의 채팅", "삭제했어요"], ["나와의 채팅", "보내기"], ["확인", "결제 완료"], ["삭제", "제출"], ["답장", "OK"], ["모임", "Send"]] as const) {
      const tree = chat(title, preview);
      const parts = [...nodesOf(tree, "row"), ...nodesOf(tree, "cell"), ...nodesOf(tree, "textfield").filter((one) => one.states?.includes("readonly")), ...nodesOf(tree, "statictext")];
      for (const part of parts) {
        const found = await finalOf(tree, { kind: "click" }, part, false, (target, sending) => reachOf(snapshot(tree), target, [], undefined, sending));
        expect(found?.kind ?? null, `${part.role} in ${title}/${preview}`).toBeNull();
      }
      expect(await kindOf(tree, "전송"), title).toBe("send");
    }
    // A control in the row is told by its own label and role: a delete is asked, a part with no name beside a draft may send.
    expect(await kindOf(chat("모임", "안녕", [button("나가기 및 삭제")]), "나가기 및 삭제")).toBe("delete");
    const sign = chat("모임", "안녕", [node("group", "", [], { available_actions: ["Click"] })]);
    expect((await finalOf(sign, { kind: "click" }, nodesOf(sign, "group")[0]!, false, (target, sending) => reachOf(snapshot(sign), target, [], undefined, sending)))?.kind).toBe("submit");
  });

  it("asks for a button whose name says nothing, or could mean anything, only beside something written", async () => {
    for (const name of ["↑", "확인", "OK", "완료"]) {
      const tree = (value: string) => page({ role: "form", bounds: WINDOW.bounds, children: [box("본문", value), button(name)] });
      expect([await kindOf(tree("글"), name), await kindOf(tree(""), name)], name).toEqual(["submit", null]);
    }
    const dialog = (words: string) => page({ role: "dialog", bounds: WINDOW.bounds, children: [text(words), button("확인"), button("취소")] });
    expect(await kindOf(dialog("정말 삭제할까요?"), "확인")).toBe("delete");
    expect(await kindOf(dialog("정말 삭제할까요?"), "취소")).toBeNull();
    // One that says how much is a payment, though nothing in it names the act.
    expect(await kindOf(dialog("총 12,000원입니다. 계속할까요?"), "확인")).toBe("pay");
    expect(await kindOf(dialog("새 버전이 있어요"), "확인")).toBeNull();
    // An app's own question may be a window of its own; a window that holds a list or a page is none.
    const own = (...more: AdNode[]): AdNode => ({ role: "window", bounds: WINDOW.bounds, children: [text("파일을 삭제할까요?"), ...more, button("예"), button("아니요")] });
    expect([await kindOf(own(), "예"), await kindOf(own(), "아니요"), await kindOf(own(node("list", "파일", [node("row", "사진 1")])), "예")]).toEqual(["delete", null, null]);
  });

  it("takes Return in a box for what the button beside it does, a search for none, and Delete on an item for a delete", async () => {
    const chat = page({ role: "group", bounds: WINDOW.bounds, children: [box("메시지", "안녕"), button("전송")] });
    // A plain Return is the press of the one button beside the box; with a modifier the key stays itself.
    expect(await judge(chat, "메시지", RETURN)).toMatchObject({ kind: "send", press: { kind: "click" }, control: { name: "전송" }, label: "전송" });
    for (const key of ["shift+enter", "cmd+return"]) expect(await judge(chat, "메시지", { kind: "press", key }), key).toMatchObject({ kind: "send", press: { kind: "press", key }, control: { name: "메시지" } });
    const form = page({ role: "form", bounds: WINDOW.bounds, children: [box("이름", "김"), button("등록")] });
    expect(await judge(form, "이름", RETURN)).toMatchObject({ kind: "submit", press: { kind: "click" }, control: { name: "등록" } });
    const search = page({ role: "search", bounds: WINDOW.bounds, children: [box("q", "단축키"), button(" ")] }, box("검색", "단축키"));
    for (const name of ["q", "검색"]) expect(await kindOf(search, name, RETURN), name).toBeNull();
    expect(await kindOf(search, " ")).toBeNull();
    const bar: AdNode = { role: "window", bounds: WINDOW.bounds, children: [{ role: "toolbar", bounds: at(), children: [box("주소", "example.test/a")] }, { role: "webarea", bounds: at(), value: "https://example.test/a" }] };
    expect(await kindOf(bar, "주소", RETURN)).toBeNull();
    const list = page(node("list", "파일", [node("row", "사진 1", [text("사진 1")])]));
    expect(await kindOf(list, "사진 1", { kind: "press", key: "cmd+backspace" })).toBe("delete");
    expect(await kindOf(chat, "메시지", { kind: "press", key: "backspace" })).toBeNull();
    for (const key of ["tab", "escape", "a", "cmd+a", "cmd+b"]) expect(await kindOf(chat, "메시지", { kind: "press", key }), key).toBeNull();
    for (const key of ["cmd+comma", "cmd+shift+d", "ctrl+alt+p", "alt+delete"]) expect(await kindOf(chat, "메시지", { kind: "press", key }), key).toBeNull();
    expect(await kindOf(chat, "전송", { kind: "press", key: "ctrl+space" })).toBeNull();
    expect(await kindOf(page(box("본문", "")), "본문", RETURN)).toBeNull();
  });

  it("asks a Return in a box that holds lines or sits beside a send, and none in a page's one-line box that only looks up or opens", async () => {
    const entries = (role: string) => node(role, "", [node("treeitem", "alpha", [node("group", "", [text("alpha")], { available_actions: ["Click"] })]), node("treeitem", "beta")]);
    const group = (...children: AdNode[]): AdNode => ({ role: "group", bounds: at(), children });
    const history = node("list", "대화", [node("row", "", [text("안녕")])]);
    // Not asked: a page's one-line box with nothing that sends beside it, whatever it is called: Slack's channel filter as macOS reads it, a jump box in a dialog.
    expect(await kindOf(page(group(group(button("메뉴")), node("link", "홈", [], { available_actions: ["Click"] }), group(box("이동할 곳", "al"), button("지우기")), entries("outline"))), "이동할 곳", RETURN)).toBeNull();
    expect(await kindOf(page({ role: "dialog", bounds: at(), children: [box("Jump to", "al"), entries("listbox")] }), "Jump to", RETURN)).toBeNull();
    // Slack's sidebar with a sign with no name in each entry (a mute or a close): none of them is the filter box's send.
    const signed = node("outline", "", ["alpha", "beta"].map((name) => node("treeitem", name, [button("", { description: "" }), button("×")])));
    expect(await kindOf(page(group(group(button("메뉴")), group(box("이동할 곳", "al"), button("지우기")), signed)), "이동할 곳", RETURN)).toBeNull();
    // A sign with no name beside the box itself may be its send.
    expect(await kindOf(page(group(group(box("메시지", "안녕"), button("")), signed)), "메시지", RETURN)).toBe("send");
    expect(await kindOf(page(group(entries("list"), box("메시지", "안녕"), entries("list"))), "메시지", RETURN)).toBeNull();
    // Asked: a one-line box beside a send, a reply or a sign, a combobox included; one in a form.
    expect(await kindOf(page(group(history, box("메시지", "안녕"), button("전송"))), "메시지", RETURN)).toBe("send");
    expect(await kindOf(page(group(box("댓글", "좋아요"), button("Reply"), entries("list"))), "댓글", RETURN)).toBe("send");
    expect(await kindOf(page(group(box("메시지", "안녕"), button("➤"))), "메시지", RETURN)).toBe("send");
    expect(await kindOf(page(box("받는 사람", "al", { role: "combobox" }), button("보내기")), "받는 사람", RETURN)).toBe("send");
    expect(await kindOf(page({ role: "form", bounds: at(), children: [box("이름", "김"), entries("list")] }), "이름", RETURN)).toBe("submit");
    // Asked with no send button: a box that holds lines, beside only an emoji and an attach button, as a chat that sends on Return draws it.
    const tools = [button("이모지"), button("파일 첨부")];
    expect(await kindOf(page(group(history, box("메시지", "안녕", { role: "textarea" }), ...tools)), "메시지", RETURN)).toBe("send");
    expect(await kindOf(page(group(history, box("메시지", "\n", { children: [text("안녕")] }), ...tools)), "메시지", RETURN)).toBe("send");
    expect(await kindOf(page(group(history, box("메시지", "첫 줄\n둘째 줄"), ...tools)), "메시지", RETURN)).toBe("send");
    // An app's own window does not say which box holds lines: its box is asked.
    expect(await kindOf({ role: "window", bounds: WINDOW.bounds, children: [history, box("메시지", "안녕"), ...tools] }, "메시지", RETURN)).toBe("send");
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
    // Nothing to read beside a send: said, not left out, and nothing of what others said is shown in its place.
    expect(await cardFor(page(node("list", "대화", [node("listitem", "", [text("어제 한 말")])]), button("전송")), "전송")).toMatchObject({ texts: [], about: "", whole: false, missing: true });
    // A form's button goes with that form's boxes alone.
    const two = page(box("내 글", "따로 쓴 글"), { role: "form", bounds: WINDOW.bounds, children: [box("초안", "양식의 글"), button("➤")] });
    expect((await cardFor(two, "➤")).texts).toEqual([{ name: "초안", text: "양식의 글" }]);
    expect(await kindOf(page(box("내 글", "따로 쓴 글"), { role: "dialog", bounds: WINDOW.bounds, children: [text("새 버전이 있어요"), button("확인")] }), "확인")).toBeNull();
  });

  it("names the row a delete is for, and holds the same button of another row for another screen", async () => {
    const list = (...names: string[]) => ((place = 0), page(node("list", "파일", names.map((name, n) => node("listitem", "", [text(name), button("삭제", { bounds: { x: 300, y: 40 + n * 40, width: 60, height: 30 } })], { bounds: { x: 0, y: 40 + n * 40, width: 400, height: 30 } })))));
    const asked = await cardFor(list("사진 1", "사진 2"), "삭제");
    expect(asked.names).toEqual(["사진 1"]);
    // Windows reads a page's bullet as a text of the entry: it is no name.
    const bulleted = page(node("list", "파일", [node("option", "사진 1삭제", [text("• "), text("사진 1"), button("삭제")])]));
    expect((await cardFor(bulleted, "삭제")).names).toEqual(["사진 1"]);
    expect(asked).toMatchObject({ kind: "delete", about: "사진 1", missing: false, item: "사진1삭제", whole: true });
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

describe("who and how much a card is about", () => {
  const cardFor = async (tree: AdNode, control: string) => cardOf(WINDOW, snapshot(tree), (await judge(tree, control))!);
  const letter = (...head: AdNode[]) => ((place = 0), page(...head, node("list", "대화", [node("listitem", "", [text("하나")])]), { role: "group", bounds: WINDOW.bounds, children: [box("메시지", "안녕"), button("전송")] }));

  it("shows and holds whoever it goes to where the window's title does not say so: plain words, a labelled chip, a list of chips", async () => {
    const chips = (...names: string[]) => node("group", "", [text("받는 사람"), node("list", "", names.map((name) => node("listitem", name, [text(name)])))]);
    for (const [one, other] of [[text("김하나"), text("박둘")], [chips("김하나"), chips("박둘")], [chips("김하나"), chips("김하나", "박둘")], [node("group", "", [text("받는 사람"), button("김하나")]), node("group", "", [text("받는 사람"), button("박둘")])]] as const) {
      const asked = await cardFor(letter(one), "전송");
      expect(asked.near).toContain("김하나");
      expect(changedFact(asked.facts, (await cardFor(letter(one), "전송")).facts)).toBeNull();
      expect(changedFact(asked.facts, (await cardFor(letter(other), "전송")).facts)).toBe("room");
    }
    // Other lines before it, or a header around it, leave no one out.
    for (const around of [(who: AdNode) => [text("새 메시지"), who], (who: AdNode) => [node("group", "", [node("group", "", [text("새 메시지")]), node("group", "", [who])])], (who: AdNode) => [node("group", "", [node("group", "", [text("메일")])]), who]]) {
      const asked = await cardFor(letter(...around(text("김하나"))), "전송");
      expect(asked.near).toContain("김하나");
      expect(changedFact(asked.facts, (await cardFor(letter(...around(text("박둘"))), "전송")).facts)).toBe("room");
    }
    // However far down: it is compared, and a card with no room for it says so.
    const far = (who: string) => letter(...Array.from({ length: 12 }, (_, n) => text(`안내 ${n} ${"가".repeat(30)}`)), text(who));
    const cut = await cardFor(far("김하나"), "전송");
    expect([cut.whole, changedFact(cut.facts, (await cardFor(far("박둘"), "전송")).facts)]).toEqual([false, "room"]);
    // A heading's words stand on the card once, though its reader gives them twice.
    expect((await cardFor(letter(node("heading", "김하나", [text("김하나")])), "전송")).near).toBe("김하나");
    // A search or a menu at the head of a page names no one.
    expect((await cardFor(letter({ role: "search", bounds: at(), children: [box("q", ""), node("group", "", [text("검색")])] }, text("김하나")), "전송")).near).toBe("김하나");
    // A new message is no other room, in a history drawn as plain groups too.
    const plain = (...said: string[]) => ((place = 0), page(node("heading", "김하나"), node("group", "", said.map((one) => node("group", "", [text(one)]))), box("메시지", "안녕"), button("전송")));
    expect(changedFact((await cardFor(plain("하나", "둘"), "전송")).facts, (await cardFor(plain("하나", "둘", "셋"), "전송")).facts)).toBeNull();
  });

  it("says how much a payment is, beside the button or on it, and says so when it could not read it", async () => {
    const order = (...more: AdNode[]) => page(node("heading", "주문서"), node("group", "", [text("합계"), text("59,000원")]), node("group", "", [text("결제 수단"), button("결제하기")]), ...more);
    expect(await cardFor(order(), "결제하기")).toMatchObject({ about: expect.stringContaining("59,000원"), whole: true, missing: false });
    expect(await cardFor(page(button("59,000원 결제")), "59,000원 결제")).toMatchObject({ label: "59,000원 결제", whole: true });
    expect(await cardFor(page(text("결제 수단"), button("결제하기")), "결제하기")).toMatchObject({ whole: false, missing: true });
    expect(await cardFor(page(button("삭제")), "삭제")).toMatchObject({ whole: false, missing: true });
    // An app's own question that does not say of what is told as such.
    const asks = (words: string) => page({ role: "dialog", bounds: WINDOW.bounds, children: [text(words), button("확인"), button("취소")] });
    expect([(await cardFor(asks("정말 삭제할까요?"), "확인")).missing, (await cardFor(asks("사진 2를 삭제할까요?"), "확인")).missing]).toEqual([true, false]);
    // An amount the card has no room for is not on it.
    for (const [long, missing] of [[35, false], [70, true]] as const) {
      const card = await cardFor(page(button(`Pay for ${"a".repeat(long)} $10`)), `Pay for ${"a".repeat(long)} $10`);
      const said = confirmWords({ ...card, app: "A", windowId: "w", windowTitle: "주문", pid: 1, said: false }, ((key: string, values?: { label?: string }) => `${key} ${values?.label ?? ""}`) as never, "ko");
      expect([card.missing, `${said.line}${said.text}`.includes("$10"), said.note !== ""]).toEqual([missing, !missing, missing]);
    }
    expect(await cardFor(page(node("group", "", [text("여행 계획"), button("삭제")])), "삭제")).toMatchObject({ about: "여행 계획", whole: true });
  });

  it("keeps a form of many boxes within what every screen shows, names and all, and says it was cut", async () => {
    const boxes = Array.from({ length: 100 }, (_, n) => box(`이름이 긴 칸 번호 ${n} ${"가".repeat(40)}`, "나".repeat(160)));
    const card = await cardFor(page({ role: "form", bounds: WINDOW.bounds, children: [...boxes, button("제출")] }), "제출");
    const words = confirmWords({ ...card, app: "A", windowId: "w", windowTitle: "양식", pid: 1, said: false }, ((key: string) => key) as never, "ko");
    expect(words).toMatchObject({ language: "ko" });
    expect(words.text.length).toBeLessThanOrEqual(MINI_TEXT_MAX);
    expect([words.note, words.yes]).toEqual(["native.ask.final.partial", "native.ask.final.yes.submit"]);
    // A key is asked for as that key, since the agent asked for no button.
    const byKey = confirmWords({ ...card, press: RETURN, app: "A", windowId: "w", windowTitle: "양식", pid: 1, said: false }, ((key: string, values?: object) => (values ? `${key} ${JSON.stringify(values)}` : key)) as never, "ko");
    expect(byKey.yes).toBe(`native.ask.final.byKey {"act":"native.ask.final.yes.submit","key":"${process.platform === "darwin" ? "Return" : "Enter"}"}`);
  });
});

describe("whether it was seen to be done", () => {
  const form = (...more: AdNode[]) => page({ role: "form", bounds: WINDOW.bounds, children: [box("내용", "문의해요", { bounds: { x: 0, y: 0, width: 300, height: 30 } }), button("제출")] }, ...more);
  const seen = async (before: AdNode, control: string, after: AdNode, room = true) => {
    const final = (await judge(before, control))!;
    return receiptOf(cardOf(WINDOW, snapshot(before), final), final.boxes.map((one) => one.line.at(-1)!), before, after, room);
  };

  it("leaves a form, a payment and a step only the agent called final to the person, whatever the page says then", async () => {
    for (const words of ["접수되었습니다", "Thank you! We received your request.", "제출하지 못했습니다"]) expect(await seen(form(), "제출", page(text(words))), words).toBeNull();
    for (const words of ["Payment successful", "결제가 완료되었습니다", "Not paid"]) expect(await seen(page(text("59,000원"), button("결제하기")), "결제하기", page(text(words))), words).toBeNull();
  });

  // Who said a new line of the very words sent: told by a room of one, a name marked as one's own, or the side a chat draws it on.
  it("believes a message only by a new line that is the person's own and did not fail", async () => {
    const list: AdRect = { x: 0, y: 40, width: 600, height: 400 };
    const line = (side: "left" | "right", said: string, ...beside: AdNode[]): AdNode => node("listitem", "", [{ role: "statictext", value: said, bounds: { x: side === "right" ? 450 : 10, y: 60, width: 140, height: 20 } }, ...beside]);
    const room = (value: string, ...rows: AdNode[]) => page(text("김하나 (나)"), node("list", "대화", [line("left", "안녕하세요"), ...rows], { bounds: list }), box("메시지", value, { bounds: { x: 0, y: 460, width: 500, height: 30 } }), button("전송", { bounds: { x: 520, y: 460, width: 60, height: 30 } }));
    const ends = async (after: AdNode) => seen(room("내일 봐요"), "전송", after);
    expect(await ends(room("", line("right", "내일 봐요", text("오후 3:12"))))).toContain("own");
    expect(await ends(room("", line("left", "내일 봐요", text("김하나"), text("오후 3:12"))))).toContain("own");
    for (const [what, row] of Object.entries({
      "failed": line("right", "내일 봐요", text("전송 실패")),
      "still going": line("right", "내일 봐요", text("보내는 중")),
      "someone else's, by name": line("left", "내일 봐요", text("박둘")),
      "not told whose": line("left", "내일 봐요"),
    })) expect(await ends(room("", row)), what).toBeNull();
    // The line it says is mine is an older one; the new one of the same words did not go.
    const had = room("내일 봐요", line("right", "내일 봐요", text("오후 3:11")));
    expect(await seen(had, "전송", room("", line("right", "내일 봐요", text("오후 3:11")), line("right", "내일 봐요", text("전송 실패"))))).toBeNull();
    expect(await seen(had, "전송", room("", line("right", "내일 봐요"), line("right", "내일 봐요", text("오후 3:12"))))).toContain("own");
    // A list that leaves rows out may have held the line all along.
    const cut = room("", line("right", "내일 봐요"));
    nodesOf(cut, "list")[0]!.children_count = 9;
    expect(await ends(cut)).toBeNull();
    // A chat with oneself holds no one else.
    const alone = (value: string, ...rows: AdNode[]) => page(node("list", "대화", rows, { bounds: list }), box("메시지", value), button("전송"));
    const final = (await judge(alone("내일 봐요"), "전송"))!;
    const card = cardOf(WINDOW, snapshot(alone("내일 봐요")), final);
    expect(receiptOf(card, [], alone("내일 봐요"), alone("", line("left", "내일 봐요")), true, "나와의 채팅")).toContain("own");
    expect(receiptOf(card, [], alone("내일 봐요"), alone("", line("left", "내일 봐요")), true, "김하나")).toBeNull();
  });

  it("believes a delete by the one item gone, while the others are still there", async () => {
    const list = (...names: string[]) => page(node("list", "파일", names.map((name) => node("listitem", "", [text(name), button("삭제")]))));
    expect(await seen(list("가", "나", "다"), "삭제", list("나", "다"))).toContain("no longer");
    // Another folder that holds the same others, another order, or two of the same name tell nothing.
    expect(await seen(list("가", "나", "다"), "삭제", list("나", "다"), false)).toBeNull();
    expect(await seen(list("가", "나", "다"), "삭제", list("다", "나"))).toBeNull();
    expect(await seen(list("가", "가", "다"), "삭제", list("가", "다"))).toBeNull();
    // Rows the list says it has and the read does not give are not gone.
    const part = list("나", "다");
    nodesOf(part, "list")[0]!.children_count = 3;
    for (const after of [list("가", "나", "다"), list("다"), list(), page(), part]) expect(await seen(list("가", "나", "다"), "삭제", after)).toBeNull();
  });

  it("tells two rooms apart by a number alone, and takes the app's next pick in the list a delete was made in for no other room", () => {
    const room = (title: string, head: string) => ({ title, tree: page(node("heading", head)) });
    expect([sameRoom(room("상담", "상담"), room("상담", "상담")), sameRoom(room("상담 101", "상담"), room("상담 102", "상담")), sameRoom(room("상담", "101호"), room("상담", "102호"))]).toEqual([true, false, false]);
    const folder = (side: string, on: string, ...names: string[]) => ({ title: "파일", tree: page(node("outline", "폴더", ["A", "B"].map((name) => node("treeitem", name, [], name === side ? { states: ["selected"] } : {}))), node("list", "파일", names.map((name) => node("listitem", name, [], name === on ? { states: ["selected"] } : {})))) });
    expect([sameRoom(folder("A", "가", "가", "나", "다"), folder("A", "나", "나", "다"), "가"), sameRoom(folder("A", "가", "가", "나", "다"), folder("B", "나", "나", "다"), "가")]).toEqual([true, false]);
  });

  it("finds the app's own question that came up, and none that stood there before", () => {
    const asks: AdNode = { role: "alertdialog", name: "삭제", bounds: at(), children: [] };
    expect(openedOver(page(), page(asks))).toBe(asks);
    expect(openedOver(page(asks), page(asks))).toBeNull();
  });
});
