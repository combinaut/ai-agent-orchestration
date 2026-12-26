#!/bin/bash
# The legacy updater runs this file after fast-forwarding its installed clone.
set -eu

guide() {
  cat >&2 << 'USAGE'
Install with /bin/bash -c "$(curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh)"
USAGE
  echo 'Without a terminal, run ~/.local/bin/orch setup later. Use orch setup --help for current options.' >&2
  exit 1
}

restore() {
  local head old=$1
  [ "$(git symbolic-ref -q HEAD)" = refs/heads/main ] || return 1
  head=$(git rev-parse HEAD) || return 1
  [ "$head" = "$(git rev-parse '@{u}')" ] || return 1
  git merge-base --is-ancestor "$old" "$head" || return 1
  recovery="-B main"
  git checkout -q --no-overwrite-ignore -B main "$old" ||
    [ "$(git rev-parse HEAD)" = "$old" ]
}

bridge() {
  local installer old folder recovery=--detach lock="$HOME/.claude/.orch-install.lock"
  [ -n "${BASH_SOURCE[0]:-}" ] || guide
  case "${1:-}" in --print-repo-path | --help | -h) guide ;; esac
  cd "$(dirname "${BASH_SOURCE[0]}")"
  [ -f get.sh ] && [ -e .git ] || guide
  installer=$(cat get.sh)
  old=$(git rev-parse --verify ORIG_HEAD 2> /dev/null) || guide
  git cat-file -e "$old:hooks/guard-bash.py" 2> /dev/null || guide
  if ! restore "$old" 2> /dev/null; then
    printf -v folder '%q' "$PWD"
    if [[ $PWD == "$HOME/"* ]]; then
      printf -v folder '%s/%q' '~' "${PWD#"$HOME"/}"
    fi
    echo "ERROR: Bash guard is off until the old kit is restored. Save local changes, then run git -C $folder checkout --no-overwrite-ignore $recovery $old" >&2
    exit 1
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
  local bin="$HOME/.local/bin" fresh=no reason
  if [[ ! -e $bin/orch && ! -L $bin/orch && ! -e $bin/.orch.installed && ! -L $bin/.orch.installed ]]; then
    fresh=yes
  fi
  local download backup=''
  if ! download=$(/bin/bash -c "$installer" get.sh --no-setup); then
    if [ "$(uname -s)-$(uname -m)" = Darwin-x86_64 ]; then
      echo 'ERROR: Intel Macs are unsupported. The old kit is restored.' >&2
    else
      echo 'ERROR: No usable download. The old kit is restored. Retry Update later.' >&2
    fi
    exit 1
  fi
  printf '%s\n' "$download"
  if [[ $download == "Backed up existing "* ]]; then
    backup=" ${download%%$'\n'*}."
  fi
  local installed=''
  if [ "$fresh" = yes ]; then installed=$(cksum "$bin/orch" "$bin/.orch.installed") || installed=''; fi
  log=$(mktemp -d)
  trap 'rm -f "$log/out" "$log/err"; rmdir "$log"' EXIT
  set -o pipefail
  if ! ORCH_LEGACY_UPDATE=1 "$bin/orch" setup < /dev/null 2> "$log/err" | tee "$log/out"; then
    reason=$(cat "$log/err")
    reason=${reason#orch: }
    echo "ERROR: Setup failed. ${reason//$'\n'/ }$backup" >&2
    if [[ -n $installed && -n $reason && $reason != *'Incomplete rollback'* ]] &&
      [ "$installed" = "$(cksum "$bin/orch" "$bin/.orch.installed")" ]; then
      rm -f "$bin/orch" "$bin/.orch.installed"
    fi
    exit 1
  fi
  cat "$log/err" >&2
  local next='Restart Herdr and sign in. Run orch setup for remaining choices.'
  if [[ $(command -v orch) != "$bin/orch" ]]; then
    next='Add ~/.local/bin to the front of PATH. '"$next"
  fi
  if grep -q '^Codex .* /hooks ' "$log/out"; then
    next="$next Trust the Bash guard in Codex with /hooks."
  fi
  if [ "${ORCH_INSTALL_PROGRESS:-}" = 1 ]; then
    echo "@step done $next"
  fi
  echo "Installed orch. $next"
}

bridge "$@"
