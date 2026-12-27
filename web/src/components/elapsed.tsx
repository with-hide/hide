import { useSyncExternalStore, type HTMLAttributes } from "react";
import type { TFunction } from "i18next";
import { useInterfaceTranslation } from "../i18n/translator";
import { formatRelativeTime, formatUnit } from "../i18n/format";
import { requireInterfaceLanguage, type InterfaceLanguage } from "../i18n/locale";

// Time since a core-owned reference, counted on one clock for the
// whole window. Agent rows use the latest prompt; archives use archive time.
// The core publishes the moment
// once; time passing never republishes the snapshot. Each label subscribes on
// its own and re-renders only when its text changes, so a second passing
// touches no row and a minute passing touches one span per row.

const listeners = new Set<() => void>();
let timer: number | null = null;
let now = Date.now();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  if (timer === null) {
    now = Date.now();
    timer = window.setInterval(() => {
      now = Date.now();
      for (const notify of listeners) notify();
    }, 1000);
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0 && timer !== null) {
      window.clearInterval(timer);
      timer = null;
    }
  };
}

/** `42s`, `3m`, `2h`, `1d` in English: the largest whole unit; a moment from the future is `0s`. */
export function formatElapsed(language: InterfaceLanguage, elapsedMs: number): string {
  const seconds = Math.floor(Math.max(0, elapsedMs) / 1000);
  if (seconds < 60) return formatUnit(language, seconds, "second");
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return formatUnit(language, minutes, "minute");
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return formatUnit(language, hours, "hour");
  return formatUnit(language, Math.floor(hours / 24), "day");
}

/** `40m`, `1.5h`, `9h` in every language, as `hide mission show` prints it: whole minutes under an hour, else hours to one decimal, so a node's time split reads where its hours went (operator decision 2026-11-20). */
export function formatSpan(elapsedMs: number): string {
  const ms = Math.max(0, elapsedMs);
  const minutes = Math.floor(ms / 60_000);
  if (minutes < 60) return `${minutes}m`;
  const tenths = Math.floor((ms + 180_000) / 360_000);
  return tenths % 10 === 0 ? `${tenths / 10}h` : `${Math.floor(tenths / 10)}.${tenths % 10}h`;
}

/** Read a label, or a yes or no, on the window clock. Only a change of what it reads redraws its owner. */
export function useClockText<T extends string | boolean | null>(words: (at: number) => T): T {
  return useSyncExternalStore(subscribe, () => words(timer === null ? Date.now() : now));
}

/** The elapsed text for `since` on the shared clock; `null` when the core never measured it. */
export function useElapsed(since: number | null | undefined): string | null {
  const language = requireInterfaceLanguage(useInterfaceTranslation().i18n.language);
  return useClockText((at) => since == null ? null : formatElapsed(language, at - since));
}

/**
 * How long something ran, in its two largest units (`3분 4초`, `1시간 2분`, `42초`), as the line of background work that
 * ended says it: a unit that is zero after the first is left out.
 */
export function formatLength(language: InterfaceLanguage, elapsedMs: number): string {
  const seconds = Math.floor(Math.max(0, elapsedMs) / 1000);
  const pair = (big: number, bigUnit: "minute" | "hour" | "day", small: number, smallUnit: "second" | "minute" | "hour") =>
    small ? `${formatUnit(language, big, bigUnit)} ${formatUnit(language, small, smallUnit)}` : formatUnit(language, big, bigUnit);
  if (seconds < 60) return formatUnit(language, seconds, "second");
  if (seconds < 3600) return pair(Math.floor(seconds / 60), "minute", seconds % 60, "second");
  if (seconds < 86_400) return pair(Math.floor(seconds / 3600), "hour", Math.floor((seconds % 3600) / 60), "minute");
  return pair(Math.floor(seconds / 86_400), "day", Math.floor((seconds % 86_400) / 3600), "hour");
}

