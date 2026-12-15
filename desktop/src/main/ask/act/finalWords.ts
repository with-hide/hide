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

/** Words beside a new line that say it did not go, or still goes: any of them leaves it not known. */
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
/** Every amount in `text`, as it is written there. */
const amountsIn = (text: string): string[] => [...text.matchAll(new RegExp(AMOUNT.source, "gi"))].map((match) => match[0]);
/** The one amount an approval is for: the button's own, else the only one beside it; none where several could be meant. */
export function amountFor(label: string, about: string): string[] {
  const found = new Set(saysAmount(label) ? amountsIn(label) : amountsIn(about));
  return found.size === 1 ? [...found] : [];
}

/** Acts whose English word is a verb alone, and those that are a noun as often ("Post history", "New post"). */
const VERBS = /^(pay|buy|check ?out|place|delete|remove|erase|send|submit|publish)$/;
const NOUNS = /^(purchase|post)$/;
/** What such a noun leads to when one of these ends the label; with anything else after it, it is the verb ("Post comment"). */
const PLACES = /^(history|list|lists|settings?|options?|details?|office|card|board|status|method|methods|type|types|id|number|numbers|code|page|pages|archive|log|logs|info|information|preview|views?|stats|statistics|insights|activity|order|orders|내역|목록|기록|설정|정보)$/;

const ASCII = /^[ -~]+$/;
/** The label's own words, marks at their edges and any amount, count or shortcut beside them ("결제 10,000원", "전송 ⌘↩", "Pay $10") left out. */
const wordsIn = (said: string): string[] =>
  said.replace(new RegExp(AMOUNT.source, "gi"), " ").split(" ").map((word) => word.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "")).filter((word) => /\p{L}/u.test(word));

/**
 * The act a control called `label` does, or null when the label only
 * mentions one and leads somewhere ("결제 내역", "게시판 목록", "삭제된 항목",
 * "Post history"). One rule for every kind of control, since the same words
 * lead to the same place from a button as from a link: English says the act
 * first ("Delete message", "Pay $10", "Send to 김하나") or last ("Confirm and
 * pay"), Korean, Japanese and Chinese say it last ("메시지 삭제", "12,000원
 * 결제"), whatever language the rest is in.
 */
export function namedAct(label: string | undefined): FinalKind | null {
  const all = wordsIn(bare(label));
  if (all.length === 0) return null;
  const first = all[0]!;
  const end = all.at(-1)!;
  const ends = all.length > 1 && (VERBS.test(end) || end === "purchase");
  if (VERBS.test(first) || (NOUNS.test(first) && !(all.length > 1 && PLACES.test(end)))) return namedIn(first) ?? namedIn(all.join(" "));
  if (ends) return namedIn(end);
  if (/^check out( |$)|(^| )check out$/.test(all.join(" "))) return "pay";
  const act = all.filter((word) => !ASCII.test(word)).at(-1)?.match(/(결제|구매|송금|이체|주문|삭제|지우기|보내기|보내줘|전송|제출|게시|발행|등록|支払う?|購入|決済|削除|送信|提出|投稿|支付|付款|购买|購買|下单|转账|删除|刪除|发送|發送|提交|发布|發佈)(する|します|하기)?$/);
  return act ? (act[1] === "주문" ? "pay" : namedIn(act[1])) : null;
}

/** Keys a label or a description may name, which say nothing of what is done. */
const KEYS = /^(ctrl|control|cmd|command|alt|option|opt|shift|meta|win|enter|return|space|tab|esc|escape|delete|backspace|[a-z0-9]|f\d{1,2}|[⌘⌃⌥⇧↩⏎⌫]+[a-z0-9]?)$/;
/** Whether `label` is only keys ("Ctrl+Enter", "⌘↩", "Return"); a lone letter is a name ("B"). */
export function isShortcut(label: string | undefined): boolean {
  const parts = plain(label).split(/[\s+()-]+/).filter(Boolean);
  return parts.every((part) => KEYS.test(part)) && parts.some((part) => /^(enter|return)$|[⌘⌃⌥⇧↩⏎]/.test(part) || (parts.length > 1 && /^(ctrl|control|cmd|command|alt|option|opt|shift|meta|win)$/.test(part)));
}

