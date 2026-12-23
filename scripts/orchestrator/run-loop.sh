#!/usr/bin/env bash
set -euo pipefail

SCRIPT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
REPO_DIR="${REPO_DIR:-$SCRIPT_ROOT}"
cd "$REPO_DIR"

BASE_BRANCH="${BASE_BRANCH:-main}"
LOG_DIR="${LOG_DIR:-$REPO_DIR/.orchestrator/logs}"
LOCK_FILE="${LOCK_FILE:-$REPO_DIR/.orchestrator/lock}"
VERIFIED_CI_CACHE_FILE="${VERIFIED_CI_CACHE_FILE:-$LOG_DIR/verified-ci-heads.txt}"
FORCE_CI="${FORCE_CI:-0}"

AGENT_CLI="${AGENT_CLI:-agy}"                         # CLI padrão: agy | codex | claude
EXECUTOR_CLI="${EXECUTOR_CLI:-}"                      # Override opcional por papel
CI_FIXER_CLI="${CI_FIXER_CLI:-}"                      # Override opcional por papel
REVIEWER_CLI="${REVIEWER_CLI:-}"                      # Override opcional por papel
BLOCKER_CHECKER_CLI="${BLOCKER_CHECKER_CLI:-}"        # Override opcional por papel

MAX_CYCLES="${MAX_CYCLES:-5}"                         # Limite de issues por execução
MAX_CI_RETRIES="${MAX_CI_RETRIES:-2}"                 # Tentativas de correção se o CI falhar
MAX_PR_RETRIES="${MAX_PR_RETRIES:-2}"                 # Tentativas de correção de blockers do PR
AGENT_TIMEOUT="${AGENT_TIMEOUT:-45m}"                 # Timeout do agente executor
CI_FIX_TIMEOUT="${CI_FIX_TIMEOUT:-30m}"               # Timeout do agente de correção de CI
REVIEWER_TIMEOUT="${REVIEWER_TIMEOUT:-15m}"           # Timeout do agente revisor
BLOCKER_CHECK_TIMEOUT="${BLOCKER_CHECK_TIMEOUT:-30m}" # Timeout do agente validador/corretor de blockers
CI_CHECK_TIMEOUT="${CI_CHECK_TIMEOUT:-45m}"            # Timeout da verificação local
CYCLE_SLEEP_SECONDS="${CYCLE_SLEEP_SECONDS:-3}"       # Pausa entre ciclos

