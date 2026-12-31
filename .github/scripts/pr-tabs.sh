#!/usr/bin/env bash
# Fails when the committed build in extension/ is stale.
set -euo pipefail

cd "$(dirname "$0")/../.." || exit 1

pnpm install --frozen-lockfile
generated=$(mktemp -d)
TS_RS_EXPORT_DIR="$generated" cargo test --locked --features remote --lib export_remote_types
diff -ru "$generated" web/remote/src/types
pnpm --dir web/remote lint
pnpm --dir web/remote typecheck

cd chrome/pr-tabs || exit 1
pnpm lint
pnpm typecheck
pnpm test
pnpm build

stale=$(git status --porcelain --untracked-files=all -- extension)
if [ -n "$stale" ]; then
  printf 'The committed build is stale. Run pnpm build in chrome/pr-tabs and commit extension/:\n%s\n' "$stale" >&2
  git diff --stat -- extension >&2
  exit 1
fi
