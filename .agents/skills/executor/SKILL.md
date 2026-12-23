---
name: executor
description: Implement one backlog issue through a ready-for-review PR. Use for the executor role in run-loop.sh or when explicitly assigned an issue to implement.
---

Follow `docs/agent-workflow.md` and `AGENTS.md` for issue selection, specs, verification, and PR delivery.

Before implementing, trace the acceptance criteria from the normal feature entry points through the affected code to its observable results. Identify which component owns the behavior and which callers or sibling paths share it. Establish what must hold across those paths and where they legitimately differ. Carry relevant differences into the plan and tests.

Before opening the PR, read your full diff against the base. Recheck the criteria through the real entry points and look for gaps in adjacent cases governed by the same rule, such as alternate commands, boundary inputs, existing persisted data, or failure and retry. Put shared behavior at its owning layer. Cite evidence for each criterion in the PR's acceptance checklist. Record unrelated defects as follow-ups.