usage() {
  cat <<'EOF'
Uso: run-loop.sh [OPÇÕES]

Opções:
  -a, --agent <agy|codex|claude>  Define o CLI de agente padrão (default: AGENT_CLI ou agy)
      --max-cycles <n>            Máximo de issues por execução (default: MAX_CYCLES ou 5)
      --max-ci-retries <n>        Máximo de tentativas de correção de CI (default: MAX_CI_RETRIES ou 2)
      --max-pr-retries <n>        Máximo de tentativas de correção de blockers de PR (default: MAX_PR_RETRIES ou 2)
      --force-ci                  Ignora o cache de SHAs já verificados e força nova execução do CI local
  -h, --help                      Exibe esta ajuda

Variáveis de ambiente suportadas:
  BASE_BRANCH          Branch base dos PRs (default: main)
  AGENT_CLI            CLI padrão: agy | codex | claude (default: agy)
  EXECUTOR_CLI         Override de CLI para o executor
  CI_FIXER_CLI         Override de CLI para o ci-fixer
  REVIEWER_CLI         Override de CLI para o reviewer
  BLOCKER_CHECKER_CLI  Override de CLI para o blocker-checker
  AGY_ARGS             Argumentos extras passados ao agy
  CODEX_ARGS           Argumentos extras passados ao codex exec
  CLAUDE_ARGS          Argumentos extras passados ao claude
  MAX_CYCLES           Limite de ciclos (default: 5)
  MAX_CI_RETRIES       Tentativas de correção de CI (default: 2)
  MAX_PR_RETRIES       Tentativas de correção de blockers do PR (default: 2)
  CI_CHECK_TIMEOUT     Timeout da verificação local (default: 45m)
  FORCE_CI             Se 1, ignora o cache de commits já aprovados no CI local (default: 0)
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    -a|--agent)
      if [[ $# -lt 2 ]]; then
        echo "[ERRO] A opção $1 requer um valor (agy|codex|claude)." >&2
        exit 1
      fi
      AGENT_CLI="$2"
      shift 2
      ;;
    --max-cycles)
      if [[ $# -lt 2 ]]; then
        echo "[ERRO] A opção $1 requer um número inteiro." >&2
        exit 1
      fi
      MAX_CYCLES="$2"
      shift 2
      ;;
    --max-ci-retries)
      if [[ $# -lt 2 ]]; then
        echo "[ERRO] A opção $1 requer um número inteiro." >&2
        exit 1
      fi
      MAX_CI_RETRIES="$2"
      shift 2
      ;;
    --max-pr-retries)
      if [[ $# -lt 2 ]]; then
        echo "[ERRO] A opção $1 requer um número inteiro." >&2
        exit 1
      fi
      MAX_PR_RETRIES="$2"
      shift 2
      ;;
    --force-ci)
      FORCE_CI=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "[ERRO] Opção desconhecida: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

validate_non_negative_int() {
  local name="$1"
  local value="$2"
  if [[ ! "$value" =~ ^[0-9]+$ ]]; then
    echo "[ERRO] $name deve ser um número inteiro não negativo (recebido: '$value')." >&2
    exit 1
  fi
}

validate_cli() {
  local cli="$1"
  case "$cli" in
    agy|codex|claude) ;;
    *)
      echo "[ERRO] Agente inválido: '$cli'. Valores suportados: agy, codex, claude." >&2
      exit 1
      ;;
  esac

  if ! command -v "$cli" >/dev/null 2>&1; then
    echo "[ERRO] Binário '$cli' não encontrado no PATH." >&2
    exit 1
  fi
}

resolve_cli_for_role() {
  local role="$1"
  case "$role" in
    executor)        echo "${EXECUTOR_CLI:-$AGENT_CLI}" ;;
    ci-fixer)        echo "${CI_FIXER_CLI:-$AGENT_CLI}" ;;
    reviewer)        echo "${REVIEWER_CLI:-$AGENT_CLI}" ;;
    blocker-checker) echo "${BLOCKER_CHECKER_CLI:-$AGENT_CLI}" ;;
    *)               echo "$AGENT_CLI" ;;
  esac
}

validate_non_negative_int "MAX_CYCLES" "$MAX_CYCLES"
validate_non_negative_int "MAX_CI_RETRIES" "$MAX_CI_RETRIES"
validate_non_negative_int "MAX_PR_RETRIES" "$MAX_PR_RETRIES"
if [[ "$FORCE_CI" != "0" && "$FORCE_CI" != "1" ]]; then
  echo "[ERRO] FORCE_CI deve ser 0 ou 1 (recebido: '$FORCE_CI')." >&2
  exit 1
fi

validate_cli "$AGENT_CLI"
[[ -n "$EXECUTOR_CLI" ]] && validate_cli "$EXECUTOR_CLI"
[[ -n "$CI_FIXER_CLI" ]] && validate_cli "$CI_FIXER_CLI"
[[ -n "$REVIEWER_CLI" ]] && validate_cli "$REVIEWER_CLI"
[[ -n "$BLOCKER_CHECKER_CLI" ]] && validate_cli "$BLOCKER_CHECKER_CLI"

mkdir -p "$LOG_DIR" "$(dirname "$LOCK_FILE")"

# 1. Trava para impedir dois orquestradores simultâneos
exec 9>"$LOCK_FILE"
if ! flock -n 9; then
  echo "[ERRO] Já existe um orquestrador rodando neste repositório."
  exit 1
fi

