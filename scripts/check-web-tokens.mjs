#!/usr/bin/env node
// Refuse a web source that writes a value the tokens do not own.
//
// `design/tokens.json` is the numeric and color authority (DESIGN_WORKFLOW.md):
// the generated `web/src/tokens.css` must be current, and a class or style in
// `web/src` must reach every color, size and radius through a token. Tailwind's
// own scales are literals too: `p-4` or `text-sm` is a number nobody chose in
// the token file, so the default numeric spacing and named text/radius sizes
// are refused along with arbitrary px and hex values.

import fs from 'node:fs';
import path from 'node:path';
import { ACCENTS, CSS, generate } from './gen-tokens.mjs';

const root = process.argv[2] ?? process.cwd();
const failures = [];

const generated = generate(root);
for (const [file, text] of [[CSS, generated.css], [ACCENTS, generated.ts]]) {
  const full = path.join(root, file);
  const current = fs.existsSync(full) ? fs.readFileSync(full, 'utf8') : '';
  if (current !== text) failures.push(`${file} is stale. Run \`node scripts/gen-tokens.mjs\`.`);
}

function walk(dir, acc = []) {
  if (!fs.existsSync(dir)) return acc;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory() && entry.name !== 'generated' && entry.name !== 'node_modules') {
      walk(full, acc);
    } else if (entry.isFile() && /\.(ts|tsx|css)$/.test(entry.name) && entry.name !== 'tokens.css' && !entry.name.endsWith('.test.ts')) {
      // A unit test's values are data about a stored value, not a style it draws.
      acc.push(full);
    }
  }
  return acc;
}

const SPACING = '(?:p|px|py|pt|pb|pl|pr|ps|pe|m|mx|my|mt|mb|ml|mr|ms|me|gap|gap-x|gap-y|w|h|size|min-w|min-h|max-w|max-h|top|left|right|bottom|start|end|inset|inset-x|inset-y|space-x|space-y|translate-x|translate-y|scroll-m|scroll-p|basis)';
// A leading `-` or a variant prefix still names the same utility; `0` and `px` are not scale values.
const DEFAULT_SCALE = new RegExp(`(?<![\\w-])-?${SPACING}-(?:[1-9][0-9]*(?:\\.5)?|0\\.5)(?![\\w./-])`);
const DEFAULT_TEXT = /(?<![\w-])text-(?:xs|sm|base|lg|xl|[2-9]xl)(?![\w-])/;
// A see-through fill already sits at its alpha; an opacity on it (`bg-accent/40`)
// multiplies that down to a few percent no one sees (DESIGN_GUIDE.md, Tokens at a glance).
const FILLS = Object.entries(generated.tokens).filter(([, token]) => token.type === 'fill').map(([name]) => name.slice(2));
const FILL_OPACITY = FILLS.length ? new RegExp(`(?<![\\w-])(?:bg|from|via|to|border|ring|outline|fill|stroke|text|shadow|divide)-(?:${FILLS.join('|')})/[0-9]+(?![\\w-])`) : null;
// The same in a stylesheet: a fill mixed toward transparent, or read back with a new alpha.
const FILL_MIX = FILLS.length ? new RegExp(`(?:color-mix\\([^;{}]*?|rgba?\\(from\\s+)var\\(--(?:${FILLS.join('|')})\\)`) : null;

