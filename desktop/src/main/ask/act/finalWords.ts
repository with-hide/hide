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
  ["submit", words("submit|post|publish", "제출|게시|발행|(^| )등록(하기)?$|提出|投稿|提交|发布|發佈")],
];

/** A label that could mean anything, or that opens something where nothing is written: beside something written it sends or submits that. */
const BESIDE: readonly (readonly [FinalKind, RegExp])[] = [
  ["send", /^(reply|answer|comment|답장|답글|댓글|댓글 ?달기|返信|コメント|回复|回覆|评论)$/],
  ["submit", /^(register|sign ?up|apply|confirm|done|ok|okay|yes|go|등록|등록 ?완료|작성 ?완료|올리기|확인|완료|신청|접수|가입|회원 ?가입|예약|예|네|登録|申し込む|確認|完了|はい|注册|确定|確定|确认|完成|是)$/],
];

/** A label that says yes to what a dialog asks. */
const YES = /^(ok|okay|yes|confirm|continue|proceed|확인|예|네|계속|계속하기|はい|確認|続ける|是|确定|確定|确认|继续)$/;

/** A page's own words that it took what was sent, and that it did not. */
const TAKEN = words("received|submitted|sent|posted|published|paid|deleted|removed|success|successful|successfully|thank you|thanks|complete|completed", "완료|접수|제출(되|했|됐)|등록(되|했|됐)|전송(되|했|됐)|게시(되|했|됐)|삭제(되|했|됐)|결제(되|했|됐)|보냈|감사합니다|받았|完了|受け付け|送信しました|ありがとう|成功|已发送|已提交|已收到|感谢");
const FAILED = words("error|fail|failed|failure|invalid|required|try again|not (sent|submitted|received|saved|posted|complete)|could not|unable|denied|pending", "오류|실패|못했|못 했|않았|않습|없습니다|다시 시도|입력해|필수|대기|エラー|失敗|できません|もう一度|错误|失败|重试|无法");

export const plain = (label: string | undefined): string => (label ?? "").replace(/[\u200b\ufeff]/g, "").replace(/\s+/g, " ").trim().toLowerCase();

/** A label alone, without the shortcut a button adds to it and the ending Korean puts after the act. */
const bare = (label: string | undefined): string => plain(label).replace(/\s*\([^)]*\)$/, "").replace(/(하기|합니다)$/, "").trim();

/** The act `label` names anywhere in it. */
export function namedIn(label: string | undefined): FinalKind | null {
  const said = plain(label);
  return NAMES.find(([, pattern]) => pattern.test(said))?.[0] ?? null;
}

/**
 * The act `label` is, with nothing else in it but whose or which ("메시지
 * 삭제", "선택 삭제"): a link called "결제 내역" or "삭제된 항목" names the
 * act and goes to a page.
 */
export function namedAlone(label: string | undefined): FinalKind | null {
  const said = bare(label);
  const kind = namedIn(said) ?? namedIn(plain(label));
  if (!kind) return null;
  const last = said.split(" ").at(-1) ?? "";
  const first = said.split(" ")[0] ?? "";
  const alone = /^[a-z ]+$/.test(said) ? namedIn(first) === kind : /(결제|구매|송금|이체|주문|삭제|지우기|보내기|전송|제출|게시|발행|支払う?|購入|決済|削除|送信|提出|投稿|支付|付款|购买|購買|下单|转账|删除|刪除|发送|發送|提交|发布|發佈)$/.test(last);
  return alone ? kind : null;
}

/** What a label that only counts beside something written does there. */
export function namedBeside(label: string | undefined): FinalKind | null {
  const said = bare(label);
  return BESIDE.find(([, pattern]) => pattern.test(said))?.[0] ?? null;
}

export const saysYes = (label: string | undefined): boolean => YES.test(plain(label));

/** Whether a page's new words say it took what was sent; words that also say it did not never do. */
export const saysTaken = (said: readonly string[]): boolean => said.some((one) => TAKEN.test(plain(one))) && !said.some((one) => FAILED.test(plain(one)));
