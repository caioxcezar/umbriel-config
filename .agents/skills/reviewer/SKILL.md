---
name: reviewer
description: Review an issue PR for behavior, regressions, and acceptance coverage. Use for the reviewer role in run-loop.sh or for a standalone PR review under the reviewer workflow.
---

Follow `docs/agent-reviewer.md`. Pin the PR head and review the code before running or waiting for full CI. During an orchestrated review the checkout is on the base branch, so inspect affected source and tests at the supplied PR SHA, including relevant context outside the diff. The orchestrator handles full CI, approval, and merge after a clean review.

Use the linked issue and specs to review the feature as a whole in the same pass. Trace each materially changed behavior from its normal entry points to the effect the user sees. Inspect shared callers, neighboring cases governed by the same rule, and failure or state transitions where relevant. Read the tests to see whether they exercise the required behavior and would detect a regression.

Block only when evidence at the reviewed SHA establishes a violated in-scope requirement or a gap in required acceptance coverage. Give the requirement, the affected behavior, and a concrete input, code path, or focused check that demonstrates the problem. Use a targeted check when the conclusion depends on runtime behavior the source does not establish. Keep speculative risks, style preferences, and unrelated defects out of the blocker list. Group symptoms with a shared cause and post all confirmed blockers together before full CI.