// A container or media query condition takes a compiled length, never var():
// Tailwind drops the whole rule, so the class silently never applies.
const VAR_BREAKPOINT = /(?<![\w-])@?(?:min|max)-(?:\[(?:var|calc)\(|\(--)[^\s"'`]*/;

// `break-keep` carries its own overflow wrap (`web/src/index.css`), so keeping
// Korean words whole has one spelling: a wrap class beside it, or keep-all
// written by hand, is a second decision of the same thing. A markdown table
// column alone keeps words whole without the wrap, since it scrolls instead.
const KEEP_LITERAL = /"[^"\n]*"|'[^'\n]*'|`[^`\n]*`/g;
const KEEP = /(?:^|\s)break-keep(?=\s|$)/;
const KEEP_WRAP = /(?:^|\s)(?:break-words|wrap-anywhere|wrap-break-word|\[overflow-wrap:[^\]\s]+\])(?=\s|$)/;
const KEEP_BY_HAND = /\[word-break:keep-all\]|(?<![\w-]):break-keep(?![\w-])/;
const KEEP_BY_HAND_ALLOWED = new Set(['web/src/mobile/markdown.tsx']);

const files = walk(path.join(root, 'web/src'));
for (const file of files) {
  const source = fs.readFileSync(file, 'utf8');
  const rel = path.relative(root, file);
  if (/\[#[0-9A-Fa-f]{3,8}\]/.test(source)) failures.push(`${rel}: Tailwind arbitrary color`);
  if (/\[[0-9.]+px\]/.test(source)) failures.push(`${rel}: Tailwind arbitrary px`);
  if (/style=\{\{[^}]*?(?:background|color|border)/.test(source)) failures.push(`${rel}: inline color style`);
  // A literal outside a class reaches the page too: a CodeMirror theme object,
  // a style string, or another stylesheet. tokens.css is not walked.
  if (/#[0-9A-Fa-f]{3,8}\b/.test(source)) failures.push(`${rel}: hex color literal`);
  if (/\b(?:rgb|hsl)a?\(/.test(source)) failures.push(`${rel}: rgb/hsl color literal`);
  const px = /\b[0-9]+(?:\.[0-9]+)?px\b/.exec(source);
  if (px) failures.push(`${rel}: px literal \`${px[0]}\`; use a --size-* or --spacing-* token`);
  const scale = DEFAULT_SCALE.exec(source);
  if (scale) failures.push(`${rel}: Tailwind default scale \`${scale[0]}\`; use a --spacing-* or --size-* token`);
  const text = DEFAULT_TEXT.exec(source);
  if (text) failures.push(`${rel}: Tailwind default text size \`${text[0]}\`; use a --text-* token`);
  const faded = FILL_OPACITY?.exec(source) ?? FILL_MIX?.exec(source);
  if (faded) failures.push(`${rel}: opacity on a see-through fill \`${faded[0]}\`; use the fill itself, or another fill token`);
  // A modal drawn on --dialog marks itself, or a menu opened in it draws the modal's own step (DESIGN_GUIDE.md, Surfaces).
  if (/role="dialog"/.test(source) && /(?<![\w-])bg-dialog(?![\w-])/.test(source) && !(/<ModalSurface>/.test(source) && /data-modal-surface/.test(source))) {
    failures.push(`${rel}: a modal on bg-dialog outside ModalSurface; wrap it in <ModalSurface> and mark it data-modal-surface, or build it from Dialog`);
  }
  const paired = source.match(KEEP_LITERAL)?.find((literal) => KEEP.test(literal.slice(1, -1)) && KEEP_WRAP.test(literal.slice(1, -1)));
  if (paired) failures.push(`${rel}: a wrap class beside break-keep \`${paired}\`; break-keep already breaks a run that would overflow (index.css)`);
  const byHand = KEEP_BY_HAND.exec(source);
  if (byHand && !KEEP_BY_HAND_ALLOWED.has(rel.split(path.sep).join('/'))) failures.push(`${rel}: \`${byHand[0]}\`; write break-keep, the one spelling of keeping Korean words whole`);
  // The spacing scale's `none` (0) takes Tailwind's `none` keyword in a size cap, so `max-w-none` is a cap of 0, never
  // no cap: a hint drawn with it was a bare 16 px bubble its words spilled out of (operator report 2026-12-18).
  const capped = /(?<![\w-])max-[wh]-none(?![\w-])/.exec(source);
  if (capped) failures.push(`${rel}: \`${capped[0]}\` is a cap of 0 here, since the spacing token \`none\` takes the keyword; use max-w-max, max-w-full or a --size-* token`);
  const breakpoint = VAR_BREAKPOINT.exec(source);
  if (breakpoint) failures.push(`${rel}: query variant on a custom property \`${breakpoint[0]}\` never applies; add a variant to scripts/gen-tokens.mjs, as pane-wide is`);
}

if (failures.length) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log('web token contract ok');
