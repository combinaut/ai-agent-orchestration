#!/usr/bin/env bats
# shellcheck disable=SC2030,SC2031,SC2154 # Bats runs each test in a subshell and assigns status and output.

setup() {
  ROOT=$(cd "$BATS_TEST_DIRNAME/.." && pwd -P)
  SCRIPT="$ROOT/coordinator/codex-start.sh"
  TMP=$(mktemp -d "${TMPDIR:-/tmp}/codex-start-bats.XXXXXX")
  PY=$(python3 -c 'import sys; print(sys.executable)')
  export HOME="$TMP/home"
  export PATH="$TMP/bin:$PATH"
  export HERDR_CALLS="$TMP/herdr.calls"
  export ORCH_CONFIG="$TMP/orchestration.toml"
  unset ORCH_CODEX_WORKER_MODEL ORCH_CODEX_SMART_MODEL
  unset ORCH_CODEX_WORKER_REASONING_EFFORT ORCH_CODEX_REVIEW_REASONING_EFFORT
  unset CODEX_HOME ORCH_CODEX_BUDGET_MARGIN_PCT ORCH_PROVIDERS
  mkdir -p "$HOME" "$TMP/bin"
  printf '[models]\ncodex_worker = "worker-model"\ncodex_smart = "smart-model"\n' >"$ORCH_CONFIG"
  cat >"$TMP/bin/herdr" <<'SH'
#!/bin/sh
printf '%s\n' "$*" >>"$HERDR_CALLS"
SH
  chmod +x "$TMP/bin/herdr"
}

teardown() {
  rm -rf "$TMP"
}

@test "the worker tier starts Codex with hook trust bypassed at medium reasoning effort" {
  run "$SCRIPT" w1 w1-p2 worker
  [ "$status" -eq 0 ]
  [ "$(cat "$HERDR_CALLS")" = "agent start w1 --kind codex --pane w1-p2 -- --no-daemon --dangerously-bypass-hook-trust --model worker-model -c allow_login_shell=false -c model_reasoning_effort=medium" ]
}

@test "the smart tier uses the smart model at medium reasoning effort" {
  run "$SCRIPT" w1 w1-p2 smart
  [ "$status" -eq 0 ]
  [ "$(cat "$HERDR_CALLS")" = "agent start w1 --kind codex --pane w1-p2 -- --no-daemon --dangerously-bypass-hook-trust --model smart-model -c allow_login_shell=false -c model_reasoning_effort=medium" ]
}

@test "the smart tier passes the configured reasoning effort" {
  printf '[models]\ncodex_smart = "smart-model"\ncodex_smart_reasoning_effort = "high"\n' >"$ORCH_CONFIG"
  run "$SCRIPT" w1 w1-p2 smart
  [ "$status" -eq 0 ]
  [ "$(cat "$HERDR_CALLS")" = "agent start w1 --kind codex --pane w1-p2 -- --no-daemon --dangerously-bypass-hook-trust --model smart-model -c allow_login_shell=false -c model_reasoning_effort=high" ]
}

@test "the worker tier passes its configured reasoning effort" {
  printf '[models]\ncodex_worker = "worker-model"\ncodex_worker_reasoning_effort = "low"\n' >"$ORCH_CONFIG"
  run "$SCRIPT" w1 w1-p2 worker
  [ "$status" -eq 0 ]
  [ "$(cat "$HERDR_CALLS")" = "agent start w1 --kind codex --pane w1-p2 -- --no-daemon --dangerously-bypass-hook-trust --model worker-model -c allow_login_shell=false -c model_reasoning_effort=low" ]
}

@test "the reviewer tier passes its configured reasoning effort on both models" {
  printf '\ncodex_review_reasoning_effort = "xhigh"\n' >>"$ORCH_CONFIG"
  run "$SCRIPT" w1 w1-p2 reviewer
  [ "$status" -eq 0 ]
  [ "$(cat "$HERDR_CALLS")" = "agent start w1 --kind codex --pane w1-p2 -- --no-daemon --dangerously-bypass-hook-trust --model worker-model -c allow_login_shell=false -c model_reasoning_effort=xhigh" ]
  rm "$HERDR_CALLS"
  run "$SCRIPT" w1 w1-p2 smart-reviewer
  [ "$status" -eq 0 ]
  [ "$(cat "$HERDR_CALLS")" = "agent start w1 --kind codex --pane w1-p2 -- --no-daemon --dangerously-bypass-hook-trust --model smart-model -c allow_login_shell=false -c model_reasoning_effort=xhigh" ]
}

