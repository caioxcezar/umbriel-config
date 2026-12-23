#!/usr/bin/env bash
# The merge gate. The loop merges a reviewed PR when `check.sh all` exits 0.
#
# The loop runs the base branch's copy of this script from inside a snapshot of
# the PR commit, so a PR cannot weaken its own gate. The snapshot has no .git.
set -euo pipefail

# Agents and timeouts can suspend a job that reads the terminal.
exec </dev/null

CONFIGURED=true

preflight() {
  cargo --version
  # Integration tests compare against the real compositor's schema and validator.
  umbriel config schema >/dev/null
}

run_static() {
  cargo fmt --all --check
  cargo clippy --locked --workspace --all-targets -- -D warnings
}

run_unit() {
  cargo test --locked --workspace
}

run_integration() {
  cargo test --locked --workspace -- --ignored
}

# Opens the real window for a few seconds on an empty temporary folder.
run_smoke() {
  cargo build --locked --workspace
  local folder status=0
  folder=$(mktemp -d)
  timeout 4 target/debug/umbriel-config \
    --config-dir "$folder/config" --state-dir "$folder/state" || status=$?
  rm -rf -- "$folder"
  # 124 means it was still running when the time ran out.
  [[ $status -eq 124 ]]
}

if [[ "$CONFIGURED" != true ]]; then
  echo "scripts/ci/check.sh is not configured. Fill it in and set CONFIGURED=true." >&2
  exit 1
fi

# Call each step on its own line: `a && b` or `if a` would disable `set -e` inside it.
case "${1:-all}" in
  preflight) preflight ;;
  static) run_static ;;
  unit) run_unit ;;
  integration) run_integration ;;
  smoke) run_smoke ;;
  all)
    preflight
    run_static
    run_unit
    run_integration
    run_smoke
    ;;
  *)
    echo "Usage: bash scripts/ci/check.sh [all|preflight|static|unit|integration|smoke]" >&2
    exit 2
    ;;
esac
