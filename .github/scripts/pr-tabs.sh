#!/usr/bin/env bash
# Fails when a committed build is stale: chrome/pr-tabs/extension or web/remote/dist.
set -euo pipefail

cd "$(dirname "$0")/../.." || exit 1

pnpm install --frozen-lockfile
generated=$(mktemp -d)
TS_RS_EXPORT_DIR="$generated" cargo test --locked --features remote --lib export_remote_types
(cd "$generated" && git apply --whitespace=nowarn -) < .github/scripts/remote-types.patch
diff -ru "$generated" web/remote/src/types
pnpm --dir web/remote lint
pnpm --dir web/remote typecheck
pnpm --dir web/remote test
pnpm --dir web/remote build

files=$(cd web/remote/dist && find . -type f | LC_ALL=C sort | tr '\n' ' ')
[ "$files" = "./app.css ./app.js ./app.webmanifest ./h180.png ./h192.png ./h512.png ./index.html ./licenses.txt " ] || {
  printf 'Unexpected app files: %s\n' "$files" >&2
  exit 1
}
bytes=$(cat web/remote/dist/* | wc -c)
[ "$bytes" -le 409600 ] || {
  printf 'The app has %s bytes, the limit is 409600.\n' "$bytes" >&2
  exit 1
}

fail_when_stale() {
  local stale
  stale=$(git status --porcelain --untracked-files=all -- "$1")
  [ -z "$stale" ] && return
  printf 'The committed build is stale. Build it again and commit %s:\n%s\n' "$1" "$stale" >&2
  git diff --stat -- "$1" >&2
  exit 1
}
fail_when_stale web/remote/dist

if [ -n "${CI:-}" ]; then
  pnpm --dir web/remote exec playwright-core install --with-deps webkit chromium-headless-shell
fi
pnpm --dir web/remote test:browser

cd chrome/pr-tabs || exit 1
pnpm lint
pnpm typecheck
pnpm test
pnpm build
fail_when_stale extension
