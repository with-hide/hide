// A name as a Korean sentence carries it: the particle after it turns on its last sound (`마케팅이`, `운영이`, `리뷰가`), which a
// catalog string cannot know (docs/LOCALIZATION.md, Writing the copy), so the name is inserted with its particle already
// on it. The other languages take the name alone.

/** The last sound of `name` ends in a consonant, as a Korean reader says it: a Hangul syllable's own, a digit's and a Latin letter's by how it is read. */
function closed(name: string): boolean {
  const last = [...name.trim()].at(-1) ?? "";
  const code = last.codePointAt(0)! - 0xac00;
  if (code >= 0 && code < 11_172) return code % 28 !== 0;
  return /[013678lmn]/iu.test(last);
}

/** The last sound is a final ㄹ: a Hangul syllable's, or 1, 7, 8 and l as they are read. */
function endsInL(name: string): boolean {
  const last = [...name.trim()].at(-1) ?? "";
  const code = last.codePointAt(0)! - 0xac00;
  return code >= 0 && code < 11_172 ? code % 28 === 8 : /[178l]/iu.test(last);
}

const PARTICLE = { subject: ["이", "가"], object: ["을", "를"], with: ["과", "와"], toward: ["으로", "로"], if: ["이면", "면"] } as const;

/** `name` with the particle `role` takes after it in Korean; the name alone in any other language. */
export function withParticle(name: string, role: keyof typeof PARTICLE, language: string): string {
  if (!language.startsWith("ko")) return name;
  const [after, open] = PARTICLE[role];
  // A condition already written as an if (`PR이 머지되면`) takes none.
  if (role === "if" && name.trimEnd().endsWith(open)) return name;
  // `로` follows a final ㄹ too (`서울로`, `Pixel로`).
  return `${name}${closed(name) && !(role === "toward" && endsInL(name)) ? after : open}`;
}
