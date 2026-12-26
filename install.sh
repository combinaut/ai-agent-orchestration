#!/bin/bash
# The legacy updater runs this file after fast-forwarding its installed clone.
set -eu

guide() {
  cat >&2 << 'USAGE'
Install with /bin/bash -c "$(curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh)"
USAGE
  echo 'Then run ~/.local/bin/orch setup. Use orch setup --help for current options.' >&2
  exit 1
}

restore() {
  local old head status
  [ "$(git symbolic-ref -q HEAD)" = refs/heads/main ] || return 1
  [ "$(git rev-parse --symbolic-full-name '@{u}')" = refs/remotes/origin/main ] || return 1
  head=$(git rev-parse HEAD) || return 1
  [ "$head" = "$(git rev-parse '@{u}')" ] || return 1
  case "$(git reflog -1 --format=%gs HEAD)" in
    'pull --ff-only --quiet: Fast-forward' | 'merge @{u}: Fast-forward') ;;
    *) return 1 ;;
  esac
  old=$(git rev-parse --verify 'HEAD@{1}') || return 1
  [ "$old" = "$(git rev-parse --verify ORIG_HEAD)" ] || return 1
  git merge-base --is-ancestor "$old" "$head" || return 1
  git cat-file -e "$old:hooks/guard-bash.py" || return 1
  status=$(git status --porcelain --untracked-files=normal) || return 1
  [ -z "$status" ] || return 1
  git checkout -q --no-overwrite-ignore -B main "$old"
}

bridge() {
  local installer lock="$HOME/.claude/.orch-install.lock"
  [ -n "${BASH_SOURCE[0]:-}" ] || guide
  case "${1:-}" in --print-repo-path | --help | -h) guide ;; esac
  cd "$(dirname "${BASH_SOURCE[0]}")"
  [ -f get.sh ] && [ -d .git ] || guide
  installer=$(cat get.sh)
  if ! restore; then
    echo 'Cannot verify a clean legacy update. Check the clone and its Git history.' >&2
    guide
  fi
  if [ "${1:-}" = --stage=link ]; then
    shift
    if [ "$(readlink "$lock" || :)" = "$$" ]; then unlink "$lock"; fi
  fi
  if [ "$#" -gt 0 ]; then
    echo 'The old checkout is restored. Run orch setup separately for installer options.' >&2
    guide
  fi
  echo 'Old checkout restored. Downloading orch...'
  if ! /bin/bash -c "$installer"; then
    if [ "$(uname -s)-$(uname -m)" = Darwin-x86_64 ]; then
      echo 'ERROR: Intel Macs are unsupported. The old kit is restored.' >&2
    else
      echo 'ERROR: No usable download. The old kit is restored. Retry Update later.' >&2
    fi
    exit 1
  fi
  if ! ORCH_LEGACY_UPDATE=1 "$HOME/.local/bin/orch" setup < /dev/null; then
    echo 'Setup failed. The old checkout was restored. Check the error and retry Update.' >&2
    exit 1
  fi
  if [ "${ORCH_INSTALL_PROGRESS:-}" = 1 ]; then
    echo '@step done Restart Herdr and sign in. Run orch setup for remaining choices.'
  fi
  echo 'Installed orch. Restart Herdr and sign in. Run orch setup for remaining choices.'
}

bridge "$@"
