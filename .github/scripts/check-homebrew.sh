#!/usr/bin/env bash
set -euo pipefail

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch"/{scripts,homebrew,dist,bin,tap}
cp .github/scripts/update-homebrew.sh "$scratch/scripts/"
cp .github/homebrew/orch.rb.template "$scratch/homebrew/"
cd "$scratch"

cat > bin/git << 'GIT'
#!/bin/sh
echo "$*" >> "$HOME/git.log"
case "$*" in
  'add Formula/orch.rb'|'diff --cached --quiet') exit 0 ;;
  *) exit 1 ;;
esac
GIT
printf '#!/bin/sh\nexit 1\n' > bin/gh
chmod +x bin/git bin/gh

generate() {
  env -i HOME="$PWD" PATH="$PWD/bin:/usr/bin:/bin" RELEASE_TAG=v1.2.3 \
    GITHUB_REPOSITORY=combinaut/ai-agent-orchestration scripts/update-homebrew.sh
}

homepage=https://github.com/combinaut/ai-agent-orchestration
printf 'homepage "%s"\nversion "1.2.3"\n' "$homepage" > expected
fixture() {
  local asset="orch-$1" checksum
  printf -v checksum '%064d' "$2"
  printf '%s  %s\n' "$checksum" "$asset" > "dist/$asset.sha256"
  printf 'url "%s/releases/download/v1.2.3/%s"\nsha256 "%s"\n' "$homepage" "$asset" "$checksum" >> expected
}
fixture aarch64-apple-darwin 1
fixture aarch64-unknown-linux-gnu 2
fixture x86_64-unknown-linux-gnu 3

generate
formula=tap/Formula/orch.rb
sed -En 's/^ +((homepage|version|url|sha256) .*)$/\1/p' "$formula" > actual
diff -u expected actual
grep -Fxq "    depends_on arch: :arm64" "$formula"
printf 'add Formula/orch.rb\ndiff --cached --quiet\n' | diff -u - git.log

cp "$formula" original
printf '\n@UNKNOWN_FIELD@\n' >> homebrew/orch.rb.template
: > git.log
if generate 2> error; then
  echo 'Expected unknown placeholder to fail' >&2
  exit 1
fi
grep -Fxq 'Unfilled Homebrew placeholder: @UNKNOWN_FIELD@' error
test ! -s git.log
cmp original "$formula"

if [[ ${1:-} == --require-brew ]] || command -v brew > /dev/null; then
  HOMEBREW_NO_AUTO_UPDATE=1 brew style "$PWD/$formula"
fi
