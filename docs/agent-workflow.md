# Task: Implement one issue, end to end

Use the [executor skill](../.agents/skills/executor/SKILL.md) with this workflow. Read `AGENTS.md`
for the stack, layout and commands, and [the spec index](README.md) for the source of truth.

**Do exactly one issue per run.** If an issue is named, do that one. Otherwise pick one below.

## 1. Pick the issue
1. Find the earliest milestone that still has open issues.
2. List its open issues that are **not assigned**, have **no open PR**, and whose **blocked-by
   issues are all closed**. Check GitHub's native dependencies and the "Blocked by" line in the body.
3. Order by label: `priority:must`, then `priority:should`, then `priority:could`. Break ties by
   lowest issue number.
4. Take the first. If none is unblocked, report what blocks the milestone and stop.

Claim it with `gh issue edit <n> --add-assignee @me`.

## 2. Understand before coding
1. Read the issue and every linked spec in full.
2. Read the code of the issues it depends on, and build on it.
3. Note every `UNSPECIFIED (OQ-nnn)` the issue touches. Implement the documented best guess in one
   place that is easy to change.
4. Post a 5–10 line plan as an issue comment: approach, files, tests, risks.

## 3. Implement
- Branch from the up-to-date base branch: `issue/<number>-<key>-<short-slug>`.
- **Stay inside the issue's scope.** If another issue owns missing groundwork, do the minimum and
  note it in the PR. If the issue is blocked in practice, comment why, unassign yourself and stop.
- Check real APIs and package versions in their documentation before using them. Pin versions.

## 4. Test
- **Every testable acceptance criterion gets an automated test**, named so the criterion is
  recognizable, e.g. `ABC001_EmptyInput_ShowsError`.
- Test against real dependencies when behavior depends on them.
- Put criteria that cannot be automated in the PR's **Manual verification** list with exact steps.
- Before opening the PR, run the build, format check and relevant tests from `AGENTS.md`. The full
  gate is `bash scripts/ci/check.sh all`. Under the orchestrator, leave that to the launcher.
- Bound every app launch with `timeout`.

## 5. Keep the docs true
- If the work settles an open question, update the spec and `docs/open-questions.md`.
- If you deviate from a spec, change the spec in the same PR and explain why. Code and spec must
  never disagree silently.

## 6. Pull request
- Commit in small steps prefixed with the backlog key: `ABC-01: add login form`.
- Open a ready-for-review PR titled `[<KEY>] <issue title>`. The body contains:
  - `Closes #<n>` and a 2–4 sentence summary
  - the acceptance checklist, each item with the test that proves it or marked "manual"
  - manual verification steps, and screenshots for UI changes
  - spec changes and follow-ups left out of scope
- **Do not merge.** The orchestrator merges after a clean review and green CI. Outside it, the
  owner merges.

## Finish
Stop every background task you started. Report the issue, branch, PR link, automated and manual
criteria, spec changes and follow-ups.
