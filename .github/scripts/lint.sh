#!/usr/bin/env bash
set -uo pipefail

status=0
git ls-files -z '*.sh' | xargs -0 shellcheck || status=1
git ls-files -z '*.sh' | xargs -0 shfmt -i 2 -ci -sr -d || status=1
git ls-files -z '*.md' ':!CHANGELOG.md' | xargs -0 rumdl check || status=1
git ls-files -z '*.md' ':!CHANGELOG.md' | xargs -0 lychee --offline || status=1
.github/scripts/check-homebrew.sh "$@" || status=1
exit "$status"
