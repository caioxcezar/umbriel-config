# Task: Review and decide on the open pull request

Use the [reviewer skill](../.agents/skills/reviewer/SKILL.md) with this workflow. Do NOT implement features.

## 1. Pin the review to a commit
1. Use the supplied PR number, or find it with `gh pr list --state open --json number,title,headRefName,body`.
2. Read the head with `gh pr view <pr-number> --json headRefOid --jq .headRefOid`. In an orchestrated
   review, confirm it matches the supplied SHA. Stop if it changes before the review is complete.
3. Read the linked issue (`Closes #<n>`) and the specs it references.
4. Inspect the diff and affected code and tests at that SHA.

## 2. Review behavior and acceptance coverage
Finish this pass before full CI. Use focused checks to confirm findings.
- **Scope:** changes stay within the issue.
- **Specs:** code matches `docs/`, or the specs were updated in the same PR.
- **Architecture and rules:** the layout and rules in `AGENTS.md` hold.
- **Tests:** every testable acceptance criterion has a clearly named automated test.

## 3. Report the result
- **Confirmed blockers.** Confirm the head still matches the reviewed SHA. Post all blockers in one PR
  comment with the SHA and evidence for each. Include the comment URL in your response and print
  `REVIEW_RESULT: REJECTED` on its own final line. End the run there.
- **Clean orchestrated review.** Confirm the head still matches. Print `REVIEW_RESULT: READY_FOR_CI`
  on its own final line and exit. The launcher runs full CI, then approves and merges.
- **Clean standalone review.** Report that the PR is ready for `bash scripts/ci/check.sh all` and the
  owner's merge. Do not merge it yourself.
- **Incomplete review.** Report what stopped it. Reserve `REJECTED` for a posted review with
  confirmed blockers.
