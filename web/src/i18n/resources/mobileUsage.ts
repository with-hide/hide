import type { Catalog, Catalogs } from "../schema";

// The usage rings at the head of the phone's agent list and their sheet
// (docs/ui-behavior/phone-app.md). The windows' names, `Not started`
// and an account's percent left are the desktop's own (`usage.*`, `agentProfiles.state.left`).
export const mobileUsageEnglish = {
  "mobile.usage.ring": "{{agent}} {{window}} {{percent}}",
  "mobile.usage.used": "{{percent}} used",
  "mobile.usage.resets": "Resets {{time}}",
  "mobile.usage.stale": "Not refreshed · read {{ago}}",
} as const;

const ko = {
  "mobile.usage.ring": "{{agent}} {{window}} {{percent}}",
  "mobile.usage.used": "{{percent}} 씀",
  "mobile.usage.resets": "{{time}}에 다시 참",
  "mobile.usage.stale": "새로 읽지 못함 · {{ago}} 값",
} satisfies Catalog<typeof mobileUsageEnglish>;

const zhCN = {
  "mobile.usage.ring": "{{agent}} {{window}} {{percent}}",
  "mobile.usage.used": "已用 {{percent}}",
  "mobile.usage.resets": "{{time}} 重置",
  "mobile.usage.stale": "未能刷新 · {{ago}}的数据",
} satisfies Catalog<typeof mobileUsageEnglish>;

const ja = {
  "mobile.usage.ring": "{{agent}} {{window}} {{percent}}",
  "mobile.usage.used": "{{percent}} 使用",
  "mobile.usage.resets": "{{time}} にリセット",
  "mobile.usage.stale": "更新できていません · {{ago}}の値",
} satisfies Catalog<typeof mobileUsageEnglish>;

export const mobileUsageCatalogs = { en: mobileUsageEnglish, ko, "zh-CN": zhCN, ja } satisfies Catalogs<typeof mobileUsageEnglish>;