cleanup() {
  echo "[INFO] Encerrando orquestrador..."
  pkill -P $$ 2>/dev/null || true
}
trap cleanup EXIT INT TERM

run_agent() {
  local role="$1"
  local context="$2"
  local log_file="$3"
  local timeout_dur="${4:-$AGENT_TIMEOUT}"
  local cli prompt
  cli="$(resolve_cli_for_role "$role")"
  # Every CLI receives the same instructions, regardless of native skill discovery.
  printf -v prompt '%s\n\n%s' "${ROLE_SKILLS[$role]}" "$context"

  local -a cmd=()
  case "$cli" in
    agy)
      cmd=(agy --dangerously-skip-permissions)
      if [[ -n "${AGY_ARGS:-}" ]]; then
        # shellcheck disable=SC2206
        local -a extra_args=(${AGY_ARGS})
        cmd+=("${extra_args[@]}")
      fi
      cmd+=(-p "$prompt")
      ;;
    codex)
      cmd=(codex exec --approve-for-me)
      if [[ -n "${CODEX_ARGS:-}" ]]; then
        # shellcheck disable=SC2206
        local -a extra_args=(${CODEX_ARGS})
        cmd+=("${extra_args[@]}")
      fi
      cmd+=(-- "$prompt")
      ;;
    claude)
      cmd=(claude --permission-mode auto)
      if [[ -n "${CLAUDE_ARGS:-}" ]]; then
        # shellcheck disable=SC2206
        local -a extra_args=(${CLAUDE_ARGS})
        cmd+=("${extra_args[@]}")
      fi
      # -p is a boolean flag; "--" keeps a prompt that starts with "---" (skill frontmatter) positional.
      cmd+=(-p -- "$prompt")
      ;;
  esac

  echo "[$(date '+%H:%M:%S')] Iniciando agente ($role via $cli, timeout=$timeout_dur)..."
  local started_at=$SECONDS exit_code=0
  if timeout --kill-after=30s "$timeout_dur" "${cmd[@]}" 2>&1 | tee "$log_file"; then
    exit_code=0
  else
    local -a pipeline_status=("${PIPESTATUS[@]}")
    exit_code=${pipeline_status[0]}
    if (( exit_code == 0 )); then
      exit_code=${pipeline_status[1]}
    fi
  fi

  if [[ "$exit_code" -eq 124 || "$exit_code" -eq 137 ]]; then
    echo "[$(date '+%H:%M:%S')] [AVISO] Agente ($role via $cli) atingiu o timeout ($timeout_dur) e foi encerrado (exit=$exit_code, duração=$((SECONDS - started_at))s)."
    return "$exit_code"
  fi

  echo "[$(date '+%H:%M:%S')] Agente ($role via $cli) finalizado (exit=$exit_code, duração=$((SECONDS - started_at))s)."
  return "$exit_code"
}

ensure_clean_main() {
  if [[ -n "$(git status --porcelain)" ]]; then
    echo "[AVISO] Working tree sujo detectado; salvando stash de segurança antes de trocar para $BASE_BRANCH."
    git stash push -u -m "orchestrator-auto-stash-$(date +%s)"
  fi
  git checkout "$BASE_BRANCH"
  git pull --ff-only origin "$BASE_BRANCH"
}

checkout_pr_branch() {
  local pr_branch="$1"
  git fetch origin "$pr_branch" &&
  git checkout "$pr_branch" &&
  git pull --ff-only origin "$pr_branch"
}

get_pr_head() {
  gh pr view "$1" --json headRefOid,isCrossRepository \
    --jq 'if .isCrossRepository then empty else .headRefOid end'
}

ci_scripts_fingerprint() (
  cd "$SCRIPT_ROOT" || exit 1
  local -a files=()
  mapfile -t files < <(
    # Add any fixture or config file outside scripts/ci that changes what the gate checks.
    find scripts/ci -type f | LC_ALL=C sort
  )
  sha256sum "${files[@]}" | sha256sum | awk '{print $1}'
)

