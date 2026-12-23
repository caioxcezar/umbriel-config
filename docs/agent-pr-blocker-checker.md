# Task: Validate and resolve pull request review blockers

Use the [blocker-checker skill](../.agents/skills/blocker-checker/SKILL.md) with this workflow.
**Verify each blocker with concrete evidence**, then either report an invalid blocker or fix the valid ones.

## 1. Gather context
1. Run `gh pr view <pr-number> --json number,title,headRefName,headRefOid,body,reviews,comments`. In an
   orchestrated run, use the review just posted for the supplied SHA, and confirm the PR and the local
   checkout match it before editing. If the review is missing or the SHA changed, report it and stop.
2. Read the linked issue, the specs it references, `docs/open-questions.md` and `AGENTS.md`.
3. Inspect the actual source and tests. Do not rely on the reviewer's summary.

## 2. Evaluate every blocker
**INVALID** if it is speculation, is factually wrong about the code or tests, contradicts the specs or
`AGENTS.md`, asks for out-of-scope work, or flags something already covered.

**VALID** if it shows a concrete in-scope problem: a bug or regression, a spec or `AGENTS.md` violation,
a missing test for a testable criterion, a missing spec update, or a build, format or CI failure.

## 3. Act on the verdict

### Any blocker is INVALID
1. Do NOT edit code or push.
2. Post a PR comment explaining why, citing files, lines, specs or acceptance criteria.
3. Stop all background tasks and print this as the final line:
   `BLOCKER_CHECK_RESULT: INVALID`

### All blockers are VALID
1. Fix the root cause of each on the PR branch, following `docs/agent-workflow.md`.
2. Run the build, format check and affected tests. When standalone, run `bash scripts/ci/check.sh all`.
3. Commit with the backlog key prefix and push to the PR branch.
4. Post a PR comment summarizing the fixes and verification.
5. Stop all background tasks and print this as the final line:
   `BLOCKER_CHECK_RESULT: FIXED`
