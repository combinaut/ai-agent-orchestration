#!/bin/bash
set -o pipefail

fail() {
  echo "$1" >&2
  echo "Run the same line again to go on." >&2
  exit 1
}

install_pre() {
  local repo=combinaut/ai-agent-orchestration
  local api="https://api.github.com/repos/$repo/releases"
  local tag=${1-} page=1 installer latest="" result

  [[ -t 2 ]] || fail "Run this installer in a terminal."
  if (($#)); then
    [[ $# == 1 && $tag =~ ^[a-zA-Z0-9][a-zA-Z0-9._-]*$ ]] || fail "Use a valid test release tag."
  fi

  while :; do
    local url="$api?per_page=100&page=$page"
    if [[ -n $tag ]]; then url="$api/tags/$tag"; fi
    local response
    response=$(curl -sL -w '%{http_code}' "$url") || fail "Could not check GitHub for the test release."
    case ${response: -3} in
      200) ;;
      404) fail "No matching test release is available." ;;
      *) fail "Could not check GitHub for the test release." ;;
    esac
    result=$(printf '%s' "${response%???}" | /usr/bin/perl -MJSON::PP -0777 -e '
      my $data = decode_json(<>);
      my @releases = ref($data) eq "ARRAY" ? @$data : ($data);
      my ($newest) = sort { $b->{published_at} cmp $a->{published_at} }
        grep { $_->{prerelease} && !$_->{draft} && $_->{published_at} } @releases;
      print "next " if @releases == 100;
      exit unless $newest;
      my $name = $newest->{tag_name};
      die unless $name =~ /\A[a-zA-Z0-9][a-zA-Z0-9._-]*\z/;
      print "$newest->{published_at} $name";
    ' 2> /dev/null) || fail "Could not check GitHub for the test release."
    [[ ${result#next } > $latest ]] && latest=${result#next }
    [[ $result == "next "* ]] || break
    ((page++))
  done
  [[ -n $latest ]] || fail "No matching test release is available."
  tag=${latest#* }

  if ! installer=$(curl -fsL "https://github.com/$repo/releases/download/$tag/install.sh") || [[ -z $installer ]]; then
    fail "Could not download the installer for $tag."
  fi
  echo "Installing test release $tag."
  /bin/bash -c "$installer" <&2
}

{ install_pre "$@"; }
