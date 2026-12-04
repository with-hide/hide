#!/usr/bin/env node
// The lines each test of a Playwright spec spans, for the repeat lane's known flaky tests.
//
//   node web/scripts/e2e-test-lines.mjs <spec>...   print {"<spec>": [[start, end], ...]} as JSON
//
// A test is a `test(...)` call, or a `test.only`, `test.skip`, `test.fixme` or `test.fail` call
// given its body, at any depth, a loop's included; its lines run from the line its call starts on,
// the line `playwright test --list` names it by, to the line its call closes on, one-based.
// `scripts/ci-repeat.py` (`leave_out_known_flaky_web`) asks whether a pull request changed one of
// those lines: a known flaky test whose own lines it did not change is left out of its repeat.
// TypeScript is resolved from the web package, which owns the specs.
import fs from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const ts = createRequire(new URL("../package.json", import.meta.url))("typescript");
// The modifiers that declare a test when given its body; `test.skip(condition, reason)` inside a
// test, `test.describe`, the hooks and `test.step` declare none.
const MODIFIERS = new Set(["only", "skip", "fixme", "fail"]);

function declares(node) {
  if (!ts.isCallExpression(node)) return false;
  const callee = node.expression;
  const named = ts.isIdentifier(callee)
    ? callee.text === "test"
    : ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.expression)
      && callee.expression.text === "test" && MODIFIERS.has(callee.name.text);
  const body = node.arguments.at(-1);
  return named && node.arguments.length >= 2 && body !== undefined
    && (ts.isArrowFunction(body) || ts.isFunctionExpression(body));
}

/** Each test's `[start, end]` lines in a spec's text, in the order the calls start. */
export function testLines(text, name = "spec.ts") {
  const source = ts.createSourceFile(name, text, ts.ScriptTarget.Latest, true);
  const line = (position) => source.getLineAndCharacterOfPosition(position).line + 1;
  const found = [];
  const visit = (node) => {
    if (declares(node)) found.push([line(node.getStart()), line(node.getEnd())]);
    ts.forEachChild(node, visit);
  };
  visit(source);
  return found;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === fs.realpathSync(process.argv[1])) {
  const files = process.argv.slice(2);
  if (!files.length) {
    console.error("usage: e2e-test-lines.mjs <spec>...");
    process.exit(2);
  }
  const spans = Object.fromEntries(files.map((file) => [file, testLines(fs.readFileSync(file, "utf8"), file)]));
  process.stdout.write(`${JSON.stringify(spans)}\n`);
}