is_ci_head_verified() {
  local pr_head="$1"
  local fingerprint
  if [[ "$FORCE_CI" == "1" || ! -f "$VERIFIED_CI_CACHE_FILE" ]]; then
    return 1
  fi
  fingerprint="$(ci_scripts_fingerprint)"
  grep -Fxq "$pr_head $fingerprint" "$VERIFIED_CI_CACHE_FILE"
}

record_verified_ci_head() {
  local pr_head="$1"
  local fingerprint entry
  fingerprint="$(ci_scripts_fingerprint)"
  entry="$pr_head $fingerprint"
  if [[ ! -f "$VERIFIED_CI_CACHE_FILE" ]] || ! grep -Fxq "$entry" "$VERIFIED_CI_CACHE_FILE"; then
    printf '%s\n' "$entry" >> "$VERIFIED_CI_CACHE_FILE"
  fi
}

check_pr_snapshot() (
  local pr_head="$1"
  local snapshot
  snapshot=$(mktemp -d) || exit 1
  trap 'rm -rf -- "$snapshot"' EXIT
  git archive "$pr_head" | tar -xf - -C "$snapshot" || exit 1
  cd "$snapshot" || exit 1
  timeout --kill-after=30s "$CI_CHECK_TIMEOUT" bash "$SCRIPT_ROOT/scripts/ci/check.sh" all
)

verify_or_fix_ci() {
  local cycle="$1"
  local pr_number="$2"
  local pr_head="$3"
  local review_pass="$4"
  local attempt="$5"
  local ci_exit ci_started_at pr_branch current_head post_fix_head ci_log fix_log

  if [[ "$(get_pr_head "$pr_number")" != "$pr_head" ]]; then
    echo "[PARADA] O commit do PR #$pr_number mudou após a revisão."
    return 1
  fi
  if is_ci_head_verified "$pr_head"; then
    echo "[OK] CI local já verificado anteriormente para o PR #$pr_number ($pr_head). Pulando reexecução (use --force-ci para forçar)."
    return 0
  fi
  if ! bash "$SCRIPT_ROOT/scripts/ci/check.sh" preflight; then
    echo "[PARADA] O ambiente do CI local não está pronto para o PR #$pr_number."
    return 1
  fi

  ci_log="$LOG_DIR/cycle-${cycle}-local-ci-pr-${pr_number}-review-${review_pass}.log"
  ci_exit=0
  ci_started_at=$SECONDS
  echo "[$(date '+%H:%M:%S')] Executando CI local no PR #$pr_number ($pr_head, tentativa $attempt)..."
  check_pr_snapshot "$pr_head" 2>&1 | tee "$ci_log" || ci_exit=$?
  echo "[$(date '+%H:%M:%S')] CI local do PR #$pr_number finalizado (exit=$ci_exit, duração=$((SECONDS - ci_started_at))s)."

  if ! current_head=$(get_pr_head "$pr_number") || [[ "$current_head" != "$pr_head" ]]; then
    echo "[PARADA] O commit do PR #$pr_number mudou durante a verificação local ou não pôde ser confirmado."
    return 1
  fi
  if (( ci_exit == 0 )); then
    record_verified_ci_head "$pr_head" || return 1
    echo "[OK] CI local passou no PR #$pr_number ($pr_head). Log em $ci_log."
    return 0
  fi

  echo "[FALHA CI] CI local falhou no PR #$pr_number (exit=$ci_exit). Log em $ci_log."
  if (( attempt > MAX_CI_RETRIES )); then
    echo "[PARADA] Limite de tentativas de correção do CI ($MAX_CI_RETRIES) atingido para o PR #$pr_number."
    return 1
  fi
  if ! pr_branch=$(gh pr view "$pr_number" --json headRefName --jq '.headRefName') ||
    ! checkout_pr_branch "$pr_branch" || [[ "$(git rev-parse HEAD)" != "$pr_head" ]]; then
    echo "[PARADA] Não foi possível preparar a branch do PR #$pr_number no commit que falhou."
    return 1
  fi

  fix_log="$LOG_DIR/cycle-${cycle}-ci-fix-pr-${pr_number}-review-${review_pass}.log"
  run_agent "ci-fixer" \
    "Local CI failed on PR #$pr_number (branch $pr_branch, commit $pr_head). Read the log at $ci_log. Fix code failures following docs/agent-workflow.md and verify only the affected checks locally. Commit and push to $pr_branch. The new head goes back to review before full CI. For an environmental failure, report it without changing the PR. Stop all background tasks and exit." \
    "$fix_log" "$CI_FIX_TIMEOUT" || true

  if ! post_fix_head=$(get_pr_head "$pr_number") || [[ ! "$post_fix_head" =~ ^[0-9a-f]{40}$ ]]; then
    echo "[PARADA] Não foi possível confirmar o commit do PR #$pr_number após ci-fixer."
    return 1
  fi
  if [[ "$post_fix_head" == "$pr_head" ]]; then
    echo "[PARADA] ci-fixer encerrou sem enviar novo commit para o PR #$pr_number ($pr_head)."
    return 1
  fi

  echo "[OK] Correção do CI enviada para o PR #$pr_number. Revisando o novo commit..."
  return 2
}

