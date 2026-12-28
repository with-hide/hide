// How a script of Hide's that is JavaScript asks its helper, one text in each of them
// (`src/plugin/helper_call.js`): a program of its own for every question, started with no shell, which ends within the
// question's limit and answers one JSON object. Nothing here throws, whatever becomes of it.
const OUTPUT_LIMIT = 64 * 1024;
// Far inside the helper's 256 KiB input, so a pasted log never costs a prompt its letters.
const PROMPT_TEXT_LIMIT = 32 * 1024;
// Questions in flight at once in one script.
const RUNNING_LIMIT = 16;
// Any spelling of the reminder tag the model reads as one, opening or closing.
const REMINDER_TAG = /<(\s*\/?\s*system-reminder)/gi;

function helperPresent() {
  try {
    return statSync(HELPER).isFile();
  } catch {
    return false;
  }
}

/** `promise`, or null once `budgetMs` passed or it failed. */
function withBudget(promise, budgetMs) {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, Math.max(0, budgetMs), null);
    const settle = (value) => {
      clearTimeout(timer);
      resolve(value);
    };
    Promise.resolve(promise).then(settle, () => settle(null));
  });
}

/** The start of a prompt, enough for Memory's retrieval, cut where JSON can still carry it. */
function clip(text) {
  if (typeof text !== "string") return "";
  // A lone surrogate anywhere would make the JSON the helper reads invalid.
  if (typeof text.toWellFormed === "function") text = text.toWellFormed();
  if (text.length <= PROMPT_TEXT_LIMIT) return text;
  const end = PROMPT_TEXT_LIMIT - (/[\uD800-\uDBFF]/.test(text[PROMPT_TEXT_LIMIT - 1]) ? 1 : 0);
  return text.slice(0, end);
}

/** `text` with no reminder tag of its own, so it cannot close Hide's. */
const safe = (text) => text.replace(REMINDER_TAG, "<\u200b$1");
const reminder = (text) => `<system-reminder>\n${safe(text)}\n</system-reminder>`;

/**
 * The helper's answer to `agent`'s question, or null when it failed, ran out of time or said nothing usable. `asker`
 * holds the helpers at work (`running`) and how many questions got no answer since the last that did (`lost`), which
 * reaches Hide's diagnostic through the next one. `env` is the helper's environment, this process's where none is given.
 */
function askHelper(asker, agent, operation, input, budgetMs, env) {
  if (asker.running.size >= RUNNING_LIMIT) {
    asker.lost += 1;
    return Promise.resolve(null);
  }
  const lost = asker.lost;
  asker.lost = 0;
  return new Promise((resolve) => {
    let child, timer;
    let size = 0;
    let settled = false;
    const chunks = [];
    const finish = (output) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      asker.running.delete(child);
      let answer = null;
      try {
        answer = JSON.parse(output);
      } catch {}
      if (answer === null || typeof answer !== "object" || Array.isArray(answer)) {
        answer = null;
        asker.lost += 1 + lost;
      }
      resolve(answer);
    };
    const giveUp = () => {
      // A helper that never started has nothing to end.
      try {
        child.kill("SIGKILL");
      } catch {}
      finish();
    };
    try {
      child = spawn(HELPER, [agent, operation, ...ROUTE], { stdio: ["pipe", "pipe", "ignore"], env, windowsHide: true });
      child.hideOperation = operation;
      asker.running.add(child);
      timer = setTimeout(giveUp, Math.max(0, budgetMs));
      child.on("error", giveUp);
      child.stdout.on("error", giveUp);
      child.stdout.on("data", (chunk) => {
        size += chunk.length;
        if (size > OUTPUT_LIMIT) giveUp();
        else chunks.push(chunk);
      });
      child.on("close", (code) => finish(code === 0 ? Buffer.concat(chunks).toString("utf8") : undefined));
      child.stdin.on("error", () => {});
      child.stdin.end(JSON.stringify({ ...input, version: VERSION, ...(lost > 0 ? { lost } : {}) }));
    } catch {
      giveUp();
    }
  });
}
