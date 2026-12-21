#!/bin/bash
# kit=$(curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh) && test -n "$kit" && /bin/bash -c "$kit" orch-get
set -eu

download() {
  curl -qfsSL --proto '=https' --max-redirs 5 --max-time 90 --max-filesize "$3" -o "$2" "$1"
  test -s "$2"
}

main() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    *)
      echo 'orch supports macOS and Linux on x86_64 or ARM64' >&2; exit 1
      ;;
  esac
  bin="${HOME:?}/.local/bin"
  url="https://github.com/combinaut/ai-agent-orchestration/releases/latest/download/orch-$target"
  mkdir -p "$bin"
  stage=$(mktemp -d "$bin/.orch-get.XXXXXXXX")
  trap 'rm -f "$stage/orch" "$stage/checksum"; rmdir "$stage"' EXIT
  download "$url.sha256" "$stage/checksum" 4096
  download "$url" "$stage/orch" 16777216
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
  mv -f "$stage/orch" "$bin/orch"
  export PATH="$bin:$PATH"
  if [ -z "${BASH_SOURCE[0]-}" ] && [[ $- != *c* ]] && { : < /dev/tty; } 2> /dev/null; then
    "$bin/orch" setup "$@" < /dev/tty
  else
    "$bin/orch" setup "$@"
  fi
}

{ main "$@"; }
