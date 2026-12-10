// Proves each docs part holds one still picture under reduced motion: it loads every part id in the built
// `docs-embed-dist`, waits until it is drawn, takes a picture, lets 120 seconds of page time pass (Playwright's fake
// clock fires every timer due in that span), takes another, and fails unless the two are byte-identical. A control run
// of the task-row without reduced motion must change, so a check that cannot see motion cannot pass.
//
//   pnpm --dir web build:docs-embed && node web/src/docs/check-still.mjs
//
// It needs the browser the web e2e lane installs (`bash scripts/verify-web.sh web playwright-install`); without it
// the script fails and says so. `scripts/docs/check-all.mjs` runs it after the embed build, and the docs lane installs it first.
/* global console, URL, document */
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { launchChromium, serveDirectory } from "../../../scripts/docs/browser.mjs";
import { NOW } from "./now.ts";
import { PART_STATES, PARTS } from "./parts.ts";

const web = fileURLToPath(new URL("../../", import.meta.url));
const dist = join(web, "docs-embed-dist");
if (!existsSync(join(dist, "docs-embed.html"))) throw new Error(`${dist} is missing: run \`pnpm --dir web build:docs-embed\` first`);
const { base: origin, close } = await serveDirectory(dist);
const base = `${origin}/docs-embed.html`;

const SPAN_MS = 120_000;
// Taller than every part: a full-page picture of a page taller than its viewport is taken through a one-pixel
// viewport for a moment, and the map's frame, which only ever grows, keeps the height it needed there.
const VIEWPORT = { width: 800, height: 1600 };
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex").slice(0, 12);

async function twoPictures(browser, part, theme, reducedMotion) {
  const context = await browser.newContext({ viewport: VIEWPORT, reducedMotion: reducedMotion ? "reduce" : "no-preference" });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  // The page's clock starts at the instant the fixtures are written for, so an elapsed time that did tick would show.
  await page.clock.install({ time: NOW });
  await page.goto(`${base}?part=${part}&theme=${theme}&lang=en`);
  await page.waitForSelector("[data-docs-part]");
  // A map is drawn once it has its placed layout: it first stands in plain columns and takes the layout when the
  // layout worker answers, in the page's real time, which the fake clock does not hold. The e2e lane waits for the same.
  await page.waitForFunction(() => [...document.querySelectorAll("[data-dependency-graph]")].every((graph) => graph.getAttribute("data-dependency-layout") === "layered")).catch((cause) => {
    throw new Error(`${part} ${theme} was never drawn: a map in it stayed in plain columns, so its layout was refused or never answered`, { cause });
  });
  // An editor's language pack arrives by a dynamic import and the page's fonts by their own loads, both in the page's
  // real time, which the fake clock does not hold either: on a slow runner the first picture was taken before the
  // highlighting came, and the two pictures differed (view-slot dark, #3860). Wait for both before any picture.
  await page.waitForFunction(() => [...document.querySelectorAll("[data-editor-codemirror]")].every((editor) => editor.getAttribute("data-editor-language") === "ready")).catch((cause) => {
    throw new Error(`${part} ${theme} was never drawn: an editor in it never had its language in place`, { cause });
  });
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  await page.clock.runFor(1500);
  const tall = await page.evaluate(() => document.documentElement.scrollHeight);
  if (tall > VIEWPORT.height) throw new Error(`${part} ${theme} is ${tall} px tall, past the ${VIEWPORT.height} px viewport its pictures need`);
  const first = await page.screenshot({ fullPage: true });
  await page.clock.runFor(SPAN_MS);
  const second = await page.screenshot({ fullPage: true });
  await context.close();
  return { first: digest(first), second: digest(second), errors };
}

const browser = await launchChromium("check-still");
const failures = [];
try {
  for (const part of PARTS) {
    for (const theme of ["dark", "light"]) {
      const { first, second, errors } = await twoPictures(browser, part, theme, true);
      const still = first === second && errors.length === 0;
      console.log(`${still ? "ok  " : "FAIL"} ${part.padEnd(14)} ${theme.padEnd(5)} ${first} ${second}${errors.length ? ` errors: ${errors.join(" | ")}` : ""}`);
      if (!still) failures.push(`${part} ${theme}`);
    }
  }
  const control = await twoPictures(browser, "task-row", "dark", false);
  console.log(`${control.first !== control.second ? "ok  " : "FAIL"} control: task-row with motion changes ${control.first} ${control.second}`);
  if (control.first === control.second) failures.push("control: the animated task-row did not change, so this check sees no motion");
  if (PARTS.length !== Object.keys(PART_STATES).length) failures.push("part list drifted");
} finally {
  await browser.close();
  await close();
}
if (failures.length > 0) throw new Error(`Not still: ${failures.join("; ")}`);
console.log(`all ${PARTS.length} parts are byte-identical ${SPAN_MS / 1000} s apart under reduced motion`);
