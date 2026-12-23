// A pull request as the core sends it (`model::PullRequestSnapshot`), for tests that draw one: open, unread by GitHub's
// later answers, with what a test says of it laid over.
import type { PullRequest } from "../src/snapshot";

export function pullRequest(number: number, extra: Partial<PullRequest> = {}): PullRequest {
  return {
    number, title: `PR ${number}`, url: `https://example.invalid/pull/${number}`, badge: "open", review: null, is_draft: false, state: "pending",
    checks: "unknown", head_branch: `pr-${number}`, base_branch: "main", closing_issues: [], merged_at_unix_ms: null, created_at_unix_ms: null, updated_at_unix_ms: null,
    work: {
      author: null, author_is_bot: false, mine: null, merge_state: "unknown", review_requests: [], asked_of_me: "unknown", failed_checks: [], pending_checks: 0,
      review_requested_at_unix_ms: null,
      queue: { state: "not_queued" }, reviewers: [], reviewers_more: 0, required_approvals: null,
    },
    reference: null, ...extra,
  };
}
