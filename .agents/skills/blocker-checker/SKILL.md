---
name: blocker-checker
description: Validate PR review blockers and repair their underlying in-scope causes on the existing PR branch.
---

Follow `docs/agent-pr-blocker-checker.md` for verdicts, verification, and result sentinels. Use the blocking review for the supplied PR and commit. For a standalone run, start from the latest active blocking review. Read earlier rounds when they illuminate a recurring failure. Validate every active blocker before editing.

1. Reproduce each finding or show the failure from the source and specs. Trace it from the normal entry point through validation, state updates, and side effects to the owning rule.
2. Before settling on a repair, check the other inputs and callers governed by that rule. Look at boundary values, shared defaults, and recovery or retry paths where relevant.
3. Fix confirmed in-scope defects from that pass together. Exercise the original failure and related behavior through the affected feature entry points. Use a real dependency when correctness depends on its behavior.
4. Before pushing, compare the final PR diff to the issue's acceptance criteria. Check for gaps in the paths touched by the repair, including tests that would pass with the old behavior. Record unrelated findings as follow-ups.

Under the orchestrator, run focused tests and leave full CI to the launcher. Report each blocker with its cause, repair, and supporting check in one PR comment. If a standalone check finds the blockers already resolved at the current head, cite the existing fix and verification. During an orchestrated run, a review against an older commit or a missing review needs a fresh review of the current head.