approve_and_merge() {
  local pr_number="$1"
  local verified_head="$2"
  local review_output
  local review_body="Automated review passed: CI green, specs and tests verified."

  if [[ "$(get_pr_head "$pr_number")" != "$verified_head" ]]; then
    echo "[PARADA] O commit do PR #$pr_number mudou antes da aprovação."
    return 1
  fi
  if ! review_output=$(gh pr review "$pr_number" --approve --body "$review_body" 2>&1); then
    case "$review_output" in
      *"Can not approve your own pull request"*|*"Cannot approve your own pull request"*)
        gh pr comment "$pr_number" --body "$review_body" || return 1
        ;;
      *)
        echo "$review_output" >&2
        return 1
        ;;
    esac
  fi
  gh pr merge "$pr_number" --squash --delete-branch --match-head-commit "$verified_head" || return 1
  [[ "$(gh pr view "$pr_number" --json state --jq '.state')" == "MERGED" ]]
}

parse_agent_result() {
  local log_file="$1"
  local key="$2"
  local values="$3"
  # Accept standalone result lines wrapped in Markdown bold or backticks.
  sed -nE "s/^[[:space:]*\x60]*${key}:[[:space:]]*(${values})[[:space:]*\x60]*$/\1/p" "$log_file" | tail -n 1
}

echo "[INFO] Orquestrador iniciado (AGENT_CLI=$AGENT_CLI, MAX_CYCLES=$MAX_CYCLES, MAX_CI_RETRIES=$MAX_CI_RETRIES, MAX_PR_RETRIES=$MAX_PR_RETRIES)."

declare -A ROLE_SKILLS
if (( MAX_CYCLES > 0 )); then
  # Read the launcher checkout once before switching branches, including older PRs.
  for role in executor ci-fixer reviewer blocker-checker; do
    skill_file="$SCRIPT_ROOT/.agents/skills/$role/SKILL.md"
    if [[ ! -s "$skill_file" ]] || ! ROLE_SKILLS[$role]="$(cat -- "$skill_file")"; then
      echo "[ERRO] Não foi possível carregar a skill do agente '$role': $skill_file" >&2
      exit 1
    fi
  done
  ROLE_SKILLS[reviewer]+=$'\n\n'"$(cat -- "$SCRIPT_ROOT/docs/agent-reviewer.md")"
fi