@test "a reasoning effort that is not one lowercase word is refused" {
  for bad in "high xhigh" "-x" "High" ""; do
    run env ORCH_CODEX_SMART_REASONING_EFFORT="$bad" "$SCRIPT" w1 w1-p2 smart
    [ "$status" -eq 2 ]
    [[ "$output" == *"ORCH_CODEX_SMART_REASONING_EFFORT: must be one lowercase word"* ]]
  done
  [ ! -e "$HERDR_CALLS" ]
}

@test "extra arguments are refused" {
  run "$SCRIPT" w1 w1-p2 worker -s danger-full-access
  [ "$status" -eq 2 ]
  [ ! -e "$HERDR_CALLS" ]
}

@test "a bad tier, name or pane id is refused" {
  for args in "w1 w1-p2 other" "-s w1-p2 worker" "W1 w1-p2 worker" "w1 p2;x worker" "w1 -p2 worker"; do
    # shellcheck disable=SC2086 # The word split is the test input.
    run "$SCRIPT" $args
    [ "$status" -eq 2 ]
  done
  [ ! -e "$HERDR_CALLS" ]
}

@test "an unset model names the TOML key and environment variable for each tier" {
  printf '[models]\n' >"$ORCH_CONFIG"
  for tier in worker reviewer smart smart-reviewer; do
    case "$tier" in
      worker | reviewer) key=models.codex_worker variable=ORCH_CODEX_WORKER_MODEL ;;
      smart | smart-reviewer) key=models.codex_smart variable=ORCH_CODEX_SMART_MODEL ;;
    esac
    run "$SCRIPT" w1 w1-p2 "$tier"
    [ "$status" -eq 1 ]
    [ "$output" = "codex-start.sh: set $key ($variable) in $ORCH_CONFIG" ]
  done
  [ ! -e "$HERDR_CALLS" ]
}

@test "codex off in providers.enabled is refused" {
  printf '[providers]\nenabled = ["claude"]\n[models]\ncodex_worker = "worker-model"\n' >"$ORCH_CONFIG"
  run "$SCRIPT" w1 w1-p2 worker
  [ "$status" -eq 1 ]
  [ ! -e "$HERDR_CALLS" ]
}

# codex_week <used percent> <seconds until reset>: a Codex session file whose last token_count carries that weekly window.
codex_week() {
  mkdir -p "$HOME/.codex/sessions/2026/11/29"
  "$PY" -c 'import json,sys,time
row = {"type": "event_msg", "payload": {"type": "token_count", "rate_limits": {"primary": {"used_percent": float(sys.argv[2]), "window_minutes": 10080, "resets_at": int(time.time()) + int(sys.argv[3])}}}}
open(sys.argv[1], "w").write(json.dumps(row) + "\n")' "$HOME/.codex/sessions/2026/11/29/rollout-a.jsonl" "$1" "$2"
}

@test "weekly Codex use over pace refuses the start and names a Claude tier" {
  codex_week 86 518400
  run "$SCRIPT" w1 w1-p2 worker
  [ "$status" -eq 1 ]
  [[ "$output" == *'codex-start.sh: Codex weekly use 86% is over pace (24% allowed now'*'Use a Claude tier instead.'* ]]
  [ ! -e "$HERDR_CALLS" ]
}

@test "weekly Codex use on pace starts" {
  codex_week 20 518400
  run "$SCRIPT" w1 w1-p2 worker
  [ "$status" -eq 0 ]
  [ -s "$HERDR_CALLS" ]
}

@test "the margin setting moves the pace" {
  codex_week 30 518400
  printf '[budget]\ncodex_margin_pct = 20\n' >>"$ORCH_CONFIG"
  run "$SCRIPT" w1 w1-p2 worker
  [ "$status" -eq 0 ]
}

@test "unknown weekly Codex use starts and says so" {
  run "$SCRIPT" w1 w1-p2 worker
  [ "$status" -eq 0 ]
  [[ "$output" == *'codex weekly: unknown'*'starting anyway'* ]]
  [ -s "$HERDR_CALLS" ]
}
