#!/bin/sh
set -eu
printf '%s|%s\n' "${HERDR_SOCKET_PATH-}" "$*" >> "$PR_TABS_FIXTURE/herdr.calls"
case "${HERDR_MODE-}:$*" in
  failed:*)
    echo 'server not running' >&2; exit 1
    ;;
  timeout:*) exec /bin/sleep 60 ;;
  oversized:*) exec /usr/bin/head -c 1048577 /dev/zero ;;
  no_architect:'pane list') exec /bin/cat "$PR_TABS_FIXTURE/no_architect.json" ;;
  *:'workspace list') exec /bin/cat "$PR_TABS_FIXTURE/workspaces.json" ;;
  *:'pane list') exec /bin/cat "$PR_TABS_FIXTURE/panes.json" ;;
  no_agents:'agent list')
    echo 'server not running' >&2; exit 1
    ;;
  *:'agent list') exec /bin/cat "$PR_TABS_FIXTURE/agents.json" ;;
  *:'agent focus '* | *:'workspace focus '*) ;;
  *) exit 2 ;;
esac
