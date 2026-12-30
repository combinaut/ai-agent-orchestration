#!/bin/sh
set -eu

# Stages docs/*.md plus a generated SUMMARY.md and a book.toml into $1.
repo=https://github.com/combinaut/ai-agent-orchestration
stage=$1
mkdir -p "$stage/docs"
cp site/book.toml site/docs.css "$stage/"
cp -R docs/. "$stage/docs/"

order="installer screens architecture workers models settings usage remote updater todo questions status-line pr-reviews pr-tabs orch-gate bash-guard watchers github-polling heavy-slot sweep-script ci contributing"
title() { sed -n 's/^# //p' "$1" | head -n 1; }

{
  printf '# Summary\n\n'
  for name in $order; do
    printf -- '- [%s](%s.md)\n' "$(title "docs/$name.md")" "$name"
  done
} > "$stage/docs/SUMMARY.md"

for file in docs/*.md; do
  name=$(basename "$file" .md)
  case " $order " in *" $name "*) ;; *)
    echo "docs/$name.md is missing from site/docs.sh" >&2; exit 1
    ;;
  esac
done

for file in "$stage"/docs/*.md; do
  sed -e "s#](assets/screens/\\([a-z]*\\.cjs\\))#](${repo}/blob/main/docs/assets/screens/\\1)#" \
    -e 's#](\.\./README\.md\#3-start-working)#](/index.html\#start)#' \
    -e "s#](\\.\\./#](${repo}/blob/main/#" "$file" > "$file.new"
  mv "$file.new" "$file"
done
