#!/bin/bash
# curl -fsSL https://orch.combinaut.com/install | bash
main() {
  set -eu
  clear_progress() {
    if [ "$shown" = terminal ]; then printf '\r\033[K' >&2 || :; fi
  }

  show_progress() {
    if [ ! -t 2 ]; then
      if [ -z "$shown" ]; then echo 'Downloading orch...' >&2; fi
      shown=plain
      return
    fi
    local size=0
    if [ -f "$stage/orch" ]; then size=$(wc -c < "$stage/orch") || size=0; fi
    if [ "$size" -gt 0 ] && [ -z "$total" ]; then
      total=$(awk '
        /^HTTP\// { length_bytes=0; chunked=0 }
        tolower($1) == "transfer-encoding:" { chunked=1 }
        tolower($1) == "content-length:" { sub(/\r$/, "", $2); length_bytes=($2 ~ /^[0-9]+$/ ? $2 : 0) }
        END { if (!chunked && length_bytes + 0 > 0 && length_bytes + 0 <= 209715200) printf "%.0f", length_bytes }
      ' "$stage/headers" 2> /dev/null) || total=0
      total=${total:-0}
    fi
    shown=terminal
    printf '\r\033[KDownloading orch  ' >&2
    if [ "${total:-0}" -ge "$size" ] && [ "${total:-0}" -gt 0 ]; then
      printf '%d%%  (%d of %d MB)' "$((size * 100 / total))" "$((size / 1000000))" "$((total / 1000000))" >&2
    else
      printf '%d MB' "$((size / 1000000))" >&2
    fi
  }

  cancel_download() {
    clear_progress
    kill -TERM "$pid" 2> /dev/null || :
    wait "$pid" || :
    exit "$1"
  }

  download_binary() {
    local pid status shown='' total='' next=3
    SECONDS=0
    curl -qfsSL --proto '=https' --max-redirs 5 --connect-timeout 30 --speed-limit 1024 --speed-time 60 \
      --dump-header "$stage/headers" --max-filesize 209715200 -o "$stage/orch" "$url" 2> "$stage/error" &
    pid=$!
    trap '' PIPE
    trap 'cancel_download 129' HUP
    trap 'cancel_download 130' INT
    trap 'cancel_download 143' TERM
    while kill -0 "$pid" 2> /dev/null; do
      if [ "$SECONDS" -ge "$next" ]; then
        show_progress || :
        next=$((SECONDS + 1))
      fi
      sleep 0.1 || sleep 1 || break
    done
    status=0
    wait "$pid" || status=$?
    trap - HUP INT TERM
    clear_progress
    cat "$stage/error" >&2 || :
    if [ "$status" = 28 ]; then
      echo 'The download stalled or could not connect. Check your connection and run it again.' >&2 || :
    fi
    trap - PIPE
    return "$status"
  }

  fingerprint() {
    local id hash
    if [ "$(uname -s)" = Darwin ]; then
      id=$(stat -f '%d:%i' "$1")
    else
      id=$(stat -c '%d:%i' "$1")
    fi
    if command -v sha256sum > /dev/null; then
      hash=$(sha256sum "$1")
    else
      hash=$(shasum -a 256 "$1")
    fi
    printf 'orch-v2:%s:%s\n' "$id" "${hash%% *}"
  }

  reserve() {
    local name=orch.previous n=0 free='' owned='' marker managed=''
    if [ -f "$bin/orch" ] && [ ! -L "$bin/orch" ] && [ -f "$installed" ] && [ ! -L "$installed" ]; then
      if fingerprint "$bin/orch" | cmp -s - "$installed"; then managed=yes; fi
    fi
    while [ "$n" -lt 1000 ]; do
      marker="$bin/.$name.owner"
      if [ -n "$managed" ] && [ -f "$marker" ] && [ ! -L "$marker" ] && [ -f "$bin/$name" ] && [ ! -L "$bin/$name" ]; then
        if fingerprint "$bin/$name" | cmp -s - "$marker"; then
          owned=$name
          break
        fi
      elif [ -z "$free" ] && [ ! -e "$bin/$name" ] && [ ! -L "$bin/$name" ] && [ ! -e "$marker" ] && [ ! -L "$marker" ]; then
        free=$name
      fi
      n=$((n + 1))
      name=orch.previous.$n
    done
    name=${owned:-$free}
    if [ -z "$name" ]; then
      echo 'Could not reserve backup path for existing orch' >&2
      exit 1
    fi
    backup="$bin/$name"
    marker="$bin/.$name.owner"
    if [ -L "$bin/orch" ]; then
      cp -P "$bin/orch" "$stage/previous"
      mv -f "$stage/previous" "$backup"
      return
    fi
    if [ -z "$managed" ]; then
      ln "$bin/orch" "$backup"
      return
    fi
    fingerprint "$bin/orch" > "$stage/owner"
    if [ -n "$owned" ]; then
      ln "$bin/orch" "$stage/previous"
      mv -f "$stage/previous" "$backup"
      mv -f "$stage/owner" "$marker"
    else
      ln "$bin/orch" "$backup"
      ln "$stage/owner" "$marker"
    fi
  }

  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    *)
      echo 'orch supports Macs with Apple silicon and Linux on ARM64 or x86_64.' >&2; exit 1
      ;;
  esac
  bin="${HOME:?}/.local/bin"
  installed="$bin/.orch.installed"
  url="https://github.com/combinaut/ai-agent-orchestration/releases/latest/download/orch-$target"
  mkdir -p "$bin"
  stage=$(mktemp -d "$bin/.orch-get.XXXXXXXX")
  trap 'rm -f "$stage/headers" "$stage/error" "$stage/orch" "$stage/checksum" "$stage/previous" "$stage/owner" "$stage/installed"; rmdir "$stage"' EXIT
  curl -qfsSL --proto '=https' --max-redirs 5 --max-time 90 --max-filesize 4096 -o "$stage/checksum" "$url.sha256"
  test -s "$stage/checksum"
  download_binary
  test -s "$stage/orch"
  if command -v sha256sum > /dev/null; then
    digest=$(sha256sum "$stage/orch")
  else
    digest=$(shasum -a 256 "$stage/orch")
  fi
  expected=$(awk 'NR==1 {print $1}' "$stage/checksum")
  if [ "${digest%% *}" != "$expected" ]; then
    echo 'orch release checksum mismatch' >&2
    exit 1
  fi
  chmod 755 "$stage/orch"
  test ! -d "$bin/orch"
  if [ -f "$bin/orch" ] && [ ! -L "$bin/orch" ] && cmp -s "$stage/orch" "$bin/orch"; then
    chmod 755 "$bin/orch"
  else
    if [ -e "$bin/orch" ] || [ -L "$bin/orch" ]; then
      reserve
      printf 'Backed up existing %s to %s\n' "$bin/orch" "$backup"
    fi
    fingerprint "$stage/orch" > "$stage/installed"
    mv -f "$stage/orch" "$bin/orch"
    if [ ! -e "$installed" ] && [ ! -L "$installed" ]; then
      ln "$stage/installed" "$installed"
    elif [ -f "$installed" ] && [ ! -L "$installed" ] && grep -q '^orch-v2:' "$installed"; then
      mv -f "$stage/installed" "$installed"
    fi
  fi
  printf 'Installed %s\n' "$bin/orch"
  if [[ $(command -v orch) != "$bin/orch" ]]; then
    echo 'Add ~/.local/bin to the front of your PATH.'
    echo "export PATH=\"\$HOME/.local/bin:\$PATH\""
  fi
  if [ "${1:-}" = --no-setup ]; then return; fi
  if [ -t 1 ] && (: < /dev/tty) 2> /dev/null; then
    PATH="$bin:$PATH" "$bin/orch" setup <&1
  else
    echo 'Run orch setup'
  fi
}

{ main "$@"; }
