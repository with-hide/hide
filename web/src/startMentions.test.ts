import { expect, it } from "vitest";
import { fileWords, pickWords } from "./deskComposer";
import { enterFolder, startMentionAt, isStartPath } from "./startMentions";

it("does not search outside the checkout or offer invalid index rows", () => {
  for (const text of ["me@host", "/help", "@../", "@~/", "@/tmp", "@C:/", "@C:\\", "@src/../", "@src//", '@"../']) {
    expect(startMentionAt(text, text.length), text).toBeNull();
  }
  expect(["/tmp/x", "../x", "src/../../x", ".git/HEAD", "C:\\x"].map((relative_path) => ({ relative_path })).filter(isStartPath)).toEqual([]);
});

it("enters a folder with spaces at the caret and finishes only that mention", () => {
  const text = "@src/ 와 @help 확인";
  const at = startMentionAt(text, text.indexOf(" 확인"))!;
  const folder = { relative_path: "docs/help pages/" };
  expect(fileWords(folder)).toBe('@"docs/help pages/"');
  const entered = enterFolder(text, at, folder);
  expect(entered.text).toBe('@src/ 와 @"docs/help pages/" 확인');
  expect(startMentionAt(entered.text, entered.caret + 1)).toBeNull();
  const next = startMentionAt(entered.text, entered.caret)!;
  expect(next.search).toBe("docs/help pages/");
  const narrowed = entered.text.replace(" 확인", "us 확인");
  const query = startMentionAt(narrowed, entered.caret + 2)!;
  expect(query.search).toBe("docs/help pages/us");
  const picked = pickWords(narrowed, query, fileWords({ relative_path: "docs/help pages/user guide.md" }));
  expect(picked.text).toBe('@src/ 와 @"docs/help pages/user guide.md" 확인');
  expect(picked.caret).toBe(picked.text.indexOf("확인"));
});
