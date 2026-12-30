#!/usr/bin/env bash
set -euo pipefail

target=$1
tag=$2
asset="orch-$target"
binary="target/$target/release/orch"

size=$(wc -c < "$binary")
if ((size == 0 || size > 16777216)); then
  echo 'The release binary must fit within 16 MiB until installed copies of orch through v1.6.2 accept 200 MiB.' >&2
  exit 1
fi
if [ "$("$binary" --version)" != "orch ${tag#v}" ]; then
  echo "The binary version does not match $tag." >&2
  exit 1
fi
mkdir -p dist
cp "$binary" "dist/$asset"
cd dist
if command -v sha256sum > /dev/null; then
  sha256sum "$asset" > "$asset.sha256"
else
  shasum -a 256 "$asset" > "$asset.sha256"
fi
