// The words that name an act hard to undo, in the languages Hide speaks:
// what a control or a page says, and nothing of where it stands
// (`final.ts` decides with both).

/** What a step does that is hard to undo. `step`: only the agent said so. */
export type FinalKind = "send" | "submit" | "delete" | "pay" | "step";

const words = (english: string, others: string): RegExp => new RegExp(`(^|[^a-z])(${english})([^a-z]|$)|${others}`);

/** Looked for in this order: a label that names two ("삭제 요청 보내기") is the one harder to undo. */
const NAMES: readonly (readonly [FinalKind, RegExp])[] = [
  ["pay", words("pay|purchase|buy|check ?out|place (the |your )?order", "결제|구매|송금|이체|주문하기|支払|購入|決済|注文を確定|支付|付款|购买|購買|下单|转账")],
  ["delete", words("delete|remove|erase", "삭제|지우기|削除|删除|刪除")],
  ["send", words("send", "보내기|보내 ?주|보낼|전송|送信|发送|發送")],
  ["submit", words("submit|post|publish", "제출|게시|발행|(^| )등록$|提出|投稿|提交|发布|發佈")],
];

/** A label that could mean anything, or that opens something where nothing is written: beside something written it sends or submits that. */
const BESIDE: readonly (readonly [FinalKind, RegExp])[] = [
  ["send", /^(reply|answer|comment|답장|답글|댓글|댓글 ?달기|返信|コメント|回复|回覆|评论)$/],
  ["submit", /^(register|sign ?up|apply|confirm|done|ok|okay|yes|go|등록|등록 ?완료|작성 ?완료|올리기|확인|완료|신청|접수|가입|회원 ?가입|예약|예|네|登録|申し込む|確認|完了|はい|注册|确定|確定|确认|完成|是)$/],
];

/** A label that says yes to what a dialog asks. */
const YES = /^(ok|okay|yes|confirm|continue|proceed|확인|예|네|계속|계속하기|はい|確認|続ける|是|确定|確定|确认|继续)$/;

/** What a page says when it took a step of each kind, and nothing else says it. */
const DONE: Record<Exclude<FinalKind, "step">, RegExp> = {
  send: words("sent|delivered|posted|received|thank you", "전송(되|했|됐| ?완료)|보냈|발송(되|했|됐| ?완료)|접수|등록(되|했|됐| ?완료)|게시(되|했|됐| ?완료)|送信(しました|されました|完了)|已发送|发送成功"),
  submit: words("submitted|received|sent|posted|published|registered|saved|thank you|thanks", "접수|제출(되|했|됐| ?완료)|등록(되|했|됐| ?완료)|게시(되|했|됐| ?완료)|신청(되|했|됐| ?완료| ?이 완료)|작성(되|했|됐| ?완료)|전송(되|했|됐| ?완료)|완료(되|했|됐)|감사합니다|受け付け|送信(しました|されました|完了)|登録(しました|されました|完了)|ありがとう|已提交|提交成功|已收到|已发布|感谢"),
  delete: words("deleted|removed|erased", "삭제(되|했|됐| ?완료)|지웠|지워졌|削除(しました|されました)|已删除|已刪除|删除成功"),
  pay: words("paid|payment (received|complete|completed|successful)|order (placed|confirmed|complete|completed)|purchase complete|thank you for your (order|purchase)", "(결제|주문|구매|송금|이체)(가|이)? ?(완료|되었|됐|했)|支払いが?完了|ご?注文(ありがとう|が?確定|完了)|購入(しました|完了)|支付成功|已支付|付款成功|下单成功"),
};
/** Words beside those that take them back, or say it is still going on: any of them leaves it not known. */
const NOT = words("not|no|never|cannot|can't|won't|didn't|isn't|wasn't|couldn't|unable|unpaid|unsent|undelivered|error|fail|failed|failure|invalid|required|retry|try again|denied|declined|rejected|cancel|canceled|cancelled|pending|sending|waiting|processing", "오류|실패|못했|못 했|못하|않|없습니다|안 ?(됐|되|돼)|미(결제|발송|전송|제출|완료|접수)|다시 시도|재전송|재시도|입력해|필수|대기|취소|거절|보내는 중|전송 ?중|처리 ?중|エラー|失敗|できません|ません|もう一度|再送|キャンセル|送信中|错误|失败|重试|重发|无法|取消|未(支付|发送|提交)|发送中");

