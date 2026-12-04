#!/usr/bin/env node
// Which calls of a Playwright spec declare a test, and the lines each spans: the one reader of it.
//
//   node web/scripts/e2e-test-lines.mjs <spec>...   print {"<spec>": [[start, end], ...]} as JSON
//
// A test is a `test(...)` call, or a `test.only`, `test.skip`, `test.fixme` or `test.fail` call
// given its body, at any depth, a loop's included; its lines run from the line its call starts on,
// the line `playwright test --list` names it by, to the line its call closes on, one-based.
// `testCalls` is the walk; two callers read it:
// - `scripts/ci-repeat.py` (`leave_out_known_flaky_web`) runs this file and asks whether a pull
//   request changed one of a test's lines: a known flaky test whose own lines it did not change
//   is left out of its repeat. TypeScript is resolved from the web package, which owns the specs.
// - `check-e2e-test-size.mjs` (web and desktop lint) measures the calls it returns with the
//   TypeScript of the package it runs from.
import fs from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

// The modifiers that declare a test when given its body; `test.skip(condition, reason)` inside a
// test, `test.describe`, the hooks and `test.step` declare none.
const MODIFIERS = new Set(["only", "skip", "fixme", "fail"]);

/**
 * Each call of a parsed spec that declares a test, in the order the calls start:
 * `{ call, modifier, start, end }`, `modifier` null for a bare `test(...)`, and `start` and `end`
 * one-based lines. `ts` is the caller's TypeScript and `source` its `ts.SourceFile`.
 */
export function testCalls(ts, source) {
  const line = (position) => source.getLineAndCharacterOfPosition(position).line + 1;
  const found = [];
  const visit = (node) => {
    if (ts.isCallExpression(node) && node.arguments.length >= 2) {
      const callee = node.expression;
      const modifier = ts.isIdentifier(callee)
        ? callee.text === "test" ? null : undefined
        : ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.expression) && callee.expression.text === "test"
          && MODIFIERS.has(callee.name.text) ? callee.name.text : undefined;
      const body = node.arguments.at(-1);
      if (modifier !== undefined && (ts.isArrowFunction(body) || ts.isFunctionExpression(body))) {
        found.push({ call: node, modifier, start: line(node.getStart()), end: line(node.getEnd()) });
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return found;
}

/** Each test's `[start, end]` lines in a spec's text, read with the web package's TypeScript. */
export function testLines(text, name = "spec.ts") {
  const ts = createRequire(new URL("../package.json", import.meta.url))("typescript");
  const source = ts.createSourceFile(name, text, ts.ScriptTarget.Latest, true);
  return testCalls(ts, source).map(({ start, end }) => [start, end]);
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
