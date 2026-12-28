#!/bin/sh
set -eu

mdbook_version=0.5.4
case "$(mdbook --version)" in
  "mdbook v$mdbook_version"*) ;;
  *)
    echo "mdbook $mdbook_version is required" >&2; exit 1
    ;;
esac

out=$1
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

sh site/docs.sh "$stage"
mkdir "$out"
mdbook build "$stage" --dest-dir "$(cd "$out" && pwd)/docs"
cp site/CNAME site/index.html site/style.css site/site.js "$out/"
cp -R site/assets "$out/"
cp get.sh "$out/install"
cp site/install-pre.sh "$out/install-pre"
rm -f "$out"/docs/assets/screens/*.cjs
lychee --offline --no-progress --root-dir "$(cd "$out" && pwd)" --include-fragments "$out"
