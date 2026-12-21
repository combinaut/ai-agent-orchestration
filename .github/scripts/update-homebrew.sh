#!/usr/bin/env bash
set -euo pipefail

version=${RELEASE_TAG#v}
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Invalid stable release tag: $RELEASE_TAG" >&2
  exit 1
fi

homepage="https://github.com/$GITHUB_REPOSITORY"
release_url="$homepage/releases/download/$RELEASE_TAG"
template="$(dirname "$0")/../homebrew/orch.rb.template"
formula=$(< "$template")
formula=${formula//@HOMEPAGE@/$homepage}
formula=${formula//@VERSION@/$version}

fill_download() {
  local platform=$1 asset="orch-$2" checksum
  read -r checksum _ < "dist/$asset.sha256"
  if [[ ! $checksum =~ ^[0-9a-f]{64}$ ]]; then
    echo "Invalid SHA256 for $asset" >&2
    exit 1
  fi
  formula=${formula//@${platform}_URL@/$release_url/$asset}
  formula=${formula//@${platform}_SHA256@/$checksum}
}

fill_download MACOS_ARM64 aarch64-apple-darwin
fill_download MACOS_X86_64 x86_64-apple-darwin
fill_download LINUX_ARM64 aarch64-unknown-linux-gnu
fill_download LINUX_X86_64 x86_64-unknown-linux-gnu

if [[ $formula =~ @[[:alnum:]_-]+@ ]]; then
  echo "Unfilled Homebrew placeholder: ${BASH_REMATCH[0]}" >&2
  exit 1
fi
mkdir -p tap/Formula
printf '%s\n' "$formula" > tap/Formula/orch.rb

cd tap
branch="release/orch-$version"
git add Formula/orch.rb
if git diff --cached --quiet; then
  exit 0
fi
if git ls-remote --exit-code --heads origin "$branch" > /dev/null; then
  git fetch origin "refs/heads/$branch"
  git diff --exit-code FETCH_HEAD -- Formula/orch.rb
else
  git switch -c "$branch"
  git -c user.name='github-actions[bot]' -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -m "chore: update orch to $version"
  git push origin "refs/heads/$branch:refs/heads/$branch"
fi

pr=$(gh pr list --repo "$TAP_REPO" --head "$branch" --json number --jq '.[0].number // empty')
if [ -z "$pr" ]; then
  gh pr create --repo "$TAP_REPO" --head "$branch" --title "chore: update orch to $version" \
    --body "Update the orch formula to use the binaries and checksums from $release_url."
fi