/** `0:12`, `3:04`, `1:02:09`: a run's length as a clock reads it; a moment from the future is `0:00`. */
export function formatRunning(elapsedMs: number): string {
  const seconds = Math.floor(Math.max(0, elapsedMs) / 1000);
  const two = (value: number) => String(value).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return hours > 0 ? `${hours}:${two(minutes)}:${two(seconds % 60)}` : `${minutes}:${two(seconds % 60)}`;
}

const still = () => () => {};

/** How long something has run since `since` on the same clock, ticking each second; `null`, and no clock, without a start. */
export function useRunningClock(since: number | null | undefined): string | null {
  return useSyncExternalStore(since == null ? still : subscribe, () => (since == null ? null : formatRunning((timer === null ? Date.now() : now) - since)));
}

const DAY_MS = 24 * 60 * 60 * 1000;

/**
 * How long ago `atMs` was at `nowMs`, in the words a phone's last seen and a reply bar both say it: `방금` under a
 * minute, and for a moment from the future, then `12분 전`, `3시간 전` and `3일 전` in the interface language.
 */
export function formatAgo(language: InterfaceLanguage, t: TFunction<"translation">, atMs: number, nowMs: number): string {
  const ago = Math.max(0, nowMs - atMs);
  if (isJustNow(atMs, nowMs)) return t("mobileSetup.justNow");
  if (ago < 3_600_000) return formatRelativeTime(language, -Math.floor(ago / 60_000), "minute");
  if (ago < DAY_MS) return formatRelativeTime(language, -Math.floor(ago / 3_600_000), "hour");
  return formatRelativeTime(language, -Math.floor(ago / DAY_MS), "day");
}

/** Whether `atMs` reads `방금` at `nowMs` (`formatAgo`): under a minute ago, or in the future. */
function isJustNow(atMs: number, nowMs: number): boolean {
  return nowMs - atMs < 60_000;
}

/** How long ago `at` was on the same clock (`formatAgo`), re-rendering only when its words change. */
export function useAgo(at: number): string {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return useSyncExternalStore(subscribe, () => formatAgo(language, t, at, timer === null ? Date.now() : now));
}

/**
 * How long ago `at` was as `useAgo` says it, or `null` while that is `방금`, for a sentence whose words differ then
 * (`방금 엶`, not `방금에 엶`); `null` too for no `at`.
 */
export function useAgoPast(at: number | null): string | null {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return useClockText((clock) => (at === null || isJustNow(at, clock) ? null : formatAgo(language, t, at, clock)));
}

/** Now on the same clock, to the minute, so a time axis re-renders once a minute rather than every second. */
export function useMinuteClock(): number {
  return useSyncExternalStore(subscribe, () => Math.floor((timer === null ? Date.now() : now) / 60_000) * 60_000);
}

/**
 * The time left before `deadline` on the same clock, in the largest whole
 * unit rounded up (a Factory question's 21h left); `past` once it passed and
 * `null` without a deadline. Given `since`, when the deadline was set, the
 * clock, which moves once a minute, never reads earlier than it, so a fresh
 * ten-minute code never says 11 minutes.
 */
export function useRemaining(deadline: number | null | undefined, since?: number): { text: string } | "past" | null {
  const language = requireInterfaceLanguage(useInterfaceTranslation().i18n.language);
  const text = useSyncExternalStore(subscribe, () => {
    if (deadline == null) return null;
    const left = deadline - Math.max(timer === null ? Date.now() : now, since ?? 0);
    if (left <= 0) return "";
    const hours = Math.ceil(left / 3_600_000);
    return hours >= 1 && left >= 3_600_000 ? formatUnit(language, hours, "hour") : formatUnit(language, Math.ceil(left / 60_000), "minute");
  });
  return text === null ? null : text === "" ? "past" : { text };
}

/** A span holding the elapsed text; nothing at all when the core has no time for the agent. */
export function Elapsed({ since, ...props }: { since: number | null | undefined } & HTMLAttributes<HTMLSpanElement>) {
  const text = useElapsed(since);
  return text === null ? null : <span {...props}>{text}</span>;
}
