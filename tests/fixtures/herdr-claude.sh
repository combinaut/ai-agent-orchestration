#!/bin/sh
case "$3" in
  codex)
    hook="$CODEX_HOME/herdr-agent-state.sh"
    settings="$CODEX_HOME/hooks.json"
    ;;
  *)
    hook="$CLAUDE_CONFIG_DIR/hooks/herdr-agent-state.sh"
    settings="$CLAUDE_CONFIG_DIR/settings.json"
    ;;
esac
status() {
  hook=$2
  if [ ! -f "$hook" ]; then
    state='not installed'
  elif grep -q old "$hook"; then
    state='outdated (v10 < v11)'
  else state='current (v11)'; fi
  printf '%s: %s (%s)\n' "$1" "$state" "$hook"
}
case "$*" in
  'integration status')
    status claude "$CLAUDE_CONFIG_DIR/hooks/herdr-agent-state.sh"
    status codex "$CODEX_HOME/herdr-agent-state.sh"
    ;;
  'integration install claude' | 'integration install codex')
    mkdir -p "${hook%/*}"
    printf 'fake hook\n' > "$hook"
    if [ "$3" = codex ]; then
      printf '[features]\nhooks = true\n' > "$CODEX_HOME/config.toml"
    fi
    if [ "$FAIL_HOOK" = "$3" ]; then
      printf '{"partial":true}\n' > "$settings"
      echo "could not install hook" >&2
      exit 1
    fi
    test -f "$settings" || echo '{}' > "$settings"
    jq --arg cmd "bash '$hook' session" '
     .hooks.SessionStart |= ((. // []) | map(.hooks |= map(select(.command != $cmd)))) + [{"matcher":"startup","hooks":[{"type":"command","command":$cmd}]}]
   ' "$settings" > "$settings.tmp" && mv "$settings.tmp" "$settings"
    ;;
  'integration uninstall claude' | 'integration uninstall codex')
    jq --arg cmd "bash '$hook' session" '
     .hooks.SessionStart |= map(.hooks |= map(select(.command != $cmd))) | .hooks.SessionStart |= map(select(.hooks != []))
   ' "$settings" > "$settings.tmp" && mv "$settings.tmp" "$settings" && rm -f "$hook"
    ;;
esac
