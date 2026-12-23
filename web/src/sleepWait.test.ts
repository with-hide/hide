// PRD core-wait D-15, B18: the line under a sleeping agent's row while it waits.
import { expect, it } from "vitest";
import { initializeInterfaceI18n } from "./i18n/instance";
import { sleepWaitWords } from "./sleepWait";
import type { SleepWait } from "./snapshot";

const t = () => initializeInterfaceI18n("ko").t;
const hour = 3_600_000;
const now = 1_000 * hour;

it("names what a sleeping agent waits on as its code host writes a pull request, with the hours left under a day", () => {
  expect(sleepWaitWords({ target: { ci: 1232 }, until_unix_ms: now + 5 * hour - 60_000, reference: { label: "!1232", url: "https://gitlab.com/a/b/-/merge_requests/1232", repository: { host: "", authority: "", path: "" }, number: 0, key: "", checks_url: "", files_url: "" } }, now, t())).toBe("!1232 CI 기다림 · 5시간 남음");
  expect(sleepWaitWords({ target: { pr: 7 }, until_unix_ms: now + 3 * 24 * hour }, now, t())).toBe("#7 머지 기다림");
  expect(sleepWaitWords({ target: { mission: "mission-91" }, until_unix_ms: now + 3 * 24 * hour }, now, t())).toBe("mission-91 끝남 기다림");
  expect(sleepWaitWords({ target: { node: { mission: "mission-91", node: "gitlab-write" } }, until_unix_ms: now + 3 * 24 * hour }, now, t())).toBe("mission-91 · gitlab-write 기다림");
  expect(sleepWaitWords({ target: { branch: "feat/x" }, until_unix_ms: now - 1 }, now, t())).toBe("feat/x main 반영 기다림");
});

it("names a wait on free memory, and says when its machine's memory cannot be read (mission-151)", () => {
  expect(sleepWaitWords({ target: { memory: true }, until_unix_ms: now + 3 * 24 * hour }, now, t())).toBe("메모리 여유 기다림");
  expect(sleepWaitWords({ target: { memory: true }, until_unix_ms: now + 2 * hour, unread: "level" }, now, t())).toBe("메모리 여유 기다림 · 메모리 압박을 읽을 수 없음 · 2시간 남음");
  expect(sleepWaitWords({ target: { memory: true }, until_unix_ms: now + 3 * 24 * hour }, now, initializeInterfaceI18n("en").t)).toBe("waiting for free memory");
  // A size is named as written, in the row's language.
  expect(sleepWaitWords({ target: { memory: "4GB" }, until_unix_ms: now + 3 * 24 * hour }, now, t())).toBe("메모리 여유 · 4GB 이상 기다림");
  expect(sleepWaitWords({ target: { memory: "1.5GB" }, until_unix_ms: now + 3 * 24 * hour, unread: "available" }, now, initializeInterfaceI18n("en").t)).toBe("waiting for free memory · 1.5GB available · can't read available memory");
  expect(sleepWaitWords({ target: { memory: "4GB" }, until_unix_ms: now + 3 * 24 * hour }, now, initializeInterfaceI18n("ja").t)).toBe("メモリの余裕 · 4GB 以上待ち");
  // A target a later core adds draws no line rather than failing the row.
  // A run wait names its command and how its last run ended (mission-151).
  const run = { command: "test -f /tmp/done", every_secs: 60, timeout_secs: 300 };
  expect(sleepWaitWords({ target: { run }, until_unix_ms: now + 3 * 24 * hour }, now, t())).toBe("명령 기다림 · test -f /tmp/done · 아직 실행 전");
  expect(sleepWaitWords({ target: { run }, until_unix_ms: now + 2 * hour, last_run: { at_unix_ms: now - 2 * 60_000, ended: "exited", code: 1 } }, now, t())).toBe("명령 기다림 · test -f /tmp/done · 마지막 실행 2분 전 · 종료 코드 1 · 2시간 남음");
  expect(sleepWaitWords({ target: { run }, until_unix_ms: now + 3 * 24 * hour, last_run: { at_unix_ms: now - 2 * 60_000, ended: "timed_out" } }, now, initializeInterfaceI18n("en").t)).toBe("waiting on a command · test -f /tmp/done · last run 2m ago · timed out (5m)");
  // A long command shows on one line as the core cut it, the same cut every list shows; the node's panel shows it whole (operator decision d1).
  const long = { command: `pnpm --dir web exec vitest run ${"src/very/long/path.test.ts ".repeat(4)}`, every_secs: 60, timeout_secs: 300 };
  expect(sleepWaitWords({ target: { run: long }, run_short: "pnpm --dir web exec vitest run src/very/long/pat…", until_unix_ms: now + 3 * 24 * hour }, now, t())).toBe("명령 기다림 · pnpm --dir web exec vitest run src/very/long/pat… · 아직 실행 전");
  expect(sleepWaitWords({ target: { later: 1 } as unknown as SleepWait["target"], until_unix_ms: now + hour }, now, t())).toBeNull();
});
