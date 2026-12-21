#!/usr/bin/env bash
set -euo pipefail

version=${RELEASE_TAG#v}
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Invalid stable release tag: $RELEASE_TAG" >&2
  exit 1
fi

release_url="https://github.com/$GITHUB_REPOSITORY/releases/download/$RELEASE_TAG"

emit_download() {
  local asset="orch-$1" checksum
  read -r checksum _ < "dist/$asset.sha256"
  [[ $checksum =~ ^[0-9a-f]{64}$ ]]
  printf '      url "%s/%s"\n      sha256 "%s"\n' "$release_url" "$asset" "$checksum"
}

mkdir -p tap/Formula
{
  cat <<RUBY
class Orch < Formula
  desc "Agent orchestration tools"
  homepage "https://github.com/$GITHUB_REPOSITORY"
  version "$version"
  license "MIT"

  on_macos do
    on_arm do
RUBY
  emit_download aarch64-apple-darwin
  printf '    end\n    on_intel do\n'
  emit_download x86_64-apple-darwin
  printf '    end\n  end\n\n  on_linux do\n    on_arm do\n'
  emit_download aarch64-unknown-linux-gnu
  printf '    end\n    on_intel do\n'
  emit_download x86_64-unknown-linux-gnu
  cat <<'RUBY'
    end
  end

  def install
    bin.install Dir["orch-*"].fetch(0) => "orch"
  end

  test do
    assert_equal "orch #{version}", shell_output("#{bin}/orch --version").strip
  end
end
RUBY
} > tap/Formula/orch.rb

cd tap
branch="release/orch-$version"
git add Formula/orch.rb
if git diff --cached --quiet; then
  exit 0
fi
if git ls-remote --exit-code --heads origin "$branch" >/dev/null; then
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
