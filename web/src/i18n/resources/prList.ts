import type { Catalog, Catalogs } from "../schema";

export const prListEnglish = {
  "prList.linkHint": "Link issue\nLink this PR to an issue. If none is available, create one from the PR title and body",
  "prList.gitHubHint": "{{host}}\nReview and merge",
  "prList.openIssue": "Open {{issue}} on GitHub",
  "prList.linkIssue": "Link issue",
  "prList.searchIssues": "Search issues",
  "prList.newIssue": "Create new issue",
  "prList.delegate": "Assign",
  "prList.actions": "PR actions",
  "prList.copyBranch": "Copy branch name",
} as const;

const ko = {
  "prList.linkHint": "이슈 연결\n이 PR을 이슈에 연결해요. 연결할 이슈가 없으면 PR 제목과 본문으로 새 이슈를 만들어요",
  "prList.gitHubHint": "{{host}}\n리뷰하고 머지",
  "prList.openIssue": "GitHub에서 {{issue}} 열기",
  "prList.linkIssue": "이슈 연결",
  "prList.searchIssues": "이슈 검색",
  "prList.newIssue": "새 이슈 만들기",
  "prList.delegate": "맡기기",
  "prList.actions": "PR 동작",
  "prList.copyBranch": "브랜치 이름 복사",
} satisfies Catalog<typeof prListEnglish>;

const zhCN = {
  "prList.linkHint": "关联议题\n将此 PR 关联到议题。如果没有可关联的议题，则根据 PR 标题和正文创建新议题",
  "prList.gitHubHint": "{{host}}\n审查并合并",
  "prList.openIssue": "在 GitHub 上打开 {{issue}}",
  "prList.linkIssue": "关联议题",
  "prList.searchIssues": "搜索议题",
  "prList.newIssue": "创建新议题",
  "prList.delegate": "交给智能体",
  "prList.actions": "PR 操作",
  "prList.copyBranch": "复制分支名称",
} satisfies Catalog<typeof prListEnglish>;

const ja = {
  "prList.linkHint": "Issue を関連付ける\nこの PR を Issue に関連付けます。該当する Issue がなければ PR のタイトルと本文から作成します",
  "prList.gitHubHint": "{{host}}\nレビューしてマージ",
  "prList.openIssue": "GitHub で{{issue}}を開く",
  "prList.linkIssue": "Issue を関連付ける",
  "prList.searchIssues": "Issue を検索",
  "prList.newIssue": "新しい Issue を作成",
  "prList.delegate": "任せる",
  "prList.actions": "PR の操作",
  "prList.copyBranch": "ブランチ名をコピー",
} satisfies Catalog<typeof prListEnglish>;

export const prListCatalogs = { en: prListEnglish, ko, "zh-CN": zhCN, ja } satisfies Catalogs<typeof prListEnglish>;
