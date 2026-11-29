# shellcheck shell=bash
# write_codex_rollout <file> <python> <used percent> <seconds until reset>: a Codex session file whose last token_count carries that weekly window.
write_codex_rollout() {
  mkdir -p "$(dirname "$1")"
  "$2" -c 'import json,sys,time
row = {"type": "event_msg", "payload": {"type": "token_count", "rate_limits": {"primary": {"used_percent": float(sys.argv[2]), "window_minutes": 10080, "resets_at": int(time.time()) + int(sys.argv[3])}}}}
open(sys.argv[1], "w").write(json.dumps(row) + "\n")' "$1" "$3" "$4"
}