/** What a label that only counts beside something written does there. */
export function namedBeside(label: string | undefined): FinalKind | null {
  const said = bare(label).replace(/^(reply|answer|comment) .*$/, (all, act: string) => (PLACES.test(all.split(" ").at(-1)!) ? all : act));
  return BESIDE.find(([, pattern]) => pattern.test(said))?.[0] ?? null;
}

/** What an app's own "are you sure" is made of, word by word, and nothing that names a thing: what it deletes, whom it sends to, how much. */
const REASKS: readonly RegExp[] = [
  /^(정말|정말로|진짜|이|해당|선택한|이대로|영구적으로|영구히|완전히|다시|후|후에는|한번|번|수|을|를|은|는|가|의|것)$/,
  /^(항목|파일|메시지|메세지|대화|글|사진|작업|내용|동작|삭제|결제|전송|제출|게시|등록|주문|확인|알림)(을|를|이|가|은|는|의|도|에|후|후에는)?$/,
  /^(삭제|결제|전송|제출|게시|등록|주문|진행|계속|복구|취소|확인)(하면|하기|하는|하시겠\S*|하겠\S*|하려면|할까요|할|한|합니다|해요|해도|됩니다|되며|되면|돼요|된)$/,
  /^(할까요|하시겠습니까|하시겠어요|보낼까요|보내시겠\S*|보내면|지울까요|지우시겠\S*|지우면|되돌릴|되돌리기|없습니다|없어요|없고|없으며|됩니다|돼요)$/,
  /^(are|you|sure|want|wish|like|would|to|do|really|delete|deleting|remove|removing|erase|send|sending|submit|pay|post|publish|this|the|that|item|file|message|photo|order|payment|entry|conversation|it|cannot|can|can't|not|be|undone|undo|reversed|recovered|restored|action|is|will|permanently|permanent|forever|deleted|removed|sent|continue|proceed|confirm|and|or|selected|once|again|a|an|if|from|here|please|warning|s|t|won|won't)$/,
];
/** The same for languages that put no space between words: what is left once these are taken out names something. */
const REASKS_JOINED = /本当に|この|その|選択した|項目|ファイル|メッセージ|写真|操作|削除|送信|支払い?|購入|提出|投稿|実行|確認|しても?|よろしいです|しますか?|ですか|元に戻せません|取り消せません|できません|[をはがもか]|确定|確定|确认|確認|是否|删除|刪除|发送|發送|支付|付款|提交|发布|發佈|这个|這個|[此该該这這]|项目|項目|文件|照片|消息|信息|无法|無法|不能|不可|撤销|撤銷|恢复|恢復|永久|[要将將被后後吗嗎]/g;
const PARTICLE = "(?:을|를|이|가|은|는|의|에|에게|께|로|으로|님|님을|님에게)?";

/**
 * Whether `said`, the words of a dialog, only asks again about what was
 * confirmed: with `told` (names and amounts the operator saw) taken out,
 * every word left is one such a question is made of. Any other word may name
 * another thing, so this lists what may stand there and never what may not.
 */
export function onlyReasks(said: string, told: readonly string[]): boolean {
  const escaped = (text: string): string => plain(text).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const left = [...told].filter((one) => /[\p{L}\p{N}]/u.test(one)).sort((a, b) => b.length - a.length)
    .reduce((text, one) => text.replace(new RegExp(`(?<![\\p{L}\\p{N}]|\\p{N}[.,])${escaped(one)}${PARTICLE}(?![\\p{L}\\p{N}]|[.,]\\p{N})`, "gu"), " "), plain(said).replace(/’/g, "'"));
  return left.split(/[^\p{L}\p{N}']+/u).map((word) => word.replace(/^'+|'+$/g, "")).filter(Boolean)
    .every((word) => REASKS.some((known) => known.test(word)) || (!ASCII.test(word) && !/\p{Script=Hangul}/u.test(word) && word.replace(REASKS_JOINED, "") === ""));
}

export const saysYes = (label: string | undefined): boolean => YES.test(plain(label));

/** Whether `said` takes back or leaves open that a step was done: a failure, a wait, a no. */
export const saysNot = (said: readonly string[]): boolean => said.some((one) => NOT.test(plain(one)));
