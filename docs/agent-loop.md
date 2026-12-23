# Agent loop

Specs → small issues → a loop that implements, reviews, fixes and merges one issue at a time.

```text
executor ──► PR ──► reviewer ──► full CI ──► squash merge ──► next issue
                     ▲   │          │
                     │   │ rejected │ failed
                     │   ▼          ▼
                     └─ blocker-  ci-fixer ─┐
                     │  checker             │
                     └──────────────────────┘
```

Before the first run, commit and push everything to the base branch, because the loop stashes
uncommitted changes. Each issue needs a milestone, a `priority:must`, `priority:should` or
`priority:could` label, spec links, acceptance criteria and "blocked by" links. Do the first issue by
hand and correct the docs where the agent struggled.

## Run the loop
Needs `git`, an authenticated `gh`, `flock`, `timeout` and at least one of `agy`, `codex` or `claude`.

```bash
bash scripts/orchestrator/run-loop.sh --agent claude --max-cycles 1
EXECUTOR_CLI=claude REVIEWER_CLI=codex bash scripts/orchestrator/run-loop.sh
bash scripts/orchestrator/run-loop.sh --help
```

Using a different CLI for the reviewer gives you a second opinion. Logs go to `.orchestrator/logs/`.

## Before you leave it running
- **It merges to the base branch without asking you.**
- **It picks up any open PR**, including one a person opened, and may merge it. Run it only when the
  open PRs are ones you want it to handle.
- `agy`, the default CLI, runs with `--dangerously-skip-permissions`. `codex` runs with
  `--approve-for-me` and `claude` with `--permission-mode auto`. Use a machine or container you trust it with.
- The gate runs PR code on your machine unless `check.sh` puts it in a container.
- It stops for you when a blocker is judged invalid, retries run out, or a PR changes mid-review.

The loop passes the skills to each CLI itself. To also use them interactively in Claude Code, link them:
`mkdir -p .claude && ln -s ../.agents/skills .claude/skills`.