export const plain = (label: string | undefined): string => (label ?? "").replace(/[\u200b\ufeff]/g, "").replace(/\s+/g, " ").trim().toLowerCase();

/** A label alone, without the shortcut a button adds to it and the ending Korean puts after the act. */
const bare = (label: string | undefined): string => plain(label).replace(/\s*\([^)]*\)$/, "").replace(/(하기|합니다)$/, "").trim();

/** The act `label` names anywhere in it: what a dialog asks about, or a part that is no place to write. */
export function namedIn(label: string | undefined): FinalKind | null {
  const said = plain(label);
  return NAMES.find(([, pattern]) => pattern.test(said))?.[0] ?? null;
}

/** An amount of money, as a button, a total or a receipt writes it. */
const AMOUNT = /[₩$€£¥]\s*\d|\d[\d,.]*\s*(원|만원|천원|won|krw|usd|eur|円|元|块|달러)|(krw|usd|eur|jpy|cny)\s*\d/i;
export const saysAmount = (text: string): boolean => AMOUNT.test(text);

/** Acts whose English word is a verb alone, and those that are a noun as often ("Post history", "New post"). */
const VERBS = /^(pay|buy|check ?out|place|delete|remove|erase|send|submit|publish)$/;
const NOUNS = /^(purchase|post)$/;
/** What may stand after a noun that is meant as a verb. */
const OBJECTS = /^(now|it|this|all|to|for|as|a|an|the|my|your|and|&)$/;

const ASCII = /^[ -~]+$/;
/** The label's own words, marks at their edges and any amount, count or shortcut beside them ("결제 10,000원", "전송 ⌘↩", "Pay $10") left out. */
const wordsIn = (said: string): string[] =>
  said.replace(new RegExp(AMOUNT.source, "gi"), " ").split(" ").map((word) => word.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "")).filter((word) => /\p{L}/u.test(word));

/**
 * The act a control called `label` does, or null when the label only
 * mentions one and leads somewhere ("결제 내역", "게시판 목록", "삭제된 항목",
 * "Post history"). One rule for every kind of control, since the same words
 * lead to the same place from a button as from a link: Korean, Japanese and
 * Chinese say the act last ("메시지 삭제", "12,000원 결제"), English first
 * ("Delete message", "Pay $10") or last ("Confirm and pay").
 */
export function namedAct(label: string | undefined): FinalKind | null {
  const all = wordsIn(bare(label));
  if (all.length === 0) return null;
  if (all.every((word) => ASCII.test(word))) {
    const [first, next] = [all[0]!, all[1]];
    const last = all.at(-1)!;
    const does = VERBS.test(first) || /^check out$/.test(`${first} ${next}`) || (NOUNS.test(first) && (next === undefined || OBJECTS.test(next)));
    const ends = all.length > 1 && (VERBS.test(last) || last === "purchase" || /^check out$/.test(all.slice(-2).join(" ")));
    return does || ends ? namedIn(all.join(" ")) : null;
  }
  const last = all.filter((word) => !ASCII.test(word)).at(-1)!;
  const act = last.match(/(결제|구매|송금|이체|주문|삭제|지우기|보내기|보내줘|전송|제출|게시|발행|등록|支払う?|購入|決済|削除|送信|提出|投稿|支付|付款|购买|購買|下单|转账|删除|刪除|发送|發送|提交|发布|發佈)(する|します|하기)?$/);
  return act ? (act[1] === "주문" ? "pay" : namedIn(act[1])) : null;
}

/** What a label that only counts beside something written does there. */
export function namedBeside(label: string | undefined): FinalKind | null {
  const said = bare(label);
  return BESIDE.find(([, pattern]) => pattern.test(said))?.[0] ?? null;
}

export const saysYes = (label: string | undefined): boolean => YES.test(plain(label));

/** Whether `said` takes back or leaves open that a step was done: a failure, a wait, a no. */
export const saysNot = (said: readonly string[]): boolean => said.some((one) => NOT.test(plain(one)));

/** Whether a page's new words say a step of `kind` was done, and none of them takes that back. */
export const saysDone = (kind: FinalKind, said: readonly string[]): boolean => kind !== "step" && said.some((one) => DONE[kind].test(plain(one))) && !saysNot(said);