for ((cycle=1; cycle<=MAX_CYCLES; cycle++)); do
  echo "=========================================="
  echo "CICLO $cycle de $MAX_CYCLES - $(date '+%Y-%m-%d %H:%M:%S')"
  echo "=========================================="

  ensure_clean_main

  # Verifica se ainda há issues abertas no repositório
  OPEN_ISSUES=$(gh issue list --state open --limit 1 --json number --jq 'length')
  if [[ "$OPEN_ISSUES" -eq 0 ]]; then
    echo "[CONCLUÍDO] Nenhuma issue aberta restante. Encerrando loop."
    break
  fi

  # Verifica se já existe um PR aberto antes de iniciar novo executor
  EXISTING_PR=$(gh pr list --state open --limit 1 --json number --jq '.[0].number // empty')

  if [[ -z "$EXISTING_PR" ]]; then
    EXEC_LOG="$LOG_DIR/cycle-${cycle}-executor.log"
    EXEC_EXIT=0
    run_agent "executor" \
      "You are running under the orchestrator. Leave the full CI suite to the launcher, which runs it after a clean review of your pushed PR head. Verify locally with the build, format check, relevant tests, and focused manual checks from docs/agent-workflow.md. Stop all background tasks before finishing. When finished and the PR is open, exit immediately." \
      "$EXEC_LOG" \
      "$AGENT_TIMEOUT" || EXEC_EXIT=$?
  else
    echo "[INFO] PR #$EXISTING_PR já estava aberto. Retomando fluxo a partir dele."
  fi

  # Confirma se um PR foi aberto
  PR_NUMBER=$(gh pr list --state open --limit 1 --json number --jq '.[0].number // empty')
  if [[ -z "$PR_NUMBER" ]]; then
    echo "[PARADA] O agente executor encerrou, mas nenhum PR aberto foi encontrado (possível bloqueio de milestone ou erro). Verifique $LOG_DIR."
    exit 1
  fi

  ci_attempt=1
  blocker_repairs=0
  for ((review_pass=1; ; review_pass++)); do
    ensure_clean_main
    if ! REVIEWED_HEAD=$(get_pr_head "$PR_NUMBER") || [[ ! "$REVIEWED_HEAD" =~ ^[0-9a-f]{40}$ ]] ||
      ! git fetch origin "refs/pull/$PR_NUMBER/head" ||
      [[ "$(git rev-parse FETCH_HEAD)" != "$REVIEWED_HEAD" ]]; then
      echo "[PARADA] Não foi possível preparar o commit para revisão do PR #$PR_NUMBER."
      exit 1
    fi

    REV_LOG="$LOG_DIR/cycle-${cycle}-reviewer-pr-${PR_NUMBER}-attempt-${review_pass}.log"
    REV_EXIT=0
    run_agent "reviewer" \
      "Review PR #$PR_NUMBER at commit $REVIEWED_HEAD using the orchestrated review instructions above. Report confirmed blockers before full CI. For a clean review, return REVIEW_RESULT: READY_FOR_CI. The launcher handles full CI, approval, and merge. Stop all background tasks and exit after reporting your result." \
      "$REV_LOG" "$REVIEWER_TIMEOUT" || REV_EXIT=$?

    PR_STATE=$(gh pr view "$PR_NUMBER" --json state --jq '.state')
    if [[ "$PR_STATE" != "OPEN" || "$(get_pr_head "$PR_NUMBER")" != "$REVIEWED_HEAD" ]]; then
      echo "[PARADA] O PR #$PR_NUMBER mudou durante a revisão. Verifique $REV_LOG."
      exit 1
    fi

    REVIEW_RESULT="$(parse_agent_result "$REV_LOG" REVIEW_RESULT 'READY_FOR_CI|REJECTED')"
    if [[ "$REV_EXIT" -ne 0 || -z "$REVIEW_RESULT" ]]; then
      echo "[PARADA] Revisão do PR #$PR_NUMBER incompleta (exit=$REV_EXIT, resultado='${REVIEW_RESULT:-NONE}'). Verifique $REV_LOG."
      exit 1
    fi

    if [[ "$REVIEW_RESULT" == "READY_FOR_CI" ]]; then
      CI_RESULT=0
      verify_or_fix_ci "$cycle" "$PR_NUMBER" "$REVIEWED_HEAD" "$review_pass" "$ci_attempt" || CI_RESULT=$?
      case "$CI_RESULT" in
        0)
          if ! approve_and_merge "$PR_NUMBER" "$REVIEWED_HEAD"; then
            echo "[PARADA] Não foi possível aprovar e fazer merge do PR #$PR_NUMBER ($REVIEWED_HEAD)."
            exit 1
          fi
          break
          ;;
        2)
          ci_attempt=$((ci_attempt + 1))
          continue
          ;;
        *) exit 1 ;;
      esac
    fi

    if (( blocker_repairs >= MAX_PR_RETRIES )); then
      echo "[PARADA] Limite de tentativas de correção de blockers do PR ($MAX_PR_RETRIES) atingido para o PR #$PR_NUMBER. Verifique $REV_LOG."
      exit 1
    fi
    blocker_repairs=$((blocker_repairs + 1))

    # Faz checkout na branch do PR e aciona o agente validador/corretor de blockers
    PR_BRANCH=$(gh pr view "$PR_NUMBER" --json headRefName --jq '.headRefName')
    if ! checkout_pr_branch "$PR_BRANCH" || [[ "$(git rev-parse HEAD)" != "$REVIEWED_HEAD" ]]; then
      echo "[PARADA] Não foi possível preparar o commit revisado ($REVIEWED_HEAD) do PR #$PR_NUMBER."
      exit 1
    fi

    CHECK_LOG="$LOG_DIR/cycle-${cycle}-blocker-check-pr-${PR_NUMBER}-attempt-${review_pass}.log"
    CHECK_EXIT=0
    run_agent "blocker-checker" \
      "Validate the blocking review just posted on PR #$PR_NUMBER (branch $PR_BRANCH, reviewed commit $REVIEWED_HEAD). The reviewer log is at $REV_LOG. Use the PR comment as the source of the findings and verify only affected checks locally. The pushed repair goes back to review before full CI." \
      "$CHECK_LOG" \
      "$BLOCKER_CHECK_TIMEOUT" || CHECK_EXIT=$?

    BLOCKER_VERDICT="$(parse_agent_result "$CHECK_LOG" BLOCKER_CHECK_RESULT 'INVALID|FIXED')"

    if [[ "$BLOCKER_VERDICT" == "INVALID" ]]; then
      echo "[PARADA] Blocker do PR #$PR_NUMBER considerado INVÁLIDO pelo agente validador. Encerrando para intervenção manual. Verifique $CHECK_LOG."
      exit 2
    fi

    if [[ "$CHECK_EXIT" -ne 0 || "$BLOCKER_VERDICT" != "FIXED" ]]; then
      echo "[PARADA] Agente validador de blocker para o PR #$PR_NUMBER encerrou sem confirmação de correção (exit=$CHECK_EXIT, verdict='${BLOCKER_VERDICT:-NONE}'). Encerrando para intervenção manual. Verifique $CHECK_LOG."
      exit 1
    fi

    if ! POST_FIX_HEAD=$(get_pr_head "$PR_NUMBER") || [[ ! "$POST_FIX_HEAD" =~ ^[0-9a-f]{40}$ ]]; then
      echo "[PARADA] Não foi possível confirmar o commit do PR #$PR_NUMBER após a correção."
      exit 1
    fi
    if [[ "$POST_FIX_HEAD" == "$REVIEWED_HEAD" ]]; then
      echo "[PARADA] PR #$PR_NUMBER segue no commit rejeitado ($REVIEWED_HEAD). Verifique $CHECK_LOG."
      exit 1
    fi

    echo "[OK] Blocker do PR #$PR_NUMBER validado e corrigido (tentativa $blocker_repairs/$MAX_PR_RETRIES). Revisando o novo commit..."
    ci_attempt=1
  done

  echo "[OK] PR #$PR_NUMBER aprovado e mergeado. Preparando próximo ciclo..."
  sleep "$CYCLE_SLEEP_SECONDS"
done

echo "Orquestração finalizada."
