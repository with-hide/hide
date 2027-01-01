import { expect, it } from "vitest";
import { fileWords, pickWords } from "./deskComposer";
import { enterFolder, startMentionAt, startMentionFiles } from "./startMentions";

const files = ["README.md", "src/login.ts", "src/lib/login.test.ts", "src/logo.svg", "src/lib/utils.ts", "docs/help pages/user guide.md"].map((relative_path) => ({ relative_path }));
const paths = (query: string) => startMentionFiles(files, query).map((file) => file.relative_path);

it("lists each root child once, searches names anywhere and filters only direct children after a slash", () => {
  expect(paths("")).toEqual(["src/", "docs/", "README.md"]);
  expect(paths("lib")).toEqual(["src/lib/"]);
  expect(paths("login")).toEqual(["src/login.ts", "src/lib/login.test.ts"]);
  expect(paths("src/")).toEqual(["src/lib/", "src/login.ts", "src/logo.svg"]);
  expect(paths("src/lo")).toEqual(["src/login.ts", "src/logo.svg"]);
  expect(paths("src/lib/")).toEqual(["src/lib/login.test.ts", "src/lib/utils.ts"]);
});

it("does not search outside the checkout or offer invalid index rows", () => {
  for (const text of ["me@host", "/help", "@../", "@~/", "@/tmp", "@C:/", "@C:\\", "@src/../", "@src//", '@"../']) {
    expect(startMentionAt(text, text.length), text).toBeNull();
  }
  expect(startMentionFiles(["/tmp/x", "../x", "src/../../x", ".git/HEAD", "C:\\x"].map((relative_path) => ({ relative_path })), "")).toEqual([]);
});

it("enters a folder with spaces at the caret and finishes only that mention", () => {
  const text = "@src/ 와 @help 확인";
  const at = startMentionAt(text, text.indexOf(" 확인"))!;
  const folder = startMentionFiles(files, at.search)[0]!;
  expect(fileWords(folder)).toBe('@"docs/help pages/"');
  const entered = enterFolder(text, at, folder);
  const next = startMentionAt(entered.text, entered.caret)!;
  expect(next.search).toBe("docs/help pages/");
  const picked = pickWords(entered.text, next, fileWords(startMentionFiles(files, next.search)[0]!));
  expect(picked.text).toBe('@src/ 와 @"docs/help pages/user guide.md" 확인');
  expect(picked.caret).toBe(picked.text.indexOf("확인"));
});
