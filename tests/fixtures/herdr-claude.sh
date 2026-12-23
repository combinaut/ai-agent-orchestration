#!/bin/sh
case "$*" in
  'integration status')
    hook="$CLAUDE_CONFIG_DIR/hooks/herdr-agent-state.sh"
    if [ ! -f "$hook" ]; then
      state='not installed'
    elif grep -q old "$hook"; then
      state='outdated (v10 < v11)'
    else state='current (v11)'; fi
    printf 'claude: %s (%s)\n' "$state" "$hook"
    ;;
  'integration install claude')
    hook="$CLAUDE_CONFIG_DIR/hooks/herdr-agent-state.sh"
    mkdir -p "${hook%/*}"
    printf 'fake hook\n' > "$hook"
    settings="$CLAUDE_CONFIG_DIR/settings.json"
    if [ -n "$FAIL_HOOK" ]; then
      printf '{"partial":true}\n' > "$settings"
      echo "could not install hook" >&2
      exit 1
    fi
    test -f "$settings" || echo '{}' > "$settings"
    jq --arg cmd "bash '$hook' session" '
     .hooks.SessionStart |= ((. // []) | map(.hooks |= map(select(.command != $cmd)))) + [{"matcher":"startup","hooks":[{"type":"command","command":$cmd}]}]
   ' "$settings" > "$settings.tmp" && mv "$settings.tmp" "$settings"
    ;;
  'integration uninstall claude')
    hook="$CLAUDE_CONFIG_DIR/hooks/herdr-agent-state.sh"
    settings="$CLAUDE_CONFIG_DIR/settings.json"
    jq --arg cmd "bash '$hook' session" '
     .hooks.SessionStart |= map(.hooks |= map(select(.command != $cmd))) | .hooks.SessionStart |= map(select(.hooks != []))
   ' "$settings" > "$settings.tmp" && mv "$settings.tmp" "$settings" && rm -f "$hook"
    ;;
esac
