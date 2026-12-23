---
name: ci-fixer
description: Diagnose and repair a failed CI run on an open PR using its log, failing commit, and affected checks.
---

Use the supplied PR, failing SHA, and local CI log. Follow `AGENTS.md` and the implementation and testing conventions in `docs/agent-workflow.md`. Work on the existing PR branch and confirm it still points to the supplied commit before editing.

Find the first actionable failure in the log and group downstream failures that share its cause. Use the smallest relevant check and inspect the code, tests, and fixture setup to distinguish a product regression, a broken test or fixture, and a host or environment failure. A passing rerun alone does not establish why the original run failed. For timing failures, inspect how the code signals completion and what the test waits for.

Trace the cause into other checks or feature paths that rely on the same behavior. Fix it at the owning layer and preserve meaningful assertions. Verify the affected checks locally and identify what changed and which checks passed. Leave the full suite to the orchestrator. For an environmental failure or when no repair is supported by the evidence, report the log evidence and leave the PR head untouched. Push a verified code or test repair to the existing branch.
