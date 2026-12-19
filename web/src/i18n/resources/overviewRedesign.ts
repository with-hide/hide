import type { Catalogs } from "../schema";

const words = {
  "overviewRedesign.work": ["Work", "작업", "作業", "工作"],
  "overviewRedesign.prs": ["PRs", "PR", "PR", "PR"],
  "overviewRedesign.prsOpenCount": ["{{count}} open", "열린 것 {{count}}", "オープン {{count}}", "打开 {{count}}"],
  "overviewRedesign.prsProjectOpenCount": ["{{project}} · {{count}} open", "{{project}} · 열린 것 {{count}}", "{{project}} · オープン {{count}}", "{{project}} · 打开 {{count}}"],
  "overviewRedesign.prsFilter": ["Filter pull requests", "PR 필터", "PR フィルター", "筛选 PR"],
  "overviewRedesign.prsChip.review": ["Waiting for review", "리뷰 기다림", "レビュー待ち", "等待审查"],
  "overviewRedesign.prsChip.agent": ["Opened by agents", "에이전트가 연 것", "エージェントが作成", "智能体打开"],
  "overviewRedesign.prsChip.other": ["Others", "다른 사람", "ほかの人", "其他人"],
  "overviewRedesign.prsChip.all": ["All", "전체", "すべて", "全部"],
  "overviewRedesign.prsEmptyFilter": ["No open pull requests in this filter", "이 조건에 맞는 열린 PR이 없어요", "この条件に合うオープンな PR はありません", "没有符合此筛选条件的打开 PR"],
  "overviewRedesign.prsShowAll": ["Show all", "전체 보기", "すべて表示", "显示全部"],
  "overviewRedesign.prState.failed": ["Checks failed", "검사 실패", "チェック失敗", "检查失败"],
  "overviewRedesign.prState.ciPending": ["CI running", "CI 도는 중", "CI 実行中", "CI 运行中"],
  "overviewRedesign.prState.queued": ["In merge queue", "머지 대기열", "マージキュー", "合并队列中"],
  "overviewRedesign.prState.conflict": ["Conflict", "충돌", "競合", "冲突"],
  "overviewRedesign.history": ["History", "기록", "履歴", "记录"],
  "overviewRedesign.projectHome": ["Project home", "프로젝트 홈", "プロジェクトホーム", "项目主页"],
  "overviewRedesign.checkouts": ["Checkouts", "체크아웃", "チェックアウト", "检出"],
  "overviewRedesign.sessions": ["Sessions", "세션", "セッション", "会话"],
  "overviewRedesign.sessionFamily": ["{{roots}} roots · {{children}} children", "부모 {{roots}} · 자식 {{children}}", "親 {{roots}} · 子 {{children}}", "父 {{roots}} · 子 {{children}}"],
  "overviewRedesign.noSessions": ["No live sessions", "실행 중인 세션이 없어요", "実行中のセッションはありません", "没有运行中的会话"],
  "overviewRedesign.noCheckouts": ["No available checkouts", "열 수 있는 체크아웃이 없어요", "開けるチェックアウトはありません", "没有可打开的检出"],
  "overviewRedesign.allProjects": ["Back to all projects", "모든 프로젝트로", "すべてのプロジェクトへ", "返回所有项目"],
  "overviewRedesign.openCheckout": ["Open {{checkout}}", "{{checkout}} 열기", "{{checkout}} を開く", "打开 {{checkout}}"],
  "overviewRedesign.rootTasks": ["Root tasks", "최상위 태스크", "ルートタスク", "根任务"],
  "overviewRedesign.mixedBacklog": ["GitHub {{github}} · Memos {{local}}", "GitHub {{github}} · 메모 {{local}}", "GitHub {{github}} · メモ {{local}}", "GitHub {{github}} · 备忘 {{local}}"],
} as const;

export const overviewRedesignEnglish = Object.fromEntries(Object.entries(words).map(([key, value]) => [key, value[0]])) as { [K in keyof typeof words]: string };
export const overviewRedesignCatalogs = Object.fromEntries((["en", "ko", "ja", "zh-CN"] as const).map((language, i) => [language, Object.fromEntries(Object.entries(words).map(([key, value]) => [key, value[i]!]))])) as Catalogs<typeof overviewRedesignEnglish>;
